// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text.RegularExpressions;
using System.Xml.Linq;
namespace DS4Windows;
internal static class NexusMaintenance
{
    internal static string[] ConfigurationFiles(string root) => !Directory.Exists(root) ? Array.Empty<string>() :
        Directory.EnumerateFiles(root, "*", new EnumerationOptions { RecurseSubdirectories = true, AttributesToSkip = FileAttributes.ReparsePoint, IgnoreInaccessible = false }).Where(p => {
            var relative = Path.GetRelativePath(root, p).Replace('\\','/');
            return !relative.Split('/').Any(x => x.Equals("Backups", StringComparison.OrdinalIgnoreCase) || x.Equals("Logs", StringComparison.OrdinalIgnoreCase) || x.Equals("ProfileHistory", StringComparison.OrdinalIgnoreCase)) &&
                (p.EndsWith(".xml", StringComparison.OrdinalIgnoreCase) || p.EndsWith(".json", StringComparison.OrdinalIgnoreCase)) &&
                !relative.StartsWith("nexus-pending-", StringComparison.OrdinalIgnoreCase) &&
                (File.GetAttributes(p) & FileAttributes.ReparsePoint) == 0;
        }).ToArray();
    internal static string Backup(string root)
    {
        string folder = Path.Combine(root, "Backups"); Directory.CreateDirectory(folder);
        string output = Path.Combine(folder, "Nexus-" + DateTime.UtcNow.ToString("yyyyMMdd-HHmmss") + "-" + Guid.NewGuid().ToString("N")[..6] + ".zip");
        try {
            using var zip = ZipFile.Open(output, ZipArchiveMode.Create);
            using (var writer = new StreamWriter(zip.CreateEntry("nexus-backup.txt").Open())) writer.Write("Nexus settings backup v1\n" + DateTimeOffset.UtcNow.ToString("O"));
            foreach (string file in ConfigurationFiles(root)) zip.CreateEntryFromFile(file, Path.GetRelativePath(root, file).Replace('\\','/'));
            return output;
        } catch { File.Delete(output); throw; }
    }
    internal static string Redact(string text)
    {
        text ??= "";
        // Remove entire identifiers/paths, including device instance suffixes and application session IDs.
        text = Regex.Replace(text, @"(?im)^.*(?:instance:|serial|sessionidentifier|processpath|devicepath|machine.?name|user.?name).*$", "[identifier redacted]");
        text = Regex.Replace(text, @"(?i)\b(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}\b", "[device address redacted]");
        text = Regex.Replace(text, @"(?i)\b[0-9a-f]{12}\b", "[device identifier redacted]");
        text = Regex.Replace(text, @"(?i)(?:[a-z]:\\|\\\\)[^\r\n\""<>]*", "[path redacted]");
        text = Regex.Replace(text, @"(?i)(\b(?:IP|address|host|endpoint)\s*[:=]\s*)\d{1,3}(?:\.\d{1,3}){3}\b", "$1[network address redacted]");
        string user = Environment.UserName;
        if (!string.IsNullOrWhiteSpace(user)) text = Regex.Replace(text, Regex.Escape(user), "[user]", RegexOptions.IgnoreCase);
        return text;
    }
    internal static void ExportDiagnostics(string destination, string system, string connection, string settings, string errors)
    {
        using var zip = ZipFile.Open(destination, ZipArchiveMode.Create);
        foreach (var entry in new[] { ("system.txt", system), ("connection.txt", connection), ("settings-summary.txt", settings), ("recent-errors.txt", errors),
            ("README.txt", "Identifiers and paths are redacted by default. Review before sharing. Settings are an allowlisted summary; profiles and raw logs are not included. Rates describe host reports, not physical actuation or game latency.") })
        { using var writer = new StreamWriter(zip.CreateEntry(entry.Item1).Open()); writer.Write(Redact(entry.Item2)); }
    }
    internal static void QueueReset(string root, string scope, string profile = null)
    {
        if (scope != "appearance" && scope != "profile" && scope != "all") throw new ArgumentException("Unknown reset scope.");
        if (scope == "profile" && (string.IsNullOrWhiteSpace(profile) || Path.GetFileName(profile) != profile || !profile.EndsWith(".xml", StringComparison.OrdinalIgnoreCase) || !File.Exists(Path.Combine(root,"Profiles",profile)))) throw new ArgumentException("Select an existing profile.");
        Backup(root);
        ProfilePersistence.Save(Path.Combine(root, "nexus-pending-reset.xml"), new XDocument(new XElement("Reset", new XAttribute("scope", scope), new XAttribute("profile", profile ?? ""))).ToString());
        File.Delete(Path.Combine(root, "nexus-pending-restore.txt"));
    }
    internal static void ApplyPending(string root)
    {
        string pending = Path.Combine(root, "nexus-pending-reset.xml");
        if (!File.Exists(pending)) return;
        var doc = NexusGameProfileStore.ReadXml(pending);
        string scope = (string)doc.Root?.Attribute("scope"), profile = (string)doc.Root?.Attribute("profile");
        // Include the final shutdown save in a second recovery point.
        Backup(root);
        var changes = new System.Collections.Generic.Dictionary<string, byte[]>();
        if (scope == "all") foreach (var path in ConfigurationFiles(root)) changes[path] = null;
        else if (scope == "profile") {
            if (string.IsNullOrWhiteSpace(profile) || Path.GetFileName(profile) != profile || !profile.EndsWith(".xml", StringComparison.OrdinalIgnoreCase)) throw new InvalidDataException("Invalid profile reset path.");
            string path = Path.Combine(root, "Profiles", profile);
            if (!File.Exists(path)) throw new FileNotFoundException("Profile no longer exists.");
            changes[path] = System.Text.Encoding.UTF8.GetBytes("<DS4Windows />");
        } else if (scope == "appearance") {
            foreach (var path in Directory.EnumerateFiles(root, "*.xml")) {
                if (path == pending) continue;
                var xml = NexusGameProfileStore.ReadXml(path);
                if (xml.Root?.Name.LocalName != "Profile") continue;
                foreach (string name in new[] { "AppTheme", "formWidth", "formHeight", "formLocationX", "formLocationY" }) xml.Root.Element(name)?.Remove();
                changes[path] = System.Text.Encoding.UTF8.GetBytes(xml.ToString());
            }
            changes[Path.Combine(root,"nexus-interface.json")] = null;
        } else throw new InvalidDataException("Unknown reset request.");
        ApplyChanges(root, changes);
        File.Delete(pending);
    }
    internal static void Restore(string root, string archive)
    {
        // Validate everything before touching configuration. Only managed backups are accepted.
        using var zip = ZipFile.OpenRead(archive);
        var files = ReadRecoveryFiles(zip, true);
        Backup(root);
        // Apply on next startup, before stores open; do not overwrite live settings.
        string stage = Path.Combine(root,"Backups","restore-staged.zip");
        File.Delete(stage + ".tmp");
        using (var staged = ZipFile.Open(stage + ".tmp", ZipArchiveMode.Create)) foreach (var file in files) { using var output = staged.CreateEntry(file.Key).Open(); output.Write(file.Value); }
        File.Move(stage + ".tmp", stage, true);
        File.Delete(Path.Combine(root,"nexus-pending-reset.xml"));
        File.WriteAllText(Path.Combine(root,"nexus-pending-restore.txt"), "ready");
    }
    internal static void ApplyRestore(string root)
    {
        string pending = Path.Combine(root,"nexus-pending-restore.txt"); if (!File.Exists(pending)) return;
        Backup(root);
        // Validate again at startup: the staged file may have changed since queuing.
        using var zip = ZipFile.OpenRead(Path.Combine(root,"Backups","restore-staged.zip"));
        var files = ReadRecoveryFiles(zip, false);
        var changes = files.ToDictionary(pair => Path.GetFullPath(Path.Combine(root, pair.Key.Replace('/', Path.DirectorySeparatorChar))), pair => pair.Value);
        ApplyChanges(root, changes);
        File.Delete(pending);
    }
    static System.Collections.Generic.Dictionary<string, byte[]> ReadRecoveryFiles(ZipArchive zip, bool requireMarker)
    {
        if ((requireMarker && zip.GetEntry("nexus-backup.txt") == null) || zip.Entries.Count > 5000) throw new InvalidDataException("Not a Nexus settings backup.");
        var files = new System.Collections.Generic.Dictionary<string, byte[]>(StringComparer.OrdinalIgnoreCase);
        long total = 0;
        foreach (var entry in zip.Entries) {
            if (entry.FullName == "nexus-backup.txt") continue;
            string name = entry.FullName.Replace('\\','/');
            if (name.StartsWith('/') || name.Contains(':') || name.Split('/').Any(x => x is ".." or "." or "" || (x.Equals("Backups",StringComparison.OrdinalIgnoreCase) || x.Equals("Logs",StringComparison.OrdinalIgnoreCase) || x.Equals("ProfileHistory",StringComparison.OrdinalIgnoreCase))) || name.StartsWith("nexus-pending-",StringComparison.OrdinalIgnoreCase) || !(name.EndsWith(".xml",StringComparison.OrdinalIgnoreCase) || name.EndsWith(".json",StringComparison.OrdinalIgnoreCase))) throw new InvalidDataException("Unsafe backup entry.");
            total += entry.Length;
            if (entry.Length > 8 * 1024 * 1024 || total > 64 * 1024 * 1024) throw new InvalidDataException("Backup exceeds configuration size limits.");
            using var input = entry.Open(); using var memory = new MemoryStream(); input.CopyTo(memory);
            if (memory.Length != entry.Length) throw new InvalidDataException("Invalid backup length.");
            byte[] bytes = memory.ToArray();
            if (name.EndsWith(".xml",StringComparison.OrdinalIgnoreCase)) { using var reader = System.Xml.XmlReader.Create(new MemoryStream(bytes), new System.Xml.XmlReaderSettings { DtdProcessing = System.Xml.DtdProcessing.Prohibit, XmlResolver = null, MaxCharactersInDocument = 8 * 1024 * 1024 }); XDocument.Load(reader); }
            else using (System.Text.Json.JsonDocument.Parse(bytes)) { }
            files.Add(name, bytes);
        }
        return files;
    }

    static void ApplyChanges(string root, System.Collections.Generic.Dictionary<string, byte[]> changes)
    {
        foreach (string path in changes.Keys) {
            for (var current = new FileInfo(path).Directory; current != null && current.FullName.StartsWith(Path.GetFullPath(root), StringComparison.OrdinalIgnoreCase); current = current.Parent)
                if (current.Exists && (current.Attributes & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException("Recovery cannot write through directory links.");
            if (File.Exists(path) && (File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException("Recovery cannot replace a file link.");
        }
        var before = changes.Keys.ToDictionary(p => p, p => File.Exists(p) ? File.ReadAllBytes(p) : null);
        void Write(string path, byte[] bytes) {
            if (bytes == null) { File.Delete(path); return; }
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            string temp = path + ".recovery-" + Guid.NewGuid().ToString("N");
            try { File.WriteAllBytes(temp, bytes); File.Move(temp,path,true); }
            finally { if (File.Exists(temp)) File.Delete(temp); }
        }
        try { foreach (var pair in changes) Write(pair.Key,pair.Value); }
        catch { foreach (var pair in before) Write(pair.Key,pair.Value); throw; }
    }

}
