// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.IO;
using System.Linq;
using System.Xml.Linq;
using System.Xml.Serialization;

namespace DS4Windows;

internal static class NexusDualSenseSetup
{
    internal static XDocument Build(XDocument source, bool edge, bool nativeGame, bool nativeFeedbackAvailable = true)
    {
        if (source?.Root?.Name != "DS4Windows") throw new InvalidDataException("Save a valid base profile before running setup.");
        bool gameOwnsFeedback = nativeGame && nativeFeedbackAvailable;
        var result = new XDocument(source);
        var root = result.Root;
        Set(root, "OutputContDevice", nativeGame ? (edge ? "DualSenseEdge" : "DualSense") : "Xbox 360");
        Set(root, "DinputOnly", false);
        Set(root, "outputDataToDS4", true);
        Set(root, "LightbarMode", gameOwnsFeedback ? "Passthru" : "DS4Win");
        Set(root, "Color", "100,220,205");
        Set(root, "ChargingColor", "100,220,205");
        Set(root, "ledAsBatteryIndicator", false);
        Set(root, "Rainbow", 0);
        Set(root, "ChargingType", 0);
        Set(root, "flashBatteryAt", 0);
        var dualSense = Child(root, "DualSenseControllerSettings");
        var rumble = Child(dualSense, "RumbleSettings");
        Set(rumble, "EmulationMode", "Accurate");
        Set(rumble, "HapticPowerLevel", 0);
        var audio = Child(dualSense, "AudioSettings");
        // The immersive preset needs grip haptics, not a duplicate speaker
        // stream. Native games can supply controller speaker / rear-channel PCM.
        Set(audio, "EnableSpeakerOutput", gameOwnsFeedback);
        Set(audio, "HeadsetOnlyAudio", false);
        audio.Elements("HeadsetPluggedIn").Remove();
        Set(audio, "CaptureEndpointId", "");
        Set(audio, "SpeakerEndpointId", "");
        Set(audio, "EnableMicrophonePassthrough", false);
        Replace(root, "AudioHaptics", new AudioHapticsProfileSettings
        {
            NexusDefaultsVersion = 1, Enabled = true, GainPercent = 50,
            Mode = AudioHapticsMode.Mix, Source = AudioHapticsSourceKind.SystemAudio,
            Response = AudioHapticsResponse.Balanced, BassFocus = AudioHapticsBassFocus.Balanced,
            Attack = AudioHapticsAttack.Soft, Release = AudioHapticsRelease.Smooth,
        });
        TriggerLabPresetCatalog.TryCreateEffect("soft-resistance", out var effect);
        if (effect == null) throw new InvalidOperationException("The soft resistance preset is unavailable.");
        Replace(root, "TriggerLab", new TriggerLabProfileSettings
        {
            Enabled = true, Linked = true, LeftActive = !gameOwnsFeedback, RightActive = !gameOwnsFeedback,
            Left = effect, Right = effect.Clone(), GameRumbleFallback = gameOwnsFeedback,
            LeftGameRumbleVibration = false, RightGameRumbleVibration = false,
        });
        return result;
    }

    internal static string Create(string profileDirectory, XDocument source, bool edge, bool nativeGame, bool nativeFeedbackAvailable = true)
    {
        var profile = Build(source, edge, nativeGame, nativeFeedbackAvailable);
        Directory.CreateDirectory(profileDirectory);
        string stem = "Nexus " + (edge ? "Edge" : "DualSense") + (nativeGame ? nativeFeedbackAvailable ? " - Native game" : " - PlayStation Output" : " - Immersive");
        var names = Directory.EnumerateFiles(profileDirectory, "*.xml").Select(Path.GetFileNameWithoutExtension)
            .ToHashSet(StringComparer.OrdinalIgnoreCase);
        for (int n = 1; n <= 999; n++)
        {
            string name = stem + (n == 1 ? "" : " " + n);
            if (names.Contains(name)) continue;
            string path = Path.Combine(profileDirectory, name + ".xml");
            FileStream stream;
            try { stream = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None); }
            catch (IOException) when (File.Exists(path)) { continue; }
            try { using (stream) { profile.Save(stream); stream.Flush(true); } return name; }
            catch { File.Delete(path); throw; }
        }
        throw new IOException("No free setup profile name was found.");
    }
    private static XElement Child(XElement parent, string name)
    {
        var element = parent.Element(name);
        if (element == null) { element = new XElement(name); parent.Add(element); }
        return element;
    }
    private static void Set(XElement parent, string name, object value)
    { parent.Elements(name).Remove(); parent.Add(new XElement(name, value)); }
    private static void Replace<T>(XElement root, string name, T value)
    {
        var serializer = new XmlSerializer(typeof(T), new XmlRootAttribute(name));
        using var writer = new StringWriter(); var ns = new XmlSerializerNamespaces(); ns.Add("", "");
        serializer.Serialize(writer, value, ns);
        root.Elements(name).Remove(); root.Add(XElement.Parse(writer.ToString()));
    }
}
