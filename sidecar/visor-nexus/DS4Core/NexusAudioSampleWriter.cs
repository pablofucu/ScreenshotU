using System;
using System.Buffers.Binary;

namespace DS4Windows;

internal static class NexusAudioSampleWriter
{
    internal static void Write(Span<byte> destination, int bits, bool ieeeFloat, float sample)
    {
        sample = float.IsFinite(sample) ? Math.Clamp(sample, -1f, 1f) : 0f;
        if (ieeeFloat)
        {
            if (bits != 32) throw new NotSupportedException("USB haptics requires 32-bit float or 16/24/32-bit PCM audio.");
            BinaryPrimitives.WriteInt32LittleEndian(destination, BitConverter.SingleToInt32Bits(sample));
            return;
        }
        switch (bits)
        {
            case 16: BinaryPrimitives.WriteInt16LittleEndian(destination, (short)Math.Round((double)sample * short.MaxValue)); break;
            case 24:
                int value = (int)Math.Round((double)sample * 8388607);
                destination[0] = (byte)value; destination[1] = (byte)(value >> 8); destination[2] = (byte)(value >> 16);
                break;
            case 32: BinaryPrimitives.WriteInt32LittleEndian(destination, (int)Math.Round((double)sample * int.MaxValue)); break;
            default: throw new NotSupportedException("Unsupported USB haptics PCM sample size: " + bits);
        }
    }
}
