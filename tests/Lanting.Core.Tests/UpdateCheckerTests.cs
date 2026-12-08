using Lanting.Core.Update;

namespace Lanting.Core.Tests;

public class UpdateCheckerTests
{
    private const string ReleaseJson = """
        { "tag_name": "v0.7.0", "html_url": "https://github.com/HanifAuliya/lanting/releases/tag/v0.7.0",
          "assets": [
            { "name": "Lanting-0.7.0-win-x64-portable.zip", "browser_download_url": "https://example.test/portable.zip", "digest": "sha256:aaaa" },
            { "name": "Lanting-Setup-0.7.0.exe", "browser_download_url": "https://example.test/setup.exe", "digest": "sha256:ABCDEF01" }
          ] }
        """;

    private readonly WeatherTests.FakeHandler _handler = new();

    private UpdateChecker Checker() => new(new HttpClient(_handler) { BaseAddress = new Uri("https://api.github.com/") });

    [Theory]
    [InlineData("v0.7.0", 0, 7, 0)]
    [InlineData("V1.2.3", 1, 2, 3)]
    [InlineData("0.10.1", 0, 10, 1)]
    public void ParsesTag(string tag, int major, int minor, int build)
    {
        Assert.True(UpdateChecker.TryParseTag(tag, out var version));
        Assert.Equal(new Version(major, minor, build), version);
    }

    [Theory]
    [InlineData("latest")]
    [InlineData("")]
    public void RejectsTagWithoutVersion(string tag) => Assert.False(UpdateChecker.TryParseTag(tag, out _));

    [Fact]
    public async Task FindsNewerReleaseWithInstallerAndDigest()
    {
        _handler.Reply("releases/latest", ReleaseJson);

        var release = await Checker().FindNewerAsync(new Version(0, 6, 0, 0), CancellationToken.None);

        Assert.NotNull(release);
        Assert.Equal(new Version(0, 7, 0), release.Version);
        Assert.Equal("https://example.test/setup.exe", release.InstallerUrl);
        Assert.Equal("ABCDEF01", release.InstallerSha256);
        Assert.Equal("https://github.com/HanifAuliya/lanting/releases/tag/v0.7.0", release.PageUrl);
    }

    [Fact]
    public async Task SameVersionIsNotNewerEvenWithFourPartAssemblyVersion()
    {
        _handler.Reply("releases/latest", ReleaseJson);

        // Assembly version punya 4 angka (0.7.0.0); tanpa dipangkas, 0.7.0 dianggap lebih kecil darinya.
        Assert.Null(await Checker().FindNewerAsync(new Version(0, 7, 0, 0), CancellationToken.None));
        Assert.Null(await Checker().FindNewerAsync(new Version(0, 8, 0, 0), CancellationToken.None));
    }

    [Fact]
    public async Task ReleaseWithoutDigestHasNoChecksum()
    {
        _handler.Reply("releases/latest", """
            { "tag_name": "v0.7.0", "html_url": "https://example.test/page",
              "assets": [ { "name": "Lanting-Setup-0.7.0.exe", "browser_download_url": "https://example.test/setup.exe" } ] }
            """);

        var release = await Checker().FindNewerAsync(new Version(0, 6, 0), CancellationToken.None);

        Assert.NotNull(release);
        Assert.Null(release.InstallerSha256);
    }

    [Fact]
    public async Task ReleaseWithoutInstallerStillReportsPage()
    {
        _handler.Reply("releases/latest", """
            { "tag_name": "v0.7.0", "html_url": "https://example.test/page", "assets": [] }
            """);

        var release = await Checker().FindNewerAsync(new Version(0, 6, 0), CancellationToken.None);

        Assert.NotNull(release);
        Assert.Null(release.InstallerUrl);
        Assert.Equal("https://example.test/page", release.PageUrl);
    }
}
