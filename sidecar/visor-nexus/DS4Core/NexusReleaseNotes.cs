// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
namespace DS4Windows;
internal static class NexusReleaseNotes
{
    internal const string Text = """
DS4Windows Nexus v1

YOUR CONTROLLER. YOUR WAY.

A controller workspace for Windows
• Overview with controller artwork, battery, connection, input report rate and active profile.
• Purpose descriptions on every tab, searchable settings and layouts that adapt to the window.
• Profiles for button and stick mapping, dead zones, curves, touchpad gestures and gyro controls.
• Auto Profiles to switch mappings when a game or application opens.
• Preset Library, Game Setup Wizard, profile comparison, history and backups.

Feedback that fits your controller
• DualSense and DualSense Edge adaptive-trigger designs in Trigger Lab, with linked or separate L2/R2 effects.
• Audio Haptics turns system or selected app audio into grip feedback, with strength, balance and response controls.
• USB and Bluetooth audio-haptics support for DualSense and DualSense Edge.
• Controller speaker/headset streaming from a selected Windows audio output or running app.
• Lightbar colors, player indicators and separate rumble, trigger and lighting controls.
• Full-pull trigger actions for an additional mapping at the end of trigger travel.

Setup and maintenance
• Guided setup checks the latest stable Alia5 VIIPER release and verifies its download.
• USBIP installation when required, with saved setup progress and continuation after a Windows restart.
• Verified HidHide and FakerInput downloads from setup.
• GitHub update checking and size/SHA-256 verified downloads from EmuCores.
• Connection checks, searchable logs and optional support diagnostics.

What changed for v1
• Updated Overview and cleaner feedback screens; detailed checks sit under Troubleshooting.
• Bluetooth haptics and local lighting share the controller transport.
• Speaker streaming uses real Windows/app audio instead of waiting for a virtual VIIPER audio stream.
• Turning off automatic game following without a fallback app returns to System audio.
• Use System Audio offers a direct recovery action when app capture is waiting.
• Small main download plus a first-run bundle containing Microsoft's .NET Desktop Runtime installer.

Compatibility
Virtual output supports Xbox 360, DualShock 4, DualSense and DualSense Edge.
Native virtual audio/microphone endpoints and native advanced game-trigger passthrough
are not included. Audio Haptics and Trigger Lab control the physical controller separately.
Supported features depend on the controller, connection and game. Edge adaptive effects
require full trigger travel. Original project licenses and third-party notices are included.
""";
}
