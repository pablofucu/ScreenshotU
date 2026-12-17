// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
namespace DS4Windows;
internal enum NexusInstallerOutcome { Installed,RestartRequired,Cancelled,CheckRequired,Failed }
internal static class NexusSetupPolicy
{
    // Successful process completion is not equivalent to Windows detecting a device.
    internal static NexusInstallerOutcome InstallerOutcome(int exitCode,bool detected) => exitCode switch {
        3010 or 1641=>NexusInstallerOutcome.RestartRequired,
        1602 or 1223=>NexusInstallerOutcome.Cancelled,
        0=>detected?NexusInstallerOutcome.Installed:NexusInstallerOutcome.CheckRequired,
        _=>NexusInstallerOutcome.Failed
    };
}
