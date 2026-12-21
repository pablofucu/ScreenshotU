// DS4Windows Nexus modifications, 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;

namespace DS4Windows;

internal static class NexusHapticsTestSignal
{
    internal static void Fill(Span<byte> stereo, double elapsedMilliseconds, int sampleRate)
    {
        for (int i = 0; i < stereo.Length / 2; i++)
        {
            double time = elapsedMilliseconds / 1000.0 + (double)i / sampleRate;
            double envelope = Math.Min(1, Math.Min(time * 20, (3 - time) * 20));
            float amplitude = (float)(Math.Clamp(envelope, 0, 1) * 0.70);
            sbyte wave = (sbyte)Math.Round(Math.Sin(time * 2 * Math.PI * 90) * 127 * amplitude);
            stereo[2 * i] = time < 1 || time >= 2 ? unchecked((byte)wave) : (byte)0;
            stereo[2 * i + 1] = time >= 1 ? unchecked((byte)wave) : (byte)0;
        }
    }
}
