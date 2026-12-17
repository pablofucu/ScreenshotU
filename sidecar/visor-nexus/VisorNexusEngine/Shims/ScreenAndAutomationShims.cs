// Headless Win32 screen enumeration shim (replacing WpfScreenHelper) and
// minimal System.Windows.Rect / System.Windows.Automation shims for GameBarIntegration.
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace System.Windows
{
    public struct Rect : IEquatable<Rect>
    {
        public double X { get; set; }
        public double Y { get; set; }
        public double Width { get; set; }
        public double Height { get; set; }

        public Rect(double x, double y, double width, double height)
        {
            X = x; Y = y; Width = width; Height = height;
        }

        public static Rect Empty { get; } = new(double.PositiveInfinity, double.PositiveInfinity, double.NegativeInfinity, double.NegativeInfinity);
        public bool IsEmpty => Width < 0 || Height < 0;
        public double Left => X;
        public double Top => Y;
        public double Right => IsEmpty ? double.NegativeInfinity : X + Width;
        public double Bottom => IsEmpty ? double.NegativeInfinity : Y + Height;

        public bool Equals(Rect other) => X == other.X && Y == other.Y && Width == other.Width && Height == other.Height;
        public override bool Equals(object obj) => obj is Rect r && Equals(r);
        public override int GetHashCode() => HashCode.Combine(X, Y, Width, Height);
        public static bool operator ==(Rect a, Rect b) => a.Equals(b);
        public static bool operator !=(Rect a, Rect b) => !a.Equals(b);
    }
}

namespace WpfScreenHelper
{
    public static class SystemInformation
    {
        [DllImport("user32.dll")]
        private static extern int GetSystemMetrics(int nIndex);

        public static System.Windows.Rect VirtualScreen => new(
            GetSystemMetrics(76), // SM_XVIRTUALSCREEN
            GetSystemMetrics(77), // SM_YVIRTUALSCREEN
            Math.Max(1, GetSystemMetrics(78)), // SM_CXVIRTUALSCREEN
            Math.Max(1, GetSystemMetrics(79))  // SM_CYVIRTUALSCREEN
        );
    }

    public sealed class Screen
    {
        public string DeviceName { get; init; } = "";
        public System.Windows.Rect Bounds { get; init; }
        public System.Windows.Rect WorkingArea { get; init; }
        public bool Primary { get; init; }

        public static IEnumerable<Screen> AllScreens => EnumerateScreens();
        public static Screen PrimaryScreen
        {
            get
            {
                foreach (var s in EnumerateScreens())
                    if (s.Primary) return s;
                return new Screen { DeviceName = "\\\\.\\DISPLAY1", Bounds = new(0, 0, 1920, 1080), WorkingArea = new(0, 0, 1920, 1080), Primary = true };
            }
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct RECT { public int Left, Top, Right, Bottom; }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct MONITORINFOEX
        {
            public int cbSize;
            public RECT rcMonitor;
            public RECT rcWork;
            public uint dwFlags;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)]
            public string szDevice;
        }

        private delegate bool MonitorEnumProc(IntPtr hMonitor, IntPtr hdcMonitor, ref RECT lprcMonitor, IntPtr dwData);

        [DllImport("user32.dll")]
        private static extern bool EnumDisplayMonitors(IntPtr hdc, IntPtr lprcClip, MonitorEnumProc lpfnEnum, IntPtr dwData);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern bool GetMonitorInfo(IntPtr hMonitor, ref MONITORINFOEX lpmi);

        private static List<Screen> EnumerateScreens()
        {
            var list = new List<Screen>();
            EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (IntPtr hMon, IntPtr _, ref RECT _, IntPtr _) =>
            {
                var info = new MONITORINFOEX { cbSize = Marshal.SizeOf<MONITORINFOEX>() };
                if (GetMonitorInfo(hMon, ref info))
                {
                    list.Add(new Screen
                    {
                        DeviceName = info.szDevice ?? "",
                        Bounds = new(info.rcMonitor.Left, info.rcMonitor.Top, info.rcMonitor.Right - info.rcMonitor.Left, info.rcMonitor.Bottom - info.rcMonitor.Top),
                        WorkingArea = new(info.rcWork.Left, info.rcWork.Top, info.rcWork.Right - info.rcWork.Left, info.rcWork.Bottom - info.rcWork.Top),
                        Primary = (info.dwFlags & 1) != 0
                    });
                }
                return true;
            }, IntPtr.Zero);
            return list;
        }
    }
}

namespace System.Windows.Automation
{
    public enum TreeScope
    {
        Element = 1,
        Children = 2,
        Descendants = 4,
        Parent = 8,
        Ancestors = 16,
        Subtree = 7
    }

    public abstract class Condition
    {
        public static readonly Condition TrueCondition = new TrueCond();
        private sealed class TrueCond : Condition { }
    }

    public sealed class ControlType
    {
        public string ProgrammaticName { get; init; } = "";
    }

    public sealed class AutomationElementCollection : IEnumerable
    {
        public static readonly AutomationElementCollection Empty = new();
        public int Count => 0;
        public IEnumerator GetEnumerator() => Array.Empty<AutomationElement>().GetEnumerator();
    }

    public sealed class AutomationElement
    {
        public struct AutomationElementInformation
        {
            public string Name { get; set; }
            public string ClassName { get; set; }
            public string AutomationId { get; set; }
            public ControlType ControlType { get; set; }
            public int ProcessId { get; set; }
            public System.Windows.Rect BoundingRectangle { get; set; }
            public bool IsOffscreen { get; set; }
        }

        public static AutomationElement RootElement { get; } = new();
        public AutomationElementInformation Current => default;
        public AutomationElementCollection FindAll(TreeScope scope, Condition condition) => AutomationElementCollection.Empty;
    }
}
