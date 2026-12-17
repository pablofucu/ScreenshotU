// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.Linq;

namespace DS4Windows;

// Shared preference only; capture streams, filters and feedback remain per device.
// Never feed the virtual controller's own speaker back into its grip haptics.
internal sealed class NexusSystemAudioSelection
{
    internal readonly record struct Endpoint(string Id, bool IsController);
    private readonly object gate = new();
    private string previousExternalId;

    internal string Select(string defaultId, IReadOnlyList<Endpoint> active, string preferredEndpointId = null)
    {
        lock (gate)
        {
            var external = active.Where(e => !e.IsController).ToArray();
            if (!string.IsNullOrWhiteSpace(preferredEndpointId))
            {
                var explicitMatch = external.FirstOrDefault(e => string.Equals(e.Id, preferredEndpointId, StringComparison.Ordinal));
                if (explicitMatch.Id != null) return previousExternalId = explicitMatch.Id;
            }
            var preferred = external.FirstOrDefault(e => string.Equals(e.Id, defaultId, StringComparison.Ordinal));
            if (preferred.Id != null) return previousExternalId = preferred.Id;
            preferred = external.FirstOrDefault(e => string.Equals(e.Id, previousExternalId, StringComparison.Ordinal));
            if (preferred.Id != null) return preferred.Id;
            if (external.Length == 1) return previousExternalId = external[0].Id;
            return null; // An ambiguous output needs an explicit Windows/app choice.
        }
    }
}
