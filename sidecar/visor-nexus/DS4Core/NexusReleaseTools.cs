// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;
namespace DS4Windows;

internal sealed record NexusReleaseFile(string Path,long Size,string Sha256);
internal sealed record NexusReleaseManifest(string Product,string Version,NexusReleaseFile[] Files);
internal sealed record NexusVerifiedRelease(NexusReleaseManifest Manifest,string Stage);
internal sealed record NexusRollbackState(string InstallRoot,string State,string[] NewFiles,NexusReleaseFile[] OriginalFiles);
internal static class NexusReleaseTrust
{
    internal static string PublicKey
    {
        get { using var stream=Assembly.GetExecutingAssembly().GetManifestResourceStream("Nexus.ReleasePublicKey");if(stream==null)return "";using var reader=new StreamReader(stream);return reader.ReadToEnd(); }
    }
}
internal static class NexusReleaseTools
{
    internal const string Product="DS4Windows Nexus";
    const long MaximumBytes=1024L*1024*1024;
    internal static string Hash(string path){using var stream=File.OpenRead(path);return Convert.ToHexString(SHA256.HashData(stream));}
    internal static void SafePath(string relative)
    {
        if(string.IsNullOrWhiteSpace(relative) || relative.Contains('\\') || relative.StartsWith('/') || relative.Length>220)throw new InvalidDataException("Invalid package path.");
        foreach(string part in relative.Split('/'))
        {
            string stem=part.Split('.')[0].ToUpperInvariant();
            if(part is "" or "." or ".." || part.EndsWith('.') || part.EndsWith(' ') || part.Any(c=>c<32 || "<>:\"|?*".Contains(c)) ||
                new[]{"CON","PRN","AUX","NUL","CONIN$","CONOUT$"}.Contains(stem) || Regex.IsMatch(stem,"^(COM|LPT)[1-9]$"))throw new InvalidDataException("Invalid Windows package path.");
        }
    }
    static string Under(string root,string relative)
    {
        SafePath(relative);string full=Path.GetFullPath(Path.Combine(root,relative.Replace('/',Path.DirectorySeparatorChar)));
        string prefix=Path.GetFullPath(root).TrimEnd(Path.DirectorySeparatorChar)+Path.DirectorySeparatorChar;
        if(!full.StartsWith(prefix,StringComparison.OrdinalIgnoreCase))throw new InvalidDataException("Path escapes the install folder.");
        for(var d=new FileInfo(full).Directory;d!=null && (d.FullName+Path.DirectorySeparatorChar).StartsWith(prefix,StringComparison.OrdinalIgnoreCase);d=d.Parent)
            if(d.Exists && (d.Attributes&FileAttributes.ReparsePoint)!=0)throw new InvalidDataException("Update cannot write through directory links.");
        if(File.Exists(full) && (File.GetAttributes(full)&FileAttributes.ReparsePoint)!=0)throw new InvalidDataException("Update cannot replace file links.");
        return full;
    }
    static byte[] ReadLimited(ZipArchiveEntry entry,int maximum)
    {
        if(entry.Length>maximum)throw new InvalidDataException("Package metadata exceeds limits.");
        using var stream=entry.Open();using var result=new MemoryStream();var buffer=new byte[8192];int n;
        while((n=stream.Read(buffer))>0){if(result.Length+n>maximum)throw new InvalidDataException("Package metadata exceeds limits.");result.Write(buffer,0,n);}return result.ToArray();
    }
    internal static NexusVerifiedRelease Verify(string archive,string publicKey,string stage=null)
    {
        if(string.IsNullOrWhiteSpace(publicKey))throw new InvalidOperationException("Publisher signing identity is not configured. Verified updates are unavailable in this beta.");
        bool madeStage=false;
        try
        {
            using var source=new FileStream(archive,FileMode.Open,FileAccess.Read,FileShare.Read);
            using var zip=new ZipArchive(source,ZipArchiveMode.Read);
            if(zip.Entries.Count>5002)throw new InvalidDataException("Too many package files.");
            var entries=new Dictionary<string,ZipArchiveEntry>(StringComparer.OrdinalIgnoreCase);
            foreach(var entry in zip.Entries)if(!entries.TryAdd(entry.FullName,entry))throw new InvalidDataException("Duplicate package entry.");
            if(!entries.TryGetValue("nexus-manifest.json",out var manifestEntry) || !entries.TryGetValue("nexus-manifest.sig",out var signatureEntry))throw new InvalidDataException("Signed Nexus package metadata is missing.");
            byte[] bytes=ReadLimited(manifestEntry,4*1024*1024),signature=ReadLimited(signatureEntry,8192);
            using var rsa=RSA.Create();rsa.ImportFromPem(publicKey);
            if(rsa.KeySize<2048 || !rsa.VerifyData(bytes,signature,HashAlgorithmName.SHA256,RSASignaturePadding.Pss))throw new CryptographicException("The package publisher signature is invalid.");
            var manifest=JsonSerializer.Deserialize<NexusReleaseManifest>(bytes)??throw new InvalidDataException("Invalid manifest.");
            if(manifest.Product!=Product || !Regex.IsMatch(manifest.Version??"",@"^\d{1,3}\.\d{1,3}\.\d{1,3}(?:-(?:preview|beta)\.\d{1,4})?$") || manifest.Files==null || manifest.Files.Length<2 || manifest.Files.Length>5000)throw new InvalidDataException("Package is not a supported Nexus release.");
            var files=new Dictionary<string,NexusReleaseFile>(StringComparer.OrdinalIgnoreCase);long total=0;
            foreach(var file in manifest.Files)
            {
                SafePath(file.Path);
                if(file.Size<0 || (total+=file.Size)>MaximumBytes || !Regex.IsMatch(file.Sha256??"","^[A-Fa-f0-9]{64}$") || !files.TryAdd(file.Path,file))throw new InvalidDataException("Invalid file manifest.");
                if(!entries.TryGetValue("payload/"+file.Path,out var e) || e.Length!=file.Size)throw new InvalidDataException("Package payload does not match its manifest.");
            }
            if(!files.ContainsKey("DS4Windows.exe") || !files.ContainsKey("DS4Windows.dll") || !files.ContainsKey("DS4Windows.release") || entries.Count!=files.Count+2)throw new InvalidDataException("Unexpected or missing package files.");
            string releaseText=System.Text.Encoding.UTF8.GetString(ReadLimited(entries["payload/DS4Windows.release"],4096)).Trim();
            if(releaseText!="Nexus "+manifest.Version)throw new InvalidDataException("Release identity does not match the signed manifest.");
            if(stage!=null){if(Directory.Exists(stage))throw new IOException("Choose a new staging folder.");Directory.CreateDirectory(stage);madeStage=true;}
            foreach(var file in manifest.Files)
            {
                using var input=entries["payload/"+file.Path].Open();using var hash=IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
                string output=stage==null?null:Under(stage,file.Path);if(output!=null)Directory.CreateDirectory(Path.GetDirectoryName(output));
                using var writer=output==null?Stream.Null:new FileStream(output,FileMode.CreateNew,FileAccess.Write,FileShare.None);
                var buffer=new byte[65536];long read=0;int count;
                while((count=input.Read(buffer))>0){if((read+=count)>file.Size)throw new InvalidDataException("Payload exceeds declared length.");hash.AppendData(buffer,0,count);writer.Write(buffer,0,count);}
                if(read!=file.Size || !string.Equals(Convert.ToHexString(hash.GetHashAndReset()),file.Sha256,StringComparison.OrdinalIgnoreCase))throw new InvalidDataException("Payload checksum mismatch: "+file.Path);
            }
            return new(manifest,stage);
        }
        catch {if(madeStage && Directory.Exists(stage))Directory.Delete(stage,true);throw;}
    }
    internal static bool IsNewer(string incoming,string current)
    {
        static (Version Core, int Channel, int Revision) Parse(string value)
        {
            var match=Regex.Match(value,@"^(\d{1,3}\.\d{1,3}\.\d{1,3})(?:-(preview|beta)\.(\d{1,4}))?$");
            if(!match.Success)throw new FormatException("Unsupported Nexus version.");
            return (System.Version.Parse(match.Groups[1].Value), match.Groups[2].Value switch { "preview"=>0,"beta"=>1,_=>2 }, match.Groups[3].Success?int.Parse(match.Groups[3].Value):0);
        }
        var a=Parse(incoming);var b=Parse(current);
        int core=a.Core.CompareTo(b.Core);if(core!=0)return core>0;
        if(a.Channel!=b.Channel)return a.Channel>b.Channel;
        return a.Revision>b.Revision;
    }
    static void AtomicCopy(string source,string destination,string expected)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(destination));string temp=destination+"."+Guid.NewGuid().ToString("N")+".tmp";
        try{File.Copy(source,temp,false);if(!string.Equals(Hash(temp),expected,StringComparison.OrdinalIgnoreCase))throw new InvalidDataException("File changed during update.");File.Move(temp,destination,true);}finally{if(File.Exists(temp))File.Delete(temp);}
    }
    internal static string Apply(NexusVerifiedRelease package,string installRoot,Action<int> beforeWrite=null)
    {
        if(package.Stage==null)throw new ArgumentException("Verify and stage the package first.");
        installRoot=Path.GetFullPath(installRoot).TrimEnd(Path.DirectorySeparatorChar);
        if(installRoot.Length<10 || installRoot==Path.GetPathRoot(installRoot))throw new InvalidDataException("Choose a dedicated Nexus install folder.");
        Directory.CreateDirectory(installRoot);
        var old=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        string managed=Path.Combine(installRoot,".ds4windows-managed-files.txt");
        if(Directory.EnumerateFileSystemEntries(installRoot).Any())
        {
            string marker=Path.Combine(installRoot,"DS4Windows.release");
            if(!File.Exists(marker) || !File.ReadAllText(marker).TrimStart().StartsWith("Nexus ",StringComparison.Ordinal) || !File.Exists(managed))throw new InvalidDataException("This folder is not a managed Nexus installation.");
            foreach(string line in File.ReadAllLines(managed).Where(s=>!string.IsNullOrWhiteSpace(s))) {SafePath(line);old.Add(line);}
            old.Add(".ds4windows-managed-files.txt");
        }
        var next=package.Manifest.Files.Select(f=>f.Path).ToHashSet(StringComparer.OrdinalIgnoreCase);next.Add(".ds4windows-managed-files.txt");
        foreach(var f in package.Manifest.Files)
        {
            if(!string.Equals(Hash(Under(package.Stage,f.Path)),f.Sha256,StringComparison.OrdinalIgnoreCase))throw new InvalidDataException("Staged payload was changed.");
            string dest=Under(installRoot,f.Path);if(File.Exists(dest) && !old.Contains(f.Path))throw new IOException("An unmanaged file would be replaced: "+f.Path);
        }
        string backup=Path.Combine(Path.GetDirectoryName(installRoot),"Nexus-Rollback",DateTime.UtcNow.ToString("yyyyMMdd-HHmmss")+"-"+Guid.NewGuid().ToString("N"));Directory.CreateDirectory(backup);
        var originals=new List<NexusReleaseFile>();
        foreach(string name in old)
        {
            string file=Under(installRoot,name);if(!File.Exists(file))continue;
            string snapshot=Under(backup,"files/"+name);Directory.CreateDirectory(Path.GetDirectoryName(snapshot));File.Copy(file,snapshot,false);
            originals.Add(new(name,new FileInfo(snapshot).Length,Hash(snapshot)));
        }
        var state=new NexusRollbackState(installRoot,"Prepared",next.ToArray(),originals.ToArray());
        void Record(string value)=>WriteState(Path.Combine(backup,"rollback.json"),state with {State=value});
        Record("Prepared");
        try
        {
            Record("Applying");int i=0;
            foreach(var f in package.Manifest.Files){beforeWrite?.Invoke(i++);AtomicCopy(Under(package.Stage,f.Path),Under(installRoot,f.Path),f.Sha256);}
            foreach(string obsolete in old.Except(next,StringComparer.OrdinalIgnoreCase))File.Delete(Under(installRoot,obsolete));
            File.WriteAllLines(managed,next.OrderBy(s=>s,StringComparer.OrdinalIgnoreCase));Record("Complete");return backup;
        }
        catch {Rollback(installRoot,backup);throw;}
    }
    static void WriteState(string path,NexusRollbackState state)
    {
        string temporary=path+".tmp";
        try{using(var stream=new FileStream(temporary,FileMode.Create,FileAccess.Write,FileShare.None)){JsonSerializer.Serialize(stream,state);stream.Flush(true);}File.Move(temporary,path,true);}finally{if(File.Exists(temporary))File.Delete(temporary);}
    }
    internal static void Rollback(string installRoot,string backup)
    {
        var state=JsonSerializer.Deserialize<NexusRollbackState>(File.ReadAllText(Path.Combine(backup,"rollback.json")))??throw new InvalidDataException("Rollback metadata is missing.");
        if(!string.Equals(Path.GetFullPath(installRoot).TrimEnd(Path.DirectorySeparatorChar),state.InstallRoot,StringComparison.OrdinalIgnoreCase))throw new InvalidDataException("Rollback belongs to another install folder.");
        foreach(var f in state.OriginalFiles)if(!string.Equals(Hash(Under(backup,"files/"+f.Path)),f.Sha256,StringComparison.OrdinalIgnoreCase))throw new InvalidDataException("Rollback backup is damaged; no files changed.");
        foreach(string name in state.NewFiles)Under(installRoot,name);
        foreach(var f in state.OriginalFiles)AtomicCopy(Under(backup,"files/"+f.Path),Under(installRoot,f.Path),f.Sha256);
        var original=state.OriginalFiles.Select(x=>x.Path).ToHashSet(StringComparer.OrdinalIgnoreCase);
        foreach(string name in state.NewFiles.Where(n=>!original.Contains(n)))File.Delete(Under(installRoot,name));
        WriteState(Path.Combine(backup,"rollback.json"),state with {State="RolledBack"});
    }
}
