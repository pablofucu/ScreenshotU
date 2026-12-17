// DS4Windows Nexus modifications, 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Xml;
using System.Xml.Linq;

namespace DS4Windows;

internal sealed record NexusProfileVersion(string Path, DateTime SavedAt)
{
    public string Label => SavedAt.ToLocalTime().ToString("yyyy-MM-dd  HH:mm:ss") + " · previous saved profile";
}

internal static class NexusProfileHistory
{
    internal const int MaximumVersions = 20;

    internal static string DirectoryFor(string profilePath)
    {
        string full = Path.GetFullPath(profilePath);
        string parent = Path.GetDirectoryName(full);
        if (!string.Equals(Path.GetFileName(parent), "Profiles", StringComparison.OrdinalIgnoreCase) ||
            !string.Equals(Path.GetExtension(full), ".xml", StringComparison.OrdinalIgnoreCase))
            return null;
        return Path.Combine(Path.GetDirectoryName(parent), "ProfileHistory", Path.GetFileName(full));
    }

    internal static string PrepareBackup(string profilePath)
    {
        string directory = DirectoryFor(profilePath);
        if (directory == null || !File.Exists(profilePath)) return null;
        Directory.CreateDirectory(directory);
        return Path.Combine(directory, $"{DateTime.UtcNow:yyyyMMddTHHmmssfffffffZ}-{Guid.NewGuid():N}.xml");
    }

    internal static IReadOnlyList<NexusProfileVersion> List(string profilePath)
    {
        string directory = DirectoryFor(profilePath);
        if (directory == null || !Directory.Exists(directory)) return Array.Empty<NexusProfileVersion>();
        // Snapshot names carry the capture time; File.Replace may preserve source timestamps.
        var versions = new List<NexusProfileVersion>();
        foreach (string path in Directory.GetFiles(directory, "*.xml").OrderByDescending(Path.GetFileName, StringComparer.Ordinal))
        {
            if (DateTime.TryParseExact(Path.GetFileName(path).Split('-')[0], "yyyyMMddTHHmmssfffffffZ",
                System.Globalization.CultureInfo.InvariantCulture,
                System.Globalization.DateTimeStyles.AssumeUniversal | System.Globalization.DateTimeStyles.AdjustToUniversal,
                out DateTime timestamp)) versions.Add(new NexusProfileVersion(path, timestamp));
        }
        return versions;
    }

    internal static void Prune(string profilePath)
    {
        foreach (var version in List(profilePath).Skip(MaximumVersions)) File.Delete(version.Path);
    }

    internal static void Restore(string profilePath, string versionPath)
    {
        string directory = DirectoryFor(profilePath);
        if (directory == null || !string.Equals(Path.GetDirectoryName(Path.GetFullPath(versionPath)),
                Path.GetFullPath(directory), StringComparison.OrdinalIgnoreCase))
            throw new InvalidOperationException("Choose a saved version of this profile.");
        string xml = File.ReadAllText(versionPath);
        using var text = new StringReader(xml);
        using var reader = XmlReader.Create(text, new XmlReaderSettings { DtdProcessing = DtdProcessing.Prohibit, XmlResolver = null });
        var document = XDocument.Load(reader);
        if (document.Root?.Name != "DS4Windows") throw new InvalidDataException("The saved file is not a controller profile.");
        // Atomic replacement also snapshots the current version, so restore can be undone.
        ProfilePersistence.Save(profilePath, xml);
    }
}
