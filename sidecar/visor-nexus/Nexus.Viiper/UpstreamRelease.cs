using System.Net;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text.Json;

namespace Nexus.Viiper;

public sealed record UpstreamRelease(string Tag, string AssetName, Uri Download, string Sha256, long Size);

/// <summary>Resolve only stable Alia5 Windows assets; verify bytes before handing them to setup.</summary>
public static class UpstreamReleases
{
    public const string Repository = "Alia5/VIIPER";
    public static readonly Uri Latest = new("https://api.github.com/repos/Alia5/VIIPER/releases/latest");
    public static UpstreamRelease Parse(string json, string architecture = "amd64")
    {
        if (architecture is not ("amd64" or "arm64")) throw new ArgumentException("Unsupported Windows architecture.");
        using var doc = JsonDocument.Parse(json);
        var root = doc.RootElement;
        if (root.GetProperty("draft").GetBoolean() || root.GetProperty("prerelease").GetBoolean())
            throw new InvalidDataException("A stable VIIPER release is required.");
        string tag = root.GetProperty("tag_name").GetString() ?? "";
        if (!Version.TryParse(tag.TrimStart('v'), out var version) || version < new Version(0, 9, 0))
            throw new InvalidDataException("VIIPER 0.9.0 or newer is required.");
        string name = $"viiper-windows-{architecture}.exe";
        var matches = root.GetProperty("assets").EnumerateArray()
            .Where(a => a.GetProperty("name").GetString() == name).ToArray();
        if (matches.Length != 1) throw new InvalidDataException("The stable Windows executable was not found uniquely.");
        var asset = matches[0];
        var uri = new Uri(asset.GetProperty("browser_download_url").GetString()!);
        string expectedPath = $"/Alia5/VIIPER/releases/download/{Uri.EscapeDataString(tag)}/{name}";
        if (uri.Scheme != "https" || uri.Host != "github.com" || uri.AbsolutePath != expectedPath || !string.IsNullOrEmpty(uri.Query))
            throw new InvalidDataException("The VIIPER download is outside the official release.");
        string digest = asset.GetProperty("digest").GetString() ?? "";
        if (!digest.StartsWith("sha256:", StringComparison.Ordinal) || digest.Length != 71 || !digest[7..].All(Uri.IsHexDigit))
            throw new InvalidDataException("GitHub did not provide a SHA-256 digest.");
        long size = asset.GetProperty("size").GetInt64();
        if (size is < 1 or > 64 * 1024 * 1024) throw new InvalidDataException("Unexpected VIIPER executable size.");
        return new(tag, name, uri, digest[7..], size);
    }

    public static async Task<UpstreamRelease> CheckAsync(HttpClient client, CancellationToken token)
    {
        using var request = new HttpRequestMessage(HttpMethod.Get, Latest);
        request.Headers.UserAgent.ParseAdd("DS4Windows-Nexus/1.0");
        request.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/vnd.github+json"));
        using var response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, token).ConfigureAwait(false);
        response.EnsureSuccessStatusCode();
        if (response.Content.Headers.ContentLength > 1024 * 1024) throw new InvalidDataException("Release response is too large.");
        await using var input = await response.Content.ReadAsStreamAsync(token).ConfigureAwait(false);
        using var output = new MemoryStream();
        var buffer = new byte[8192];
        int read;
        while ((read = await input.ReadAsync(buffer, token).ConfigureAwait(false)) != 0)
        {
            if (output.Length + read > 1024 * 1024) throw new InvalidDataException("Release response is too large.");
            output.Write(buffer, 0, read);
        }
        return Parse(System.Text.Encoding.UTF8.GetString(output.ToArray()));
    }

    public static async Task VerifyAsync(string path, UpstreamRelease release, CancellationToken token)
    {
        await using var stream = File.OpenRead(path);
        if (stream.Length != release.Size) throw new InvalidDataException("VIIPER download size mismatch.");
        byte[] digest = await SHA256.HashDataAsync(stream, token).ConfigureAwait(false);
        if (!CryptographicOperations.FixedTimeEquals(digest, Convert.FromHexString(release.Sha256)))
            throw new InvalidDataException("VIIPER download checksum mismatch.");
    }

    public static void Verify(string path, UpstreamRelease release)
    {
        using var stream = File.OpenRead(path);
        if (stream.Length != release.Size) throw new InvalidDataException("VIIPER download size mismatch.");
        if (!CryptographicOperations.FixedTimeEquals(SHA256.HashData(stream), Convert.FromHexString(release.Sha256)))
            throw new InvalidDataException("VIIPER download checksum mismatch.");
    }
}
