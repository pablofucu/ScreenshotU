// Nexus modifications © EmuCores 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;

namespace DS4Windows;

internal sealed record NexusGithubRelease(string Version, string PageUrl, string DownloadUrl, long Size, string Sha256);

internal sealed class NexusGithubUpdates
{
    internal const string Repository = "https://github.com/emucores/DS4WindowsNexus";
    internal const string ReleasesPage = Repository + "/releases";
    internal const string AssetName = "DS4Windows-Nexus-x64.zip";
    internal const long MaximumPackageBytes = 256L * 1024 * 1024;
    static readonly HttpClient SharedClient = new() { Timeout = TimeSpan.FromMinutes(5) };
    readonly HttpClient client;
    internal NexusGithubUpdates(HttpClient client = null) => this.client = client ?? SharedClient;

    internal async Task<NexusGithubRelease> CheckAsync(CancellationToken token = default)
    {
        using var deadline = CancellationTokenSource.CreateLinkedTokenSource(token);
        deadline.CancelAfter(TimeSpan.FromSeconds(20));
        using var request = new HttpRequestMessage(HttpMethod.Get,
            "https://api.github.com/repos/emucores/DS4WindowsNexus/releases?per_page=100");
        request.Headers.UserAgent.ParseAdd("DS4Windows-Nexus/1.0");
        request.Headers.Accept.ParseAdd("application/vnd.github+json");
        using var response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, deadline.Token).ConfigureAwait(false);
        if (response.StatusCode == HttpStatusCode.Forbidden || response.StatusCode == HttpStatusCode.TooManyRequests)
            throw new IOException("GitHub is limiting update checks. Please try again later.");
        response.EnsureSuccessStatusCode();
        using var stream = await response.Content.ReadAsStreamAsync(deadline.Token).ConfigureAwait(false);
        using var body = new MemoryStream();
        var buffer = new byte[8192];
        int read;
        while ((read = await stream.ReadAsync(buffer, deadline.Token).ConfigureAwait(false)) > 0)
        {
            if (body.Length + read > 2 * 1024 * 1024) throw new IOException("GitHub update information exceeds the supported size.");
            body.Write(buffer, 0, read);
        }
        return Parse(body.ToArray());
    }

    internal static NexusGithubRelease Parse(byte[] json)
    {
        using var document = JsonDocument.Parse(json, new JsonDocumentOptions { MaxDepth = 32 });
        if (document.RootElement.ValueKind != JsonValueKind.Array) throw new IOException("Invalid GitHub release response.");
        NexusGithubRelease latest = null;
        foreach (var release in document.RootElement.EnumerateArray())
        {
            if (!release.TryGetProperty("draft", out var draft) || draft.ValueKind != JsonValueKind.False ||
                !release.TryGetProperty("prerelease", out var preview) || preview.ValueKind != JsonValueKind.False) continue;
            string tag = GetString(release, "tag_name");
            if (!Regex.IsMatch(tag, @"^v?\d+\.\d+\.\d+$") || !Version.TryParse(tag.TrimStart('v'), out var version)) continue;
            string page = Repository + "/releases/tag/" + tag;
            if (GetString(release, "html_url") != page || !release.TryGetProperty("assets", out var assets) || assets.ValueKind != JsonValueKind.Array) continue;
            var matches = assets.EnumerateArray().Where(a => GetString(a, "name") == AssetName).ToArray();
            if (matches.Length != 1) continue;
            var asset = matches[0];
            string url = Repository + "/releases/download/" + tag + "/" + AssetName;
            string digest = GetString(asset, "digest");
            if (GetString(asset, "browser_download_url") != url || !Regex.IsMatch(digest, @"^sha256:[a-fA-F0-9]{64}$") ||
                !asset.TryGetProperty("size", out var sizeProperty) || !sizeProperty.TryGetInt64(out long size) || size <= 0 || size > MaximumPackageBytes) continue;
            if (latest == null || version > Version.Parse(latest.Version)) latest = new(version.ToString(), page, url, size, digest[7..]);
        }
        return latest;
    }

    static string GetString(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() ?? "" : "";

    internal static bool IsNewer(string offered, string installed) =>
        Version.TryParse(offered, out var remote) && Version.TryParse(installed.Split('-')[0], out var local) && remote > local;

    internal async Task DownloadAsync(NexusGithubRelease release, string destination, IProgress<int> progress, CancellationToken token)
    {
        // Revalidate even a programmatically constructed record before making a request.
        if (release == null || !Regex.IsMatch(release.Version, @"^\d+\.\d+\.\d+$") ||
            !Regex.IsMatch(release.Sha256, @"^[a-fA-F0-9]{64}$") || release.Size <= 0 || release.Size > MaximumPackageBytes ||
            !new[] { "v" + release.Version, release.Version }.Any(tag => release.DownloadUrl == Repository + "/releases/download/" + tag + "/" + AssetName))
            throw new IOException("Invalid Nexus update download.");
        string temporary = destination + "." + Guid.NewGuid().ToString("N") + ".partial";
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, release.DownloadUrl);
            request.Headers.UserAgent.ParseAdd("DS4Windows-Nexus/1.0");
            using var response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, token).ConfigureAwait(false);
            response.EnsureSuccessStatusCode();
            if (response.Content.Headers.ContentLength is long length && length != release.Size) throw new IOException("The update size does not match GitHub.");
            await using var stream = await response.Content.ReadAsStreamAsync(token).ConfigureAwait(false);
            using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
            long total = 0;
            await using (var file = new FileStream(temporary, FileMode.CreateNew, FileAccess.Write, FileShare.None, 81920, true))
            {
                var buffer = new byte[81920];
                int read;
                while ((read = await stream.ReadAsync(buffer, token).ConfigureAwait(false)) > 0)
                {
                    total += read;
                    if (total > release.Size) throw new IOException("The update exceeds its expected size.");
                    hash.AppendData(buffer, 0, read);
                    await file.WriteAsync(buffer.AsMemory(0, read), token).ConfigureAwait(false);
                    progress?.Report((int)(100 * total / release.Size));
                }
            }
            if (total != release.Size || !string.Equals(Convert.ToHexString(hash.GetHashAndReset()), release.Sha256, StringComparison.OrdinalIgnoreCase))
                throw new IOException("Update verification failed. The downloaded file was discarded.");
            token.ThrowIfCancellationRequested();
            File.Move(temporary, destination, overwrite: true);
        }
        finally { if (File.Exists(temporary)) File.Delete(temporary); }
    }
}
