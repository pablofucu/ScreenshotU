using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Threading.Channels;

namespace Nexus.Viiper;

public sealed record GamepadContract(string Name, int InputBytes, int FeedbackBytes)
{
    public static GamepadContract Get(string name) => name switch
    {
        "xbox360" => new(name, 20, 2),
        "dualshock4" => new(name, 31, 8),
        "dualsense" or "dualsenseedge" => new(name, 33, 6),
        _ => throw new NotSupportedException($"{name} output is not enabled in this Alia5 migration preview. Choose Xbox 360, DualShock 4, DualSense or DualSense Edge.")
    };
}

/// <summary>One application-owned bus and an ordered bounded input stream using upstream's documented API.</summary>
public sealed class Alia5Connection : IDisposable
{
    private readonly string password;
    private readonly int port;
    private readonly GamepadContract contract;
    private readonly Action<byte[]> feedback;
    private readonly Action<Exception> failed;
    private readonly Channel<byte[]> queue = Channel.CreateBounded<byte[]>(new BoundedChannelOptions(256)
        { SingleReader = true, SingleWriter = false, FullMode = BoundedChannelFullMode.Wait });
    private readonly CancellationTokenSource stop = new();
    private TcpClient? socket;
    private Stream? stream;
    private uint bus;
    private int disposed, faulted;

    public Alia5Connection(string name, string password, Action<byte[]> feedback, Action<Exception> failed, int port = 3242)
    {
        contract = GamepadContract.Get(name); this.password = password; this.feedback = feedback; this.failed = failed; this.port = port;
    }

    public bool IsConnected => Volatile.Read(ref disposed) == 0 && Volatile.Read(ref faulted) == 0 &&
        Volatile.Read(ref socket) != null && Volatile.Read(ref stream) != null;
    public bool HasFaulted => Volatile.Read(ref faulted) != 0;

    private (TcpClient Socket, Stream Stream) Open()
    {
        var client = new TcpClient { NoDelay = true, SendTimeout = 1500, ReceiveTimeout = 3000 };
        try
        {
            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(3));
            client.ConnectAsync(IPAddress.Loopback, port, timeout.Token).AsTask().GetAwaiter().GetResult();
            return (client, Alia5Authentication.Authenticate(client.GetStream(), password));
        }
        catch { client.Dispose(); throw; }
    }

    private JsonElement Request(string command)
    {
        var c = Open();
        using var tcp = c.Socket; using var transport = c.Stream;
        transport.Write(Encoding.UTF8.GetBytes(command + "\0"));
        using var output = new MemoryStream(); var buffer = new byte[1024];
        using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(5));
        using var registration = timeout.Token.Register(tcp.Dispose);
        int n;
        while ((n = transport.Read(buffer, 0, buffer.Length)) != 0)
        {
            if (output.Length + n > 65536) throw new InvalidDataException("VIIPER API response exceeded its limit.");
            output.Write(buffer, 0, n);
        }
        using var doc = JsonDocument.Parse(output.ToArray()); var result = doc.RootElement.Clone();
        if (result.TryGetProperty("status", out var status) && status.GetInt32() >= 400)
            throw new IOException("VIIPER rejected " + command.Split(' ')[0] + " (" + status.GetInt32() + ").");
        return result;
    }

    public static string Probe(string password, int port = 3242)
    {
        using var connection = new Alia5Connection("xbox360", password, _ => { }, _ => { }, port);
        var response = connection.Request("ping");
        if (response.GetProperty("server").GetString() != "VIIPER") throw new IOException("Unexpected backend identity.");
        return response.GetProperty("version").GetString() ?? throw new IOException("Missing VIIPER version.");
    }

    public void Connect()
    {
        ObjectDisposedException.ThrowIf(disposed != 0, this);
        if (socket != null) throw new InvalidOperationException("The VIIPER stream is already connected.");
        try
        {
            bus = Request("bus/create").GetProperty("busId").GetUInt32();
            var device = Request($"bus/{bus}/add " + JsonSerializer.Serialize(new { type = contract.Name }));
            if (device.GetProperty("busId").GetUInt32() != bus) throw new InvalidDataException("VIIPER bus response mismatch.");
            string id = device.GetProperty("devId").GetString() ?? "";
            if (!ulong.TryParse(id, out _)) throw new InvalidDataException("VIIPER returned an invalid device identifier.");
            var c = Open(); socket = c.Socket; stream = c.Stream;
            stream.Write(Encoding.UTF8.GetBytes($"bus/{bus}/{id}\0"));
            socket.ReceiveTimeout = 0;
            _ = Task.Run(ReadFeedback);
            _ = Task.Run(WriteInput);
        }
        catch { Dispose(); throw; }
    }

    public void Send(byte[] state)
    {
        if (state.Length != contract.InputBytes) throw new ArgumentException("Wrong upstream input packet size.");
        if (disposed != 0 || faulted != 0) return;
        if (socket == null) throw new InvalidOperationException("Connect VIIPER before publishing input.");
        // Never silently drop a button release or coalesce ordered transitions.
        if (!queue.Writer.TryWrite((byte[])state.Clone())) Fail(new IOException("VIIPER input queue is full; reconnect the controller output."));
    }

    private async Task WriteInput()
    {
        try
        {
            await foreach (var state in queue.Reader.ReadAllAsync(stop.Token)) stream!.Write(state, 0, state.Length);
        }
        catch (Exception e) when (stop.IsCancellationRequested) { _ = e; }
        catch (Exception e) { Fail(e); }
    }
    private void ReadFeedback()
    {
        try
        {
            while (!stop.IsCancellationRequested)
            {
                var packet = new byte[contract.FeedbackBytes]; stream!.ReadExactly(packet); feedback(packet);
            }
        }
        catch (Exception e) when (stop.IsCancellationRequested) { _ = e; }
        catch (Exception e) { Fail(e); }
    }
    private void Fail(Exception error)
    {
        if (Interlocked.Exchange(ref faulted, 1) != 0 || disposed != 0) return;
        Dispose(); failed(error);
    }
    public void Dispose()
    {
        if (Interlocked.Exchange(ref disposed, 1) != 0) return;
        stop.Cancel(); queue.Writer.TryComplete();
        socket?.Dispose(); stream?.Dispose();
        if (bus != 0)
        {
            uint owned = bus; bus = 0;
            // Cleanup is bounded and never blocks a UI disconnect. The server also removes disconnected devices.
            _ = Task.Run(() => { try { Request("bus/remove " + owned); } catch { } });
        }
    }
}
