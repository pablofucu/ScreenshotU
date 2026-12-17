using System.Buffers.Binary;
using System.Security.Cryptography;
using System.Text;

namespace Nexus.Viiper;

/// <summary>The v0.9.0 upstream eVI1 handshake; deliberately separate from the fork's eVI2 implementation.</summary>
public static class Alia5Authentication
{
    public static byte[] DeriveKey(string password) => Rfc2898DeriveBytes.Pbkdf2(password,
        Encoding.ASCII.GetBytes("VIIPER-Key-v1"), 100_000, HashAlgorithmName.SHA256, 32);

    public static Stream Authenticate(Stream transport, string password)
    {
        byte[] key = DeriveKey(password), nonce = RandomNumberGenerator.GetBytes(32);
        byte[] context = Encoding.ASCII.GetBytes("VIIPER-Auth-v1");
        byte[] mac = HMACSHA256.HashData(key, context.Concat(nonce).ToArray());
        byte[] request = Encoding.ASCII.GetBytes("eVI1\0").Concat(nonce).Concat(mac).ToArray();
        try
        {
            transport.Write(request);
            byte[] response = new byte[35];
            transport.ReadExactly(response);
            if (!response.AsSpan(0, 3).SequenceEqual("OK\0"u8)) throw new IOException("VIIPER authentication failed.");
            byte[] session = SHA256.HashData(key.Concat(response.Skip(3)).Concat(nonce)
                .Concat(Encoding.ASCII.GetBytes("VIIPER-Session-v1")).ToArray());
            return new Alia5RecordStream(transport, session);
        }
        finally
        {
            CryptographicOperations.ZeroMemory(key); CryptographicOperations.ZeroMemory(nonce);
            CryptographicOperations.ZeroMemory(mac); CryptographicOperations.ZeroMemory(request);
        }
    }
}

/// <summary>Upstream v1 length/nonce/ciphertext/tag framing. Never used by fork clients.</summary>
public sealed class Alia5RecordStream : Stream
{
    private readonly Stream inner;
    private readonly DS4Windows.ViiperRecordCipher cipher;
    private readonly byte[] key;
    private readonly object writeGate = new(), readGate = new();
    private ulong sendCounter, receiveCounter;
    private byte[] pending = [];
    private int offset;
    public Alia5RecordStream(Stream inner, byte[] sessionKey)
    {
        this.inner = inner; key = sessionKey; cipher = new(key);
    }
    public override bool CanRead => inner.CanRead;
    public override bool CanWrite => inner.CanWrite;
    public override bool CanSeek => false;
    public override long Length => throw new NotSupportedException();
    public override long Position { get => throw new NotSupportedException(); set => throw new NotSupportedException(); }
    public override void Flush() => inner.Flush();
    public override void Write(byte[] buffer, int start, int count)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(start); ArgumentOutOfRangeException.ThrowIfNegative(count);
        if (start > buffer.Length - count || count > 2 * 1024 * 1024 - 28) throw new ArgumentOutOfRangeException(nameof(count));
        lock (writeGate)
        {
            if (sendCounter == ulong.MaxValue) throw new IOException("VIIPER nonce exhausted.");
            byte[] packet = new byte[4 + 12 + count + 16];
            BinaryPrimitives.WriteUInt32BigEndian(packet, (uint)(packet.Length - 4));
            BinaryPrimitives.WriteUInt64BigEndian(packet.AsSpan(8), sendCounter++);
            cipher.Encrypt(packet.AsSpan(4, 12), buffer.AsSpan(start, count), packet.AsSpan(16, count), packet.AsSpan(16 + count, 16));
            inner.Write(packet);
        }
    }
    public override int Read(byte[] buffer, int start, int count)
    {
        if (start < 0 || count < 0 || start > buffer.Length - count) throw new ArgumentOutOfRangeException(nameof(count));
        if (count == 0) return 0;
        lock (readGate)
        {
            if (offset == pending.Length)
            {
                byte[] header = new byte[4];
                int first = inner.Read(header, 0, 1);
                if (first == 0) return 0;
                inner.ReadExactly(header, 1, 3);
                uint length = BinaryPrimitives.ReadUInt32BigEndian(header);
                if (length is < 28 or > 2 * 1024 * 1024) throw new InvalidDataException("Invalid VIIPER encrypted record size.");
                byte[] packet = new byte[length]; inner.ReadExactly(packet);
                if (BinaryPrimitives.ReadUInt32BigEndian(packet) != 0 ||
                    BinaryPrimitives.ReadUInt64BigEndian(packet.AsSpan(4)) != receiveCounter || receiveCounter == ulong.MaxValue)
                    throw new InvalidDataException("VIIPER encrypted record sequence mismatch.");
                pending = new byte[length - 28]; offset = 0;
                cipher.Decrypt(packet.AsSpan(0, 12), packet.AsSpan(12, pending.Length), packet.AsSpan(12 + pending.Length, 16), pending);
                receiveCounter++;
                if (pending.Length == 0) throw new InvalidDataException("Empty VIIPER encrypted record.");
            }
            int n = Math.Min(count, pending.Length - offset);
            pending.AsSpan(offset, n).CopyTo(buffer.AsSpan(start, n)); offset += n; return n;
        }
    }
    protected override void Dispose(bool disposing)
    {
        if (disposing) { inner.Dispose(); cipher.Dispose(); CryptographicOperations.ZeroMemory(key); }
        base.Dispose(disposing);
    }
    public override long Seek(long value, SeekOrigin origin) => throw new NotSupportedException();
    public override void SetLength(long value) => throw new NotSupportedException();
}
