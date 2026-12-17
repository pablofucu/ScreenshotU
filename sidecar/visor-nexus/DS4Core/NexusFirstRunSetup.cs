// DS4Windows Nexus modifications, 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.IO;

namespace DS4Windows;

internal static class NexusFirstRunSetup
{
    internal static void PrepareDirectory(string directory)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(directory);
        Directory.CreateDirectory(directory);
        Directory.CreateDirectory(Path.Combine(directory, "Profiles"));
        Directory.CreateDirectory(Path.Combine(directory, "Logs"));
    }

    internal static void Initialize(string directory, Func<bool> saveSettings,
        Func<bool> createDefaultProfile)
    {
        PrepareDirectory(directory);
        // A failure must escape to the startup error handler. Do not migrate,
        // clear the active path, claim success or continue to the dashboard.
        if (!saveSettings())
            throw new IOException($"Nexus could not save its settings in {directory}. " +
                "See the diagnostic log for the underlying save error.");

        // A previous interrupted setup may already have a valid user profile.
        // Never reset it just because Auto Profiles.xml has not been created yet.
        if (!File.Exists(Path.Combine(directory, "Profiles", "Default.xml")) &&
            !createDefaultProfile())
            throw new IOException($"Nexus could not create the default controller profile in {directory}.");
    }
}
