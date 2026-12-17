// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.IO;
using System.Linq;
using System.Xml.Linq;
using System.Xml;
using System.Text;

namespace DS4Windows;

internal static class NexusProfileFiles
{
    internal static string ReadSource(string path)
    {
        const int maximum=8*1024*1024;
        using var stream=new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.Read);
        if(stream.Length>maximum)throw new InvalidDataException("Profile exceeds the 8 MB size limit.");
        using var reader=new StreamReader(stream);var result=new StringBuilder();var buffer=new char[8192];int count;
        while((count=reader.Read(buffer,0,buffer.Length))>0){if(result.Length+count>maximum)throw new InvalidDataException("Profile exceeds the 8 MB character limit.");result.Append(buffer,0,count);}
        return result.ToString();
    }
    internal static string Validate(string xml)
    {
        if(xml.Length>8*1024*1024)throw new InvalidDataException("Profile exceeds the 8 MB character limit.");
        using var reader=XmlReader.Create(new StringReader(xml),new XmlReaderSettings {DtdProcessing=DtdProcessing.Prohibit,XmlResolver=null,MaxCharactersInDocument=8_000_000});
        var document=XDocument.Load(reader);
        if(document.Root?.Name!="DS4Windows")throw new InvalidDataException("Select a DS4Windows controller profile XML file.");
        return document.ToString(SaveOptions.DisableFormatting);
    }
    internal static string Read(string path)=>Validate(ReadSource(path));

    internal static bool Exists(string directory, string name) => Directory.Exists(directory) &&
        Directory.EnumerateFiles(directory).Any(p => string.Equals(Path.GetFileName(p), name + ".xml", StringComparison.OrdinalIgnoreCase));

    // Import conflicts create a clearly named copy, never replace an existing profile.
    internal static string Import(string source, string directory)
    {
        return ImportReviewed(Path.GetFileNameWithoutExtension(source),Read(source),directory);
    }

    // Import the reviewed immutable snapshot, rather than reopening a mutable source file.
    internal static string ImportReviewed(string sourceName,string reviewedXml,string directory)
    {
        string xml=Validate(reviewedXml);
        string original=NexusGameProfileStore.ValidateName(sourceName);
        Directory.CreateDirectory(directory);
        string name = original;
        for (int i = 1; Exists(directory, name); i++)
        {
            string suffix = i == 1 ? " (Imported)" : $" (Imported {i})";
            name = original[..Math.Min(original.Length, 64 - suffix.Length)] + suffix;
        }
        WriteNew(Path.Combine(directory, name + ".xml"), xml);
        return name;
    }

    internal static string Duplicate(string source, string directory, string name)
    {
        name = NexusGameProfileStore.ValidateName(name);
        string xml = Read(source);
        Directory.CreateDirectory(directory);
        if (Exists(directory, name)) throw new IOException("That profile already exists. Enter a different name to keep both profiles.");
        WriteNew(Path.Combine(directory, name + ".xml"), xml);
        return name;
    }

    internal static void Export(string source, string destination)
    {
        if (string.Equals(Path.GetFullPath(source), Path.GetFullPath(destination), StringComparison.OrdinalIgnoreCase))
            throw new IOException("Choose an export location outside the original profile file.");
        string xml = Read(source);
        ProfilePersistence.Save(destination, xml);
    }

    private static void WriteNew(string path, string xml)
    {
        string temporary = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
        try
        {
            File.WriteAllText(temporary, xml);
            // Atomic move without replacement also protects against concurrent creation.
            File.Move(temporary, path, false);
        }
        finally { if (File.Exists(temporary)) File.Delete(temporary); }
    }
}
