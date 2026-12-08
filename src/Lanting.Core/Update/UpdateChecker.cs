using System.Net.Http.Json;
using System.Text.Json.Serialization;

namespace Lanting.Core.Update;

/// <summary>Rilis yang lebih baru dari versi yang sedang jalan.</summary>
public sealed record ReleaseInfo(Version Version, string PageUrl, string? InstallerUrl, string? InstallerSha256);

/// <summary>Bertanya ke GitHub Releases apakah ada versi Lanting yang lebih baru.</summary>
public sealed class UpdateChecker
{
    private readonly HttpClient _http;

    /// <param name="http">HttpClient dengan BaseAddress https://api.github.com/ dan User-Agent aplikasi.</param>
    public UpdateChecker(HttpClient http)
    {
        _http = http;
    }

    /// <summary><c>null</c> bila tidak ada versi yang lebih baru.</summary>
    public async Task<ReleaseInfo?> FindNewerAsync(Version current, CancellationToken cancellationToken)
    {
        var release = await _http.GetFromJsonAsync<GitHubRelease>(
            "repos/HanifAuliya/lanting/releases/latest", cancellationToken
        ).ConfigureAwait(false);

        if (release is null || !TryParseTag(release.TagName, out var latest)) return null;

        // Bandingkan 3 angka saja: assembly memberi 0.6.0.0, tag memberi 0.6.0.
        var running = new Version(current.Major, current.Minor, Math.Max(current.Build, 0));

        if (latest <= running) return null;

        var installer = release.Assets.FirstOrDefault(a => a.Name.StartsWith("Lanting-Setup-", StringComparison.OrdinalIgnoreCase) && a.Name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase));

        // GitHub menulis sidik jari sebagai "sha256:abc123..."; simpan bagian hex-nya saja.
        var sha256 = installer?.Digest is {} digest && digest.StartsWith("sha256:", StringComparison.OrdinalIgnoreCase) ? digest["sha256:".Length..] : null;

        return new ReleaseInfo(latest, release.HtmlUrl, installer?.DownloadUrl, sha256);
    }

    /// <summary>"v0.7.0" menjadi 0.7.0.</summary>
    public static bool TryParseTag(string tag, out Version version) =>
        Version.TryParse(tag.TrimStart('v', 'V'), out version!);

    private sealed record GitHubRelease(
        [property: JsonPropertyName("tag_name")] string TagName,
        [property: JsonPropertyName("html_url")] string HtmlUrl,
        [property: JsonPropertyName("assets")] List<GitHubAsset> Assets);

    private sealed record GitHubAsset(
        [property: JsonPropertyName("name")] string Name,
        [property: JsonPropertyName("browser_download_url")] string DownloadUrl,
        [property: JsonPropertyName("digest")] string? Digest);
}
