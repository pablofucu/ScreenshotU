namespace DS4Windows;

// Edge input report bytes 49..52 occupy the standard controller's timestamp field.
// Layout reference: neptuwunium/titania src/edge.h, commit
// 9904458f98fe5e37d1ae883acbecdc5661a4101c. Read-only diagnostics; never write profiles.
internal static class NexusEdgeTriggerStatus
{
    internal static string Describe(bool valid, bool edge, uint state)
    {
        if (!edge) return string.Empty;
        if (!valid) return "Edge onboard status: input unavailable";
        int profile = (int)((state >> 4) & 7);
        string name = profile switch { 1 => "Default (Fn + Triangle)", 2 => "Fn + Square", 3 => "Fn + Cross", 4 => "Fn + Circle", _ => $"Unknown ({profile})" };
        int left = (int)((state >> 12) & 3), right = (int)((state >> 14) & 3);
        return $"Edge onboard profile: {name}; switching {((state & 0x80) != 0 ? "disabled" : "enabled")}\nEdge reported trigger levels L/R: {left}/{right}; raw status: {state:X8}. Levels are diagnostic codes, not a physical stop-position confirmation.";
    }
}
