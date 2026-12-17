using System;
using System.Diagnostics;
using System.IO;
using System.Management;
using Microsoft.Win32;
using Nexus.Viiper;

namespace DS4Windows;

internal static class Alia5SetupResume
{
    private const string RunOncePath = @"Software\Microsoft\Windows\CurrentVersion\RunOnce";
    private const string RunOnceName = "NexusAlia5SetupResume";
    private static string StatePath => Path.Combine(Alia5ViiperBackend.Root, "setup-checkpoint.json");
    internal static string ResumeExecutablePath { get; set; }
    private static readonly Lazy<string> Boot = new(ReadBootId);
    private static bool bootChecked, restartPending;
    internal static bool HasPending => File.Exists(StatePath);
    internal static bool RestartPending
    {
        get
        {
            if (bootChecked) return restartPending;
            try { return SetupCheckpoints.Read(StatePath)?.RestartRequired == true; }
            catch { return true; }
        }
    }
    private static string ReadBootId()
    {
        var options = new System.Management.EnumerationOptions { Timeout = TimeSpan.FromSeconds(2), ReturnImmediately = false };
        using var search = new ManagementObjectSearcher(new ManagementScope(@"\\.\root\cimv2"),
            new ObjectQuery("SELECT LastBootUpTime FROM Win32_OperatingSystem"), options);
        using var results = search.Get();
        foreach (ManagementObject item in results)
        {
            using (item) return ((string)item["LastBootUpTime"]) ?? throw new IOException("Windows boot identity was unavailable.");
        }
        throw new IOException("Windows boot identity was unavailable. Reopen setup to retry.");
    }
    internal static SetupCheckpoint ReadAndRefresh()
    {
        var state = SetupCheckpoints.Read(StatePath);
        restartPending = SetupCheckpoints.RequiresRestart(state, Boot.Value); bootChecked = true;
        return state;
    }
    internal static void Begin(string component)
    {
        var next = SetupCheckpoints.Begin(SetupCheckpoints.Read(StatePath), Boot.Value, component);
        SetupCheckpoints.Save(StatePath, next);
        restartPending = next.RestartRequired; bootChecked = true;
        RegisterCurrentExecutable();
    }
    internal static void RequireRestart(string component)
    {
        var state = SetupCheckpoints.Begin(SetupCheckpoints.Read(StatePath), Boot.Value, component) with { RestartRequired = true, Stage = "RestartRequired" };
        SetupCheckpoints.Save(StatePath, state); restartPending = true; bootChecked = true;
        RegisterCurrentExecutable();
    }
    internal static void NeedsVerification()
    {
        var state = SetupCheckpoints.Read(StatePath);
        if (state != null && !RestartPending) SetupCheckpoints.Save(StatePath, state with { Stage = "NeedsVerification", RestartRequired = false });
    }
    internal static void Complete()
    {
        if (File.Exists(StatePath)) File.Delete(StatePath);
        using var key = Registry.CurrentUser.OpenSubKey(RunOncePath, true); key?.DeleteValue(RunOnceName, false);
        restartPending = false; bootChecked = true;
    }
    internal static void RegisterCurrentExecutable()
    {
        string exe = !string.IsNullOrWhiteSpace(ResumeExecutablePath) && File.Exists(ResumeExecutablePath)
            ? ResumeExecutablePath
            : Environment.ProcessPath;
        if (string.IsNullOrEmpty(exe) || !File.Exists(exe))
            throw new IOException("Setup could not register the executable for restart continuation.");
        using var key = Registry.CurrentUser.CreateSubKey(RunOncePath, true);
        key.SetValue(RunOnceName, "\"" + exe + "\"", RegistryValueKind.String); key.Flush();
    }
    internal static void RestartWindows()
    {
        RegisterCurrentExecutable();
        Process.Start(new ProcessStartInfo(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "shutdown.exe"), "/r /t 0") { UseShellExecute = false, CreateNoWindow = true });
    }
}
