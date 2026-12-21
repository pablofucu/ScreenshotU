using System;
using Concentus;
using Concentus.Enums;

namespace DS4Windows;

// Rear-channel Bluetooth PCM needs media presentation ticks even when no
// audible controller-speaker source exists. Use a valid fixed-size Opus
// silence packet, never an empty speaker TLV or arbitrary zero padding.
internal static class NexusBluetoothHapticsCarrier
{
    // Must exceed DualSenseBluetoothAudioPacer.NativePrimeReportCount (8) so
    // interleaved control reports during startup prime cannot deadlock the
    // producer and helper waiting on each other.
    internal const int MaximumPendingFrames = 16;
    internal static bool ShouldBackpressure(bool realSpeakerClock, int pendingMedia, int pendingRear)
        => !realSpeakerClock && Math.Max(pendingMedia, pendingRear) >= MaximumPendingFrames;
    private static readonly Lazy<byte[]> silence = new(CreateSilence);
    internal static byte[] SilentOpusPacket => silence.Value;
    private static byte[] CreateSilence()
    {
        using IOpusEncoder encoder = OpusCodecFactory.CreateEncoder(48000, 2, OpusApplication.OPUS_APPLICATION_AUDIO);
        encoder.Bitrate = 160000; encoder.UseVBR = false; encoder.Complexity = 0;
        byte[] packet = new byte[200];
        if (encoder.Encode(new float[960].AsSpan(), 480, packet.AsSpan(), packet.Length) != packet.Length)
            throw new InvalidOperationException("Could not encode the fixed-size Bluetooth haptics carrier.");
        return packet;
    }
}
