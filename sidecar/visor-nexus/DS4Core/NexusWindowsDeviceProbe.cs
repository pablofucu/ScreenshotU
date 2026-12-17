// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

namespace DS4Windows;

internal sealed record NexusDeviceProbeResult(IReadOnlyList<NexusWindowsDevice> Devices, string Error);
internal static class NexusWindowsDeviceProbe
{
    // Read-only PnP enumeration: no driver installs, starts, resets or elevation.
    internal static NexusDeviceProbeResult Read(CancellationToken cancellation)
    {
        var devices = new List<NexusWindowsDevice>();
        IntPtr set = SetupDiGetClassDevsW(IntPtr.Zero, null, IntPtr.Zero, 0x02 | 0x04);
        if (set == new IntPtr(-1)) return new(devices, new Win32Exception(Marshal.GetLastWin32Error()).Message);
        try
        {
            for (uint index = 0; index < 4096; index++)
            {
                cancellation.ThrowIfCancellationRequested();
                var data = new DeviceInfo { Size = (uint)Marshal.SizeOf<DeviceInfo>() };
                if (!SetupDiEnumDeviceInfo(set, index, ref data))
                {
                    int error = Marshal.GetLastWin32Error();
                    return new(devices, error == 259 ? null : new Win32Exception(error).Message);
                }
                string ids = Property(set, ref data, 1), compatible = Property(set, ref data, 2);
                var identity = NexusDeviceDiagnostic.ParseIdentity(ids);
                string name = Property(set, ref data, 12);
                if (string.IsNullOrWhiteSpace(name)) name = Property(set, ref data, 0);
                bool known = DS4Devices.FindRegisteredInput(identity.Vendor, identity.Product) != null ||
                    identity.Vendor == 0x057E && identity.Product is 0x2069 or 0x2067 or 0x2066;
                bool game = compatible.Contains("HID_DEVICE_SYSTEM_GAME", StringComparison.OrdinalIgnoreCase) ||
                    compatible.Contains("UP:0001_U:0005", StringComparison.OrdinalIgnoreCase) ||
                    compatible.Contains("UP:0001_U:0004", StringComparison.OrdinalIgnoreCase) ||
                    name.Contains("gamepad", StringComparison.OrdinalIgnoreCase) || name.Contains("controller", StringComparison.OrdinalIgnoreCase) &&
                    (name.Contains("Xbox", StringComparison.OrdinalIgnoreCase) || name.Contains("Wireless", StringComparison.OrdinalIgnoreCase));
                if (!known && !game) continue;
                var id = new StringBuilder(1024);
                if (!SetupDiGetDeviceInstanceIdW(set, ref data, id, (uint)id.Capacity, out _)) continue;
                uint result = CM_Get_DevNode_Status(out uint status, out uint problem, data.Instance, 0);
                devices.Add(new(string.IsNullOrWhiteSpace(name) ? "Controller device" : name, id.ToString(), ids,
                    Property(set, ref data, 4), result == 0 ? (status & 0x400) != 0 ? problem : 0u : null,
                    result == 0 ? (status & 0x08) != 0 : null, IsVirtual(data.Instance), identity.Vendor, identity.Product));
            }
            return new(devices, "Device scan limit reached; results may be incomplete.");
        }
        finally { SetupDiDestroyDeviceInfoList(set); }
    }
    private static string Property(IntPtr set, ref DeviceInfo info, uint property)
    {
        byte[] buffer = new byte[8192];
        return SetupDiGetDeviceRegistryPropertyW(set, ref info, property, out _, buffer, (uint)buffer.Length, out _)
            ? Encoding.Unicode.GetString(buffer).TrimEnd('\0').Replace('\0', ';') : "";
    }
    private static bool IsVirtual(uint node)
    {
        for (int depth = 0; depth < 12; depth++)
        {
            var id = new StringBuilder(1024);
            if (CM_Get_Device_IDW(node, id, (uint)id.Capacity, 0) == 0)
            {
                string text = id.ToString();
                if (text.Contains("VIIPER", StringComparison.OrdinalIgnoreCase) || text.Contains("VIGEM", StringComparison.OrdinalIgnoreCase) ||
                    text.Contains("USBIP", StringComparison.OrdinalIgnoreCase) || text.StartsWith("ROOT\\V", StringComparison.OrdinalIgnoreCase)) return true;
            }
            if (CM_Get_Parent(out uint parent, node, 0) != 0) break;
            node = parent;
        }
        return false;
    }
    [StructLayout(LayoutKind.Sequential)] private struct DeviceInfo { internal uint Size; internal Guid Class; internal uint Instance; internal IntPtr Reserved; }
    [DllImport("setupapi.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)] private static extern IntPtr SetupDiGetClassDevsW(IntPtr type, string enumerator, IntPtr owner, uint flags);
    [DllImport("setupapi.dll", SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool SetupDiEnumDeviceInfo(IntPtr set, uint index, ref DeviceInfo info);
    [DllImport("setupapi.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool SetupDiGetDeviceRegistryPropertyW(IntPtr set, ref DeviceInfo info, uint property, out uint type, byte[] value, uint size, out uint required);
    [DllImport("setupapi.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool SetupDiGetDeviceInstanceIdW(IntPtr set, ref DeviceInfo info, StringBuilder value, uint size, out uint required);
    [DllImport("setupapi.dll")] [return: MarshalAs(UnmanagedType.Bool)] private static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);
    [DllImport("cfgmgr32.dll")] private static extern uint CM_Get_DevNode_Status(out uint status, out uint problem, uint instance, uint flags);
    [DllImport("cfgmgr32.dll")] private static extern uint CM_Get_Parent(out uint parent, uint instance, uint flags);
    [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)] private static extern uint CM_Get_Device_IDW(uint instance, StringBuilder buffer, uint length, uint flags);
}
