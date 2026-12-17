// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Runtime.InteropServices;
namespace DS4Windows;
[StructLayout(LayoutKind.Sequential)]
internal struct NexusXInputGamepad
{
    internal ushort Buttons;
    internal byte LeftTrigger, RightTrigger;
    internal short LeftX, LeftY, RightX, RightY;
}
[StructLayout(LayoutKind.Sequential)]
internal struct NexusXInputState
{
    internal uint PacketNumber;
    internal NexusXInputGamepad Gamepad;
}
internal static class NexusXInput
{
    internal const uint Success = 0, NotConnected = 1167;
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    [DllImport("xinput1_4.dll", EntryPoint = "XInputGetState", ExactSpelling = true)]
    internal static extern uint GetState(uint index, out NexusXInputState state);
    internal static string Buttons(ushort bits)
    {
        string[] names = { "D-pad ↑", "D-pad ↓", "D-pad ←", "D-pad →", "Start", "Back", "L3", "R3", "LB", "RB", "", "", "A", "B", "X", "Y" };
        var pressed = new System.Collections.Generic.List<string>();
        for (int i = 0; i < names.Length; i++)
            if ((bits & (1 << i)) != 0 && names[i].Length != 0) pressed.Add(names[i]);
        return pressed.Count == 0 ? "None" : string.Join(" · ", pressed);
    }
}
