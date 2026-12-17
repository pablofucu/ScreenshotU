// DS4Windows Nexus modifications, 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.IO;

namespace DS4Windows;

internal static class NexusIdentity
{
    internal const string Name = "DS4Windows Nexus";
    internal const string Version = "1.0.2";
    internal const string DisplayVersion = "DS4Windows Nexus v1";
    internal const string Website = "https://ds4-windows.com";
    internal const string Developer = "EmuCores";
    internal const string DeveloperUrl = "https://github.com/emucores";
    internal const string Project = "ds4windowsnexus";
    // Keep the inherited upstream installer disabled. NexusGithubUpdates owns the EmuCores feed.
    internal static bool ApplicationUpdatesEnabled => false;
    // Until Nexus has its own installer contract, do not retarget upstream tasks.
    internal static bool StartupRegistrationEnabled => false;
    internal static string ConfigDirectory => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        "DS4WindowsNexus");
}
