// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
namespace DS4Windows;

/// <summary>Drop stale, not-yet-admitted PCM after a capture/recovery stall.</summary>
internal static class NexusAudioBacklogPolicy
{
    internal static (int Buffered, int Incoming) GetDiscard(int buffered, int incoming, bool nativePcm)
    {
        if (buffered < 0) throw new ArgumentOutOfRangeException(nameof(buffered));
        if (incoming < 0) throw new ArgumentOutOfRangeException(nameof(incoming));
        // Native PCM needs eight 480-frame generations plus interpolation
        // lookahead for startup. Keep 90 ms, rather than the loopback's 30 ms.
        int ceiling = 48 * (nativePcm ? 120 : 40);
        int retain = 48 * (nativePcm ? 90 : 30);
        if ((long)buffered + incoming <= ceiling) return (0, 0);
        int incomingDiscard = Math.Max(0, incoming - retain);
        int bufferedDiscard = Math.Max(0, buffered - Math.Max(0, retain - incoming));
        return (bufferedDiscard, incomingDiscard);
    }
}
