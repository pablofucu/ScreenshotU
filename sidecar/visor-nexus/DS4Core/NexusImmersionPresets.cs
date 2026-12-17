// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.IO;
using System.Xml.Linq;
using System.Xml.Serialization;
namespace DS4Windows;
internal sealed record NexusImmersionPreset(string Name, string Description, string TriggerId, int Gain, AudioHapticsResponse Response)
{
    internal AudioHapticsProfileSettings Audio(string executable, bool preview = false) => new()
    {
        Enabled = true, GainPercent = Gain, Mode = AudioHapticsMode.Mix,
        Source = preview ? AudioHapticsSourceKind.SystemAudio : AudioHapticsSourceKind.AppSession,
        ProcessPath = preview ? "" : executable, ExecutableName = preview ? "" : Path.GetFileName(executable),
        DisplayName = preview ? "System audio preview" : Path.GetFileNameWithoutExtension(executable),
        Response = Response, Attack = AudioHapticsAttack.Soft, Release = AudioHapticsRelease.Smooth,
        BassFocus = AudioHapticsBassFocus.Balanced
    };
    internal TriggerLabProfileSettings Triggers()
    {
        if (!TriggerLabPresetCatalog.TryCreateEffect(TriggerId, out var effect)) throw new InvalidOperationException("Preset is unavailable.");
        return new() { Enabled = true, Linked = true, LeftActive = true, RightActive = true, Left = effect, Right = effect.Clone() };
    }
    internal void Apply(XDocument document, string executable)
    {
        Replace(document, "AudioHaptics", Audio(executable)); Replace(document, "TriggerLab", Triggers());
    }
    private static void Replace<T>(XDocument document, string name, T value)
    {
        var serializer = new XmlSerializer(typeof(T), new XmlRootAttribute(name));
        using var writer = new StringWriter(); var ns = new XmlSerializerNamespaces(); ns.Add("", "");
        serializer.Serialize(writer, value, ns);
        var element = XElement.Parse(writer.ToString()); document.Root.Elements(name).Remove(); document.Root.Add(element);
    }
    internal static readonly NexusImmersionPreset[] All =
    {
        new("Gentle immersion", "Subtle game-audio detail at 35% gain, with soft trigger resistance. A light starting point for DualSense.", "soft-resistance", 35, AudioHapticsResponse.Subtle),
        new("Road feel", "Game-audio detail at 50% gain, with a low-frequency trigger vibration for terrain and engines.", "road-texture", 50, AudioHapticsResponse.Balanced),
        new("Light action", "Game-audio detail at 45% gain, with an early trigger break. Effects stay active while this profile is loaded.", "hair-trigger", 45, AudioHapticsResponse.Balanced)
    };
}
