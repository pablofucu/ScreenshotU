using System;

namespace DS4Windows;

internal static class NexusLightbarReportComposer
{
    // Common Sony state payload; valid at USB, Bluetooth and combined-media offsets.
    internal static void ApplyOwned(Span<byte> report, int offset, byte red, byte green, byte blue, byte playerLeds)
    {
        if (offset < 0 || report.Length - offset < 47) throw new ArgumentException("A complete Sony state payload is required.");
        report[offset + 1] = (byte)((report[offset + 1] & ~(0x14 | 0x08)) | 0x14);
        report[offset + 38] |= 0x02;
        report[offset + 41] = 0x02; report[offset + 42] = 0x02;
        report[offset + 43] = playerLeds;
        report[offset + 44] = red; report[offset + 45] = green; report[offset + 46] = blue;
    }
}
