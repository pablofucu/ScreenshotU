// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
namespace DS4Windows;
internal static class NexusLayoutPolicy
{
    // Width is in WPF device-independent units, after the sidebar and page margins.
    internal static bool StackFeedbackCards(double width) => double.IsFinite(width) && width > 0 && width < 880;
    internal static double FitDimension(double requested,double available) =>
        Math.Min(double.IsFinite(requested) && requested > 0 ? requested : available, Math.Max(1,available));
}
