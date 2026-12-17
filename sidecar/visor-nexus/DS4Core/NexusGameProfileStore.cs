// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.IO;
using System.Linq;
using System.Xml;
using System.Xml.Linq;
namespace DS4Windows;

internal static class NexusGameProfileStore
{
    internal static string ValidateName(string name)
    {
        name = (name ?? "").Trim();
        string stem = name.Split('.')[0].ToUpperInvariant();
        if (name.Length == 0 || name.Length > 64 || name.EndsWith('.') || name.EndsWith(".xml", StringComparison.OrdinalIgnoreCase) || name.Any(c => c < 32 || "<>:\"/\\|?*".Contains(c)) ||
            new[] { "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$" }.Contains(stem) ||
            (stem.Length == 4 && (stem.StartsWith("COM") || stem.StartsWith("LPT")) && "123456789".Contains(stem[3])))
            throw new ArgumentException("Choose a profile name of 1–64 characters without Windows reserved names, filename symbols, or an .xml extension.");
        return name;
    }
    internal static XDocument ReadXml(string path)
    {
        using var reader = XmlReader.Create(path, new XmlReaderSettings { DtdProcessing = DtdProcessing.Prohibit, XmlResolver = null, MaxCharactersInDocument = 8_000_000 });
        return XDocument.Load(reader, LoadOptions.PreserveWhitespace);
    }
    internal static bool PathMatches(string rule, string path)
    {
        rule = (rule ?? "").Trim().Replace('/', '\\'); path = path.Replace('/', '\\');
        if (rule.Length == 0) return true; // A title-only rule can take precedence too.
        if (rule.Length > 1 && rule[0] == '^') return path.StartsWith(rule[1..], StringComparison.OrdinalIgnoreCase);
        if (rule.Length > 1 && rule[^1] == '$') return path.EndsWith(rule[..^1], StringComparison.OrdinalIgnoreCase);
        if (rule.Length > 1 && rule[0] == '*') return path.Contains(rule[1..], StringComparison.OrdinalIgnoreCase);
        return string.Equals(rule, path, StringComparison.OrdinalIgnoreCase);
    }
    internal static void Create(string directory, string name, string executable, XDocument profile, int controller, Action<string, string> commitRules = null)
    {
        name = ValidateName(name);
        if (controller < -1 || controller > 7) throw new ArgumentOutOfRangeException(nameof(controller));
        if (!Path.IsPathFullyQualified(executable) || !File.Exists(executable) || !string.Equals(Path.GetExtension(executable), ".exe", StringComparison.OrdinalIgnoreCase))
            throw new ArgumentException("Select the game's installed .exe file, rather than a shortcut or launcher URL.");
        if (profile.Root?.Name != "DS4Windows") throw new InvalidDataException("The base profile is not a DS4Windows profile.");
        string profileDir = Path.Combine(directory, "Profiles"), rulesPath = Path.Combine(directory, "Auto Profiles.xml");
        Directory.CreateDirectory(profileDir);
        string target = Path.Combine(profileDir, name + ".xml");
        if (Directory.EnumerateFiles(profileDir, "*.xml").Any(p => string.Equals(Path.GetFileNameWithoutExtension(p), name, StringComparison.OrdinalIgnoreCase)))
            throw new IOException("That profile name already exists. Choose a different name; existing profiles are never overwritten by this wizard.");
        var rules = File.Exists(rulesPath) ? ReadXml(rulesPath) : new XDocument(new XElement("Programs"));
        if (rules.Root?.Name != "Programs") throw new InvalidDataException("Auto Profiles could not be read. Repair that file before adding a rule.");
        if (rules.Root.Elements("Program").Any(p => PathMatches((string)p.Attribute("path"), executable)))
            throw new InvalidOperationException("An existing Auto Profiles rule may already match this game. Review it in Auto Profiles before adding another rule.");
        var entry = new XElement("Program", new XAttribute("path", executable), new XAttribute("title", ""));
        if (controller == -1) entry.Add(new XAttribute("applyToAllControllers", true));
        for (int i = 0; i < 8; i++) entry.Add(new XElement("Controller" + (i + 1), i == Math.Max(0, controller) ? name : "(none)"));
        entry.Add(new XElement("TurnOff", false)); rules.Root.Add(entry);
        string temp = rulesPath + "." + Guid.NewGuid().ToString("N") + ".tmp";
        bool created = false;
        try
        {
            rules.Save(temp);
            using (var stream = new FileStream(target, FileMode.CreateNew, FileAccess.Write, FileShare.None)) { created = true; profile.Save(stream); stream.Flush(true); }
            (commitRules ?? ((source, destination) => File.Move(source, destination, true)))(temp, rulesPath);
        }
        catch { if (created) File.Delete(target); throw; }
        finally { if (File.Exists(temp)) File.Delete(temp); }
    }
}
