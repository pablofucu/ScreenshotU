// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
namespace DS4Windows;

internal enum NexusRecoveryAction { Start, Bluetooth, Repair, Restart, Settings, Test, DeviceManager, ControllerSetup }
internal sealed record NexusRecoveryStep(string Title, string Detail, string Button, NexusRecoveryAction Action);
internal static class NexusRecoveryPlan
{
    internal static NexusRecoveryStep Next(bool running, bool detected, bool inputAlive,
        bool virtualRequired, bool backendReady, bool conflict, bool outputReady, bool shared)
    {
        if (!running) return new("Start listening for controllers", "Start the Nexus service, then run checks again. Connect your controller with a data cable or pair it in Windows.", "Start service", NexusRecoveryAction.Start);
        if (!detected) return new("Connect a controller", "Try a data-capable USB cable first. For supported Bluetooth controllers, pair in Windows, then select the controller in Nexus. DS3 is an exception: configure DsHidMini/BthPS3 and pair over USB through the driver. If it is still missing, check enabled controller types in Settings.", "Open Bluetooth settings", NexusRecoveryAction.Bluetooth);
        if (!inputAlive) return new("Restore physical input", "Reconnect the controller or try another data cable. Restarting the service will temporarily disconnect virtual controllers from games.", "Restart service", NexusRecoveryAction.Restart);
        if (virtualRequired && (!backendReady || conflict)) return new(conflict ? "Resolve the VIIPER conflict" : "Repair virtual output",
            conflict ? "Another VIIPER copy was detected. Close that copy yourself, or use the verified repair flow and review its administrator prompt. Run checks again afterwards." : "The requested output needs VIIPER. Run the bundled repair flow and complete any requested Windows restart before checking again.", "Install / Repair", NexusRecoveryAction.Repair);
        if (virtualRequired && !outputReady) return new("Reconnect virtual output", "VIIPER is available, but the profile's requested output is not connected. Restart the controller service, then check again. Games may need to detect the controller again.", "Restart service", NexusRecoveryAction.Restart);
        if (virtualRequired && shared) return new("Check for double input", "The physical controller is shared. This is not proof of a conflict. If the game responds twice, configure HidHide in Settings and choose whether Nexus or Steam Input should map that game.", "Open Settings", NexusRecoveryAction.Settings);
        return new("Check input in your game", virtualRequired ? "The input and requested output checks pass. Open the XInput checker for Xbox 360 output, then confirm buttons and feedback inside your game." : "This profile does not request a virtual controller. Test its keyboard, mouse or native-controller behavior in your game; it need not appear in XInput.", "Open XInput checker", NexusRecoveryAction.Test);
    }
}
