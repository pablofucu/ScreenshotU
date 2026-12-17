// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.Linq;
namespace DS4Windows;

internal sealed class NexusHealthCapture
{
    private uint? lastPacket;
    private double leftSum, rightSum, timingSum;
    private int timingCount;
    internal int Samples { get; private set; }
    internal double LeftPeak { get; private set; }
    internal double RightPeak { get; private set; }
    internal double LeftMean => Samples == 0 ? 0 : leftSum / Samples;
    internal double RightMean => Samples == 0 ? 0 : rightSum / Samples;
    internal double MeanInterval => timingCount == 0 ? double.NaN : timingSum / timingCount;
    internal double PeakInterval { get; private set; }
    internal uint ButtonsSeen { get; private set; }
    internal byte[] Minimum { get; } = { 255, 255, 255, 255, 255, 255 };
    internal byte[] Maximum { get; } = new byte[6];
    internal static double Offset(byte x, byte y) => Math.Min(100, Math.Sqrt(Math.Pow((x - 127.5) / 127.5, 2) + Math.Pow((y - 127.5) / 127.5, 2)) * 100);
    internal bool Add(uint packet, byte lx, byte ly, byte rx, byte ry, byte l2, byte r2, uint buttons, double interval)
    {
        if (lastPacket == packet) return false;
        lastPacket = packet; Samples++;
        double l = Offset(lx, ly), r = Offset(rx, ry);
        leftSum += l; rightSum += r; LeftPeak = Math.Max(LeftPeak, l); RightPeak = Math.Max(RightPeak, r);
        byte[] axes = { lx, ly, rx, ry, l2, r2 };
        for (int i = 0; i < axes.Length; i++) { Minimum[i] = Math.Min(Minimum[i], axes[i]); Maximum[i] = Math.Max(Maximum[i], axes[i]); }
        ButtonsSeen |= buttons;
        if (double.IsFinite(interval) && interval > 0) { timingSum += interval; timingCount++; PeakInterval = Math.Max(PeakInterval, interval); }
        return true;
    }
    internal string IdleSummary => Samples < 40 ? "Not enough fresh samples. Keep the controller connected and try again." :
        LeftPeak > 25 || RightPeak > 25 ? "Large movement observed. Repeat with both sticks released before interpreting resting offset." :
        "Resting offset measured. Compare with your game's dead zone; this is not an automatic hardware fault diagnosis.";
    internal static readonly string[] ButtonNames = { "South / Cross / A", "East / Circle / B", "West / Square / X", "North / Triangle / Y", "D-pad up", "D-pad down", "D-pad left", "D-pad right", "L1 / LB", "R1 / RB", "L3", "R3", "Share / Back", "Options / Start", "PS / Home", "Touchpad click" };
    internal IEnumerable<string> ButtonLines => ButtonNames.Select((name, i) => ((ButtonsSeen & (1u << i)) != 0 ? "✓  " : "○  ") + name);
}
