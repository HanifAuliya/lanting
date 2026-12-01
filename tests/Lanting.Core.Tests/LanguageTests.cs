using Lanting.Core.Localization;
using Lanting.Core.Location;
using Lanting.Core.Messages;
using Lanting.Core.Prayer;
using Lanting.Core.Settings;
using Lanting.Core.Weather;
using static Lanting.Core.Tests.WeatherTests;

namespace Lanting.Core.Tests;

/// <summary>
/// <see cref="Lang.Current"/> dipakai bersama oleh semua tes, jadi tes yang menggantinya tidak boleh
/// berjalan bersamaan dengan tes lain (yang memeriksa teks bahasa Indonesia).
/// </summary>
[CollectionDefinition(nameof(LanguageTests), DisableParallelization = true)]
public sealed class LanguageCollection;

[Collection(nameof(LanguageTests))]
public sealed class LanguageTests : IDisposable
{
    private readonly string _folder = Path.Combine(Path.GetTempPath(), "lanting-tests", Guid.NewGuid().ToString("N"));

    private string SettingsPath => Path.Combine(_folder, "settings.json");

    public void Dispose()
    {
        Lang.Current = AppLanguage.Indonesian;
        if (Directory.Exists(_folder))
        {
            Directory.Delete(_folder, recursive: true);
        }
    }

    [Theory]
    [InlineData(AppLanguage.Indonesian, "Pengaturan")]
    [InlineData(AppLanguage.English, "Settings")]
    public void Text_follows_the_current_language(AppLanguage language, string expected)
    {
        Lang.Current = language;

        Assert.Equal(expected, Lang.T("Pengaturan", "Settings"));
    }

    [Fact]
    public void Core_texts_are_translated()
    {
        Lang.Current = AppLanguage.English;

        Assert.Equal("Thunderstorm", WeatherCodes.Describe(95));
        Assert.Equal("Dhuhr", new PrayerTime(PrayerName.Dzuhur, DateTime.MinValue).Label);
    }

    [Fact]
    public async Task Cities_are_searched_in_the_current_language()
    {
        Lang.Current = AppLanguage.English;
        var handler = new FakeHandler();
        handler.Reply("language=en", """{ "results": [] }""");

        await new LocationService(new HttpClient(handler), TimeProvider.System).SearchAsync("london", CancellationToken.None);

        Assert.Single(handler.Requests);
    }

    [Fact]
    public void Choice_is_saved_and_loaded_again()
    {
        new SettingsStore(SettingsPath).Update(s => s with { Language = AppLanguage.English });

        Assert.Equal(AppLanguage.English, new SettingsStore(SettingsPath).Current.Language);
    }

    [Theory]
    [InlineData("""{ "ShowLyrics": false }""")]
    [InlineData("""{ "Language": 9 }""")]
    public void Missing_or_unknown_language_is_Indonesian(string json)
    {
        Directory.CreateDirectory(_folder);
        File.WriteAllText(SettingsPath, json);

        Assert.Equal(AppLanguage.Indonesian, new SettingsStore(SettingsPath).Current.Language);
    }
}
