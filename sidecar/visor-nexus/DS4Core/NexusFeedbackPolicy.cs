// DS4Windows Nexus modifications, 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;

namespace DS4Windows;

internal static class NexusFeedbackPolicy
{
    // Applied once per profile, only after a real DualSense/Edge is identified.
    // Subsequent off choices survive reconnection and profile reloads.
    internal static bool ApplyDefaults(bool dualSense, AudioHapticsProfileSettings audio,
        TriggerLabProfileSettings triggers)
    {
        if (!dualSense || audio == null || triggers == null || audio.NexusDefaultsVersion >= 1)
            return false;
        if (audio.IsDefaultConfiguration()) audio.GainPercent = 50;
        audio.Enabled = true;
        triggers.Enabled = true;
        triggers.GameRumbleFallback = true;
        audio.NexusDefaultsVersion = 1;
        return true;
    }

    internal static bool GameRumble(TriggerLabProfileSettings settings, bool left, bool nativeTriggers) =>
        settings?.Enabled == true && ((left ? settings.LeftGameRumbleVibration : settings.RightGameRumbleVibration) ||
        settings.GameRumbleFallback && !nativeTriggers && !(left ? settings.LeftActive : settings.RightActive));

    internal static bool RequiresNativeGameHaptics(bool virtualRequired, bool sonyOutput, bool backendSupportsNative)
        => virtualRequired && sonyOutput && backendSupportsNative;

    internal static bool MatchesUsbEndpoint(Guid controller, Guid endpoint, bool selected) =>
        controller != Guid.Empty && controller == endpoint || controller == Guid.Empty && selected;

    // PCM on the USB audio interface and compatibility rumble are exclusive
    // controller motor modes. Clear BOTH old and improved rumble selectors.
    internal static void SelectUsbPcm(byte[] report, int offset)
    {
        if (report == null || offset < 0 || report.Length < offset + 39)
            throw new ArgumentException("A complete DualSense output state is required.");
        report[offset] &= 0xFC;
        report[offset + 38] &= 0xFB;
    }
}
