// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
namespace DS4Windows;
internal static class NexusLogFilter
{
    internal static bool Matches(string message, bool warning, string query, bool warningsOnly, bool showDiagnostics)
    {
        if (warningsOnly && !warning) return false;
        // Only suppress the known timing trace; never infer or hide warnings by wording.
        if (!showDiagnostics && !warning && (message ?? "").StartsWith("[ProfileEditorTiming]", StringComparison.Ordinal)) return false;
        return string.IsNullOrWhiteSpace(query) || (message ?? "").Contains(query.Trim(), StringComparison.OrdinalIgnoreCase);
    }
}
