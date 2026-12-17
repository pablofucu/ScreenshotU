using System.Text.Json;

namespace Nexus.Viiper;

public sealed record SetupCheckpoint(string BootId, bool RestartRequired, string Stage, string[] Components);

/// <summary>Persist intent before an installer can reboot Windows; resume verifies instead of downloading again.</summary>
public static class SetupCheckpoints
{
    public static SetupCheckpoint? Read(string path)
    {
        if (!File.Exists(path)) return null;
        if (new FileInfo(path).Length > 16384) throw new InvalidDataException("Setup checkpoint is too large.");
        var state = JsonSerializer.Deserialize<SetupCheckpoint>(File.ReadAllText(path)) ?? throw new InvalidDataException("Invalid setup checkpoint.");
        if (string.IsNullOrWhiteSpace(state.BootId) || state.Components == null || state.Components.Length > 8 ||
            state.Components.Any(c => c is not ("VIIPER" or "USBIP" or "HidHide" or "FakerInput")))
            throw new InvalidDataException("Invalid setup checkpoint contents.");
        return state;
    }
    public static bool RequiresRestart(SetupCheckpoint? state, string currentBoot) => state?.RestartRequired == true && state.BootId == currentBoot;
    public static SetupCheckpoint Begin(SetupCheckpoint? previous, string boot, string component) =>
        new(boot, RequiresRestart(previous, boot), "Installing", (previous?.Components ?? []).Append(component).Distinct().ToArray());
    public static void Save(string path, SetupCheckpoint state)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
        string temporary = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
        try
        {
            using (var stream = new FileStream(temporary, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            { JsonSerializer.Serialize(stream, state); stream.Flush(true); }
            File.Move(temporary, path, true);
        }
        finally { if (File.Exists(temporary)) File.Delete(temporary); }
    }
}
