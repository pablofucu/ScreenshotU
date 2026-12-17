// DS4Windows Nexus, EmuCores, 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;

namespace DS4Windows;

internal static class NexusScrollMotion
{
    internal const double DurationMilliseconds = 150;

    internal static double Target(double current, double pending, int wheelDelta,
        int lines, double viewport, double maximum)
    {
        maximum = Math.Max(0, maximum);
        if (lines == 0 || wheelDelta == 0) return Math.Clamp(current, 0, maximum);
        double distance = (lines < 0 ? viewport * 0.9 : lines * 16.0) * wheelDelta / 120.0;
        // A reversal responds immediately instead of first finishing old momentum.
        double origin = (pending - current) * distance > 0 ? current : pending;
        return Math.Clamp(origin - distance, 0, maximum);
    }

    internal static double Position(double start, double target, double elapsedMilliseconds)
    {
        double t = Math.Clamp(elapsedMilliseconds / DurationMilliseconds, 0, 1);
        return start + (target - start) * (1 - Math.Pow(1 - t, 3));
    }
}
