// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
namespace DS4Windows;

internal static class NexusSpeakerRoutePolicy
{
    internal const string SystemAudio = "DS4Windows:DefaultSystemAudio";
    internal const string VirtualGameAudio = "DS4Windows:AutoDetectDualSenseGameAudio";

    // Alia5 exposes no virtual audio sidecar. Legacy automatic profiles must
    // capture real Windows audio rather than wait for an impossible stream.
    internal static string CaptureSource(string requested, bool virtualAudioAvailable) =>
        !virtualAudioAvailable && (string.IsNullOrEmpty(requested) || requested == VirtualGameAudio)
            ? SystemAudio : requested ?? string.Empty;
}
