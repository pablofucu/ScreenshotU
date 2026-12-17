// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Text.RegularExpressions;

namespace DS4Windows;

internal sealed record NexusWindowsDevice(string Name, string InstanceId, string HardwareIds,
    string DriverService, uint? ProblemCode, bool? Started, bool Virtual, int Vendor, int Product);
internal sealed record NexusDiagnosticFinding(string State, string Detail);
internal static class NexusDeviceDiagnostic
{
    internal static (int Vendor, int Product) ParseIdentity(string ids)
    {
        // Bluetooth HID IDs can use VID&0002057E rather than VID_057E.
        var vid = Regex.Match(ids ?? "", @"VID[_&](?:[0-9A-F]{4})?([0-9A-F]{4})(?=[^0-9A-F]|$)", RegexOptions.IgnoreCase);
        var pid = Regex.Match(ids ?? "", @"PID[_&]([0-9A-F]{4})(?=[^0-9A-F]|$)", RegexOptions.IgnoreCase);
        return (vid.Success ? Convert.ToInt32(vid.Groups[1].Value, 16) : 0,
            pid.Success ? Convert.ToInt32(pid.Groups[1].Value, 16) : 0);
    }
    internal static NexusDiagnosticFinding Describe(NexusWindowsDevice device, bool recognized, bool? enabled)
    {
        if (device.Virtual) return new("Virtual device", "Windows exposes this device through a virtual bus. It is not evidence that a physical controller connected successfully.");
        if (device.ProblemCode is > 0) return new($"Windows code {device.ProblemCode}", device.ProblemCode switch {
            10 => "Windows could not start this device. Inspect its status and driver in Device Manager, then reconnect after resolving the reported problem.",
            22 => "This device is disabled in Windows. Review it in Device Manager and enable it if intended.",
            28 => "Windows reports that drivers are not installed. Use the controller manufacturer's driver guidance; DS3 requires its own setup path.",
            43 => "The device reported a problem and Windows stopped it. Try a known data cable and direct port, then inspect Device Manager. This code alone does not identify the cause.",
            _ => "Windows reports a device problem. Open Device Manager, locate this hardware ID and review its status before retrying Nexus." });
        if (device.Vendor == 0x054C && device.Product == 0x0268)
            return new("DS3 setup check", "Windows sees the DS3 USB identity. Confirm it in DsHidMini ControlApp. DS4Windows mode requires DS4 support in Nexus; SXS requires DS3 support. The driver mode cannot be inferred from this USB entry. Pair Bluetooth through DsHidMini with BthPS3, not Windows Add Bluetooth device.");
        if (!recognized) return new("Input support unconfirmed", "Windows sees a game-controller device, but this identity is not a registered Nexus input. Generic XInput/DirectInput is not universal Nexus input support. Check whether the controller offers a supported PS4/Switch mode.");
        if (enabled == false) return new("Input family disabled", "This controller identity is registered, but its input family is disabled in Nexus. Open Settings → Device Options, enable the appropriate family and reconnect.");
        return new(device.Started == true ? "Windows started device" : device.Started == false ? "Windows device not started" : "Windows status unavailable",
            "The identity is registered for Nexus input. Windows presence does not prove that Nexus opened the correct report interface or received valid calibration. Check live input and recent connection events below.");
    }
    internal static bool IsConnectionFailure(string message) =>
        !string.IsNullOrEmpty(message) && (message.Contains("failed to initialize", StringComparison.OrdinalIgnoreCase) ||
            message.Contains("calibration", StringComparison.OrdinalIgnoreCase) &&
                (message.Contains("invalid", StringComparison.OrdinalIgnoreCase) || message.Contains("unavailable", StringComparison.OrdinalIgnoreCase)));
    internal static string FailureGuidance(string message) =>
        message.Contains("calibration", StringComparison.OrdinalIgnoreCase)
            ? "Nexus rejected missing or invalid calibration data. Charge the controller, try a known data cable and direct USB port, close competing remappers, then reconnect. This event does not establish a battery fault; a serial-number fallback is a separate warning."
            : "Initialization did not complete. Inspect the exact event, reconnect with a known data connection and run checks again. This historical event may have been followed by a successful connection.";
}
