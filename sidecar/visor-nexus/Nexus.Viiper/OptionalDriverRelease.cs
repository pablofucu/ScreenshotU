using System.Text.Json;

namespace Nexus.Viiper;

public sealed record OptionalDriverRelease(string Component, string Tag, string Name, Uri Download, string Sha256, long Size);
public static class OptionalDriverReleases
{
    public static string Repository(string component) => component switch {
        "HidHide" => "nefarius/HidHide", "FakerInput" => "Ryochan7/FakerInput", _ => throw new ArgumentException("Unknown optional driver.") };
    public static OptionalDriverRelease Parse(string component, string json)
    {
        string repo = Repository(component);
        using var doc = JsonDocument.Parse(json); var root = doc.RootElement;
        if (root.GetProperty("draft").GetBoolean() || root.GetProperty("prerelease").GetBoolean()) throw new InvalidDataException("A stable driver release is required.");
        string tag = root.GetProperty("tag_name").GetString() ?? "";
        if (!Version.TryParse(tag.TrimStart('v'), out _)) throw new InvalidDataException("Invalid driver version.");
        var assets = root.GetProperty("assets").EnumerateArray().Where(a => {
            string name = a.GetProperty("name").GetString() ?? "";
            return component == "HidHide" ? name.StartsWith("HidHide_", StringComparison.Ordinal) && name.EndsWith("_x64.exe", StringComparison.Ordinal)
                : name.StartsWith("FakerInput_", StringComparison.Ordinal) && name.EndsWith("_x64.msi", StringComparison.Ordinal);
        }).ToArray();
        if (assets.Length != 1) throw new InvalidDataException("The Windows x64 driver installer was not found uniquely.");
        var asset = assets[0]; string file = asset.GetProperty("name").GetString()!;
        var url = new Uri(asset.GetProperty("browser_download_url").GetString()!);
        if (url.Scheme != "https" || url.Host != "github.com" || url.AbsolutePath != $"/{repo}/releases/download/{Uri.EscapeDataString(tag)}/{file}" || url.Query != "")
            throw new InvalidDataException("Installer URL is outside the official driver release.");
        string digest = asset.TryGetProperty("digest", out var hash) ? hash.GetString() ?? "" : "";
        // Older GitHub releases have no digest. Accept only this independently pinned release in that case.
        if (digest == "" && component == "HidHide" && tag == "v1.5.230.0" && file == "HidHide_1.5.230_x64.exe")
            digest = "sha256:F4BBBCB82E6258641B887C74BC81C4C5F66E4AA811808DFC304347687B7605F6";
        if (!digest.StartsWith("sha256:", StringComparison.Ordinal) || digest.Length != 71 || !digest[7..].All(Uri.IsHexDigit)) throw new InvalidDataException("No trusted installer SHA-256 is available.");
        long size = asset.GetProperty("size").GetInt64();
        if (size is < 1 or > 64 * 1024 * 1024) throw new InvalidDataException("Unexpected installer size.");
        return new(component, tag, file, url, digest[7..], size);
    }
}
