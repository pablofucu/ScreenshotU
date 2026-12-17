// DS4Windows Nexus, EmuCores, 2026. SPDX-License-Identifier: GPL-3.0-or-later
namespace DS4Windows;

internal static class NexusControllerSupport
{
    internal const string DsHidMiniGuide = "https://docs.nefarius.at/projects/DsHidMini/v3/";
    internal const string DsHidMiniModeGuide = "https://docs.nefarius.at/projects/DsHidMini/v3/DS4-Mode-User-Guide/";
    internal const string BthPS3Guide = "https://docs.nefarius.at/projects/BthPS3/How-to-Install/";

    internal const string Families = "PHYSICAL CONTROLLERS\n\n" +
        "• DualShock 4 v1/v2: USB, Bluetooth, Sony wireless adapter.\n" +
        "• DualSense and DualSense Edge: USB or Bluetooth, with grip haptics and adaptive triggers. Controller Setup and Trigger Lab can test local resistance without a game. Native game-authored effects require a compatible game and output setup.\n" +
        "• DualShock 3 / SIXAXIS: DsHidMini is required for the recommended Windows setup. " +
        "Choose DS4Windows mode and enable DS4 support in Nexus. The native SXS path is also registered; " +
        "it requires SXS mode and the DS3 support setting. Reconnect after changing mode. " +
        "A raw USB connection or DsHidMini's XInput/SDF/GPJ/CGP modes do not provide the expected input format.\n" +
        "• Original Switch Pro (057E:2009): USB or Bluetooth.\n" +
        "• Original Joy-Con L/R: Bluetooth, individually or joined. The USB charging-grip HID path " +
        "(057E:200E) is registered; charging-only grips/cables do not supply input.\n" +
        "• Switch 2 Pro (057E:2069): USB or Bluetooth.\n" +
        "• Joy-Con 2 L/R (057E:2067 / 057E:2066): Bluetooth, individually or joined.\n\n" +
        "DS3 BLUETOOTH\n\nInstall BthPS3 as well as DsHidMini. Use a data-capable mini-USB cable " +
        "to pair through DsHidMini, then unplug and press PS. Do not pair a DS3 through Windows Add Bluetooth device. " +
        "DS4Windows compatibility mode may report USB even when the DS3 is wireless. " +
        "Use the driver's disconnect options in that mode. Clones are not guaranteed.\n\n" +
        "GENERIC CONTROLLERS\n\nNexus reads specific HID protocols and device IDs; it does not accept every " +
        "DirectInput or XInput controller. Physical Xbox controllers are not a general Nexus input source. " +
        "Xbox 360 in your profile is an output to games, not an input compatibility promise. " +
        "Third-party pads must use a recognized ID and matching PS4/Switch report format. " +
        "An 8BitDo or generic pad in Xbox mode will not become supported just by enabling Switch support. " +
        "Feature availability depends on the hardware, firmware and connection.\n\n" +
        "SWITCH PRO CONNECTION TROUBLE\n\nThe original and second-generation Pro use separate protocols. " +
        "If factory calibration cannot be read, Nexus closes that connection instead of using invalid data. " +
        "Charge a flat controller, use a known data cable and direct USB port, close competing remappers, " +
        "then reconnect. A serial-number fallback is not itself a calibration failure. " +
        "Battery level alone does not identify the cause.\n\n";
}
