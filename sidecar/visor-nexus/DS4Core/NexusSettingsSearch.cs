// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Linq;
using System.Text.RegularExpressions;

namespace DS4Windows;

internal static class NexusSettingsSearch
{
    private static string Normalize(string value) => Regex.Replace((value ?? "").ToLowerInvariant(), @"[^\p{L}\p{N}]+", " ").Trim();
    internal static string Aliases(string text)
    {
        string s = Normalize(text), result = "";
        if (s.Contains("deadzone") || s.Contains("dead zone")) result += " deadzone dead zone drift ";
        if (s.Contains("hidhide") || s.Contains("hide ds4") || s.Contains("hide controller")) result += " double input duplicate input hidhide hide controller ";
        if (s.Contains("gyro") || s.Contains("sixaxis")) result += " motion aiming gyroscope ";
        if (s.Contains("rumble") || s.Contains("haptic")) result += " vibration feedback ";
        if (s.Contains("lightbar")) result += " led colour color lighting ";
        if (s.Contains("bluetooth") || Regex.IsMatch(s, @"\bbt\b")) result += " bluetooth wireless ";
        if (s.Contains("device options")) result += " ds3 dualshock dualsense switch joycon input support enable controller ";
        if (s.Contains("startup")) result += " start windows launch sign in ";
        return result;
    }
    // Every query token must match. Symbols never become regular expressions.
    internal static int Score(string title, string path, string detail, string query)
    {
        string q = Normalize(query), t = Normalize(title), p = Normalize(path);
        if (q.Length == 0) return 1;
        string text = t + " " + p + " " + Normalize(detail) + " " + Aliases(title + " " + path + " " + detail);
        var tokens = q.Split(' ', StringSplitOptions.RemoveEmptyEntries).Distinct().ToArray();
        if (tokens.Any(token => !text.Contains(token, StringComparison.Ordinal))) return 0;
        return (t == q ? 1000 : t.StartsWith(q, StringComparison.Ordinal) ? 600 : t.Contains(q, StringComparison.Ordinal) ? 400 : 0)
            + tokens.Sum(token => t.Contains(token, StringComparison.Ordinal) ? 40 : p.Contains(token, StringComparison.Ordinal) ? 15 : 1);
    }
}
