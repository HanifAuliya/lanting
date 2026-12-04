using System.Runtime.InteropServices.WindowsRuntime;
using Lanting.App.Battery;
using Lanting.App.Shell;
using Lanting.App.Views.Dashboard;
using Lanting.Core.Battery;
using Lanting.Core.Island;
using Lanting.Core.Media;
using Lanting.Core.Prayer;
using Lanting.Core.Settings;
using Lanting.Core.Weather;
using Microsoft.UI;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Storage.Streams;
using static Lanting.App.Views.Settings.SettingsStyle;

namespace Lanting.App.Views.Settings;

/// <summary>
/// Pratinjau di jendela Pengaturan: lagu, cuaca, baterai laptop, jadwal sholat, dan perangkat. Semuanya data asli.
/// Hanya cuaca yang bisa mengambil data dari internet, yaitu saat halamannya dibuka. Harus di-dispose saat
/// jendela ditutup, karena sumber datanya hidup selama Lanting berjalan.
/// </summary>
internal sealed class SettingsPreviews : IDisposable
{
    private readonly IslandController _island;
    private readonly WeatherService _weather;
    private readonly PrayerModule _prayer;
    private readonly BatteryModule _battery;
    private readonly InputDeviceWatcher _inputs;
    private readonly LaptopBattery _laptopBattery;
    private readonly ClockTicker _clock;
    private readonly SettingsStore _store;
    private readonly DispatcherQueue _dispatcher = DispatcherQueue.GetForCurrentThread();

    private readonly LaptopBatteryIndicator _batteryIndicator = new(Brush(Colors.White));
    private readonly Border _batteryPill;
    private readonly TextBlock _batteryState = Text(string.Empty, 13, Subtext);
    private readonly TextBlock _songTitle = Line(string.Empty, 13, bold: true);
    private readonly TextBlock _songArtist = Line(string.Empty, 11, Subtext);
    private readonly TextBlock _lyric = Line(string.Empty, 12);
    private readonly TextBlock _songState = Text(string.Empty, 12, Teal);
    private readonly ImageBrush _art = new() { Stretch = Stretch.UniformToFill };
    private readonly CancellationTokenSource _closing = new();
    private byte[]? _artBytes;
    private int _weatherRequest;
    private bool _weatherLoading;
    private bool _weatherEnabled;
    private bool _disposed;

    public SettingsPreviews(
        IslandController island,
        WeatherService weather,
        PrayerModule prayer,
        BatteryModule battery,
        InputDeviceWatcher inputs,
        LaptopBattery laptopBattery,
        ClockTicker clock,
        SettingsStore store)
    {
        _island = island;
        _weather = weather;
        _prayer = prayer;
        _battery = battery;
        _inputs = inputs;
        _laptopBattery = laptopBattery;
        _clock = clock;
        _store = store;
        _weatherEnabled = store.Current.ShowWeather;

        Media = BuildMedia();
        _batteryPill = new Border
        {
            Child = _batteryIndicator.Root,
            MinHeight = 32,
            Padding = new Thickness(12, 4, 12, 4),
            CornerRadius = new CornerRadius(16),
            Background = Brush(Black),
        };
        _batteryState.VerticalAlignment = VerticalAlignment.Center;
        LaptopBattery = Card(Columns(12, 0, _batteryState, _batteryPill));
        _island.CurrentChanged += OnIslandChanged;
        _clock.Tick += OnTick;
        _store.Changed += OnSettingsChanged;
        _battery.DevicesChanged += OnDevicesChanged;
        _inputs.Changed += OnDevicesChanged;
        _laptopBattery.Changed += OnLaptopBatteryChanged;

        ShowSong(_island.Current?.Payload as NowPlaying);
        ShowWeather();
        ShowLaptopBattery();
        ShowPrayer();
        ShowDevices();
    }

    public Border Media { get; }

    public Border Weather { get; } = Card(new Grid());

    public Border LaptopBattery { get; }

    /// <summary><c>false</c> di PC tanpa baterai: bagian baterai laptop di Pengaturan disembunyikan.</summary>
    public bool HasLaptopBattery => _laptopBattery.Current is not null;

    public Border Prayer { get; } = Card(new Grid());

    public Border Devices { get; } = Card(new Grid());

    public void Dispose()
    {
        _disposed = true;
        _closing.Cancel();
        _island.CurrentChanged -= OnIslandChanged;
        _clock.Tick -= OnTick;
        _store.Changed -= OnSettingsChanged;
        _battery.DevicesChanged -= OnDevicesChanged;
        _inputs.Changed -= OnDevicesChanged;
        _laptopBattery.Changed -= OnLaptopBatteryChanged;
    }

    /// <summary>
    /// Ambil cuaca lalu tampilkan. <see cref="WeatherService"/> memakai ulang data yang masih segar, jadi membuka
    /// halaman ini berkali-kali tidak selalu mengirim permintaan. Tidak mengambil apa pun bila cuaca dimatikan.
    /// </summary>
    public async void LoadWeather()
    {
        if (!_store.Current.ShowWeather)
        {
            ShowWeather();
            return;
        }

        var request = ++_weatherRequest;
        _weatherLoading = true;
        ShowWeather();
        try
        {
            await _weather.GetAsync(_closing.Token);
        }
        catch (Exception ex)
        {
            if (!_disposed)
            {
                StartupLog.Write($"Pengaturan: cuaca gagal diambil: {ex.Message}");
            }
        }

        // Kota bisa sudah diganti selama menunggu; permintaan yang lebih baru yang menang.
        if (!_disposed && request == _weatherRequest)
        {
            _weatherLoading = false;
            ShowWeather();
        }
    }

    private void ShowWeather()
    {
        if (!_store.Current.ShowWeather)
        {
            Weather.Child = Text(T("Cuaca sedang dimatikan.", "Weather is turned off."), 13, Subtext);
            return;
        }

        if (_weather.Latest is not { } report)
        {
            Weather.Child = _weatherLoading ? Text(T("Memuat cuaca...", "Loading weather..."), 13, Subtext) : WeatherFailed();
            return;
        }

        var icon = new TextBlock
        {
            Text = WeatherPage.Emoji(report.Kind, report.IsDay),
            FontSize = 28,
            VerticalAlignment = VerticalAlignment.Center,
        };
        var words = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Spacing = 2 };
        words.Children.Add(Text($"{Math.Round(report.TemperatureC)}°C  {report.Description}", 16, bold: true));
        words.Children.Add(Text($"{report.Place} · Open-Meteo", 12, Subtext));
        var updated = Text($"{T("Diperbarui", "Updated")} {ClockTicker.Time(report.FetchedAt.LocalDateTime)}", 12, Subtext);
        Weather.Child = Columns(14, 1, icon, words, Badge(updated, Raised));
    }

    private Grid WeatherFailed()
    {
        var message = Text(T("Cuaca belum bisa dimuat. Cek koneksi internet.", "Couldn't load the weather. Check your internet connection."), 13, Subtext);
        message.VerticalAlignment = VerticalAlignment.Center;
        var retry = new Button { Content = T("Coba lagi", "Try again") };
        retry.Click += (_, _) => LoadWeather();
        return Columns(12, 0, message, retry);
    }

    /// <summary>Mulai memantau keyboard dan mouse (sekali saja), lalu tampilkan daftarnya.</summary>
    public void StartDevices()
    {
        _inputs.Start();
        ShowDevices();
    }

    private Border BuildMedia()
    {
        var art = new Border
        {
            Width = 34,
            Height = 34,
            CornerRadius = new CornerRadius(17),
            Background = Brush(Raised),
            Child = new Grid
            {
                Children =
                {
                    new FontIcon { Glyph = "", FontSize = 14, Foreground = Brush(Subtext) },
                    new Border { CornerRadius = new CornerRadius(17), Background = _art },
                },
            },
        };
        var song = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
        song.Children.Add(_songTitle);
        song.Children.Add(_songArtist);
        _lyric.MaxWidth = 200;
        _lyric.FontStyle = Windows.UI.Text.FontStyle.Italic;

        var pill = new Border
        {
            MaxWidth = 460,
            Padding = new Thickness(8, 6, 18, 6),
            Margin = new Thickness(0, 12, 0, 4),
            CornerRadius = new CornerRadius(24),
            Background = Brush(Black),
            Child = Columns(12, 1, art, song, _lyric),
        };

        var heading = Text(T("Lagu di island", "Song on the island"), 13, Subtext);
        heading.VerticalAlignment = VerticalAlignment.Center;
        var stack = new StackPanel();
        stack.Children.Add(Columns(12, 0, heading, Badge(_songState, TealTint)));
        stack.Children.Add(pill);
        return Card(stack);
    }

    private void OnIslandChanged(object? sender, IslandContent? content)
    {
        // Notifikasi (pesan, baterai, sholat) hanya menutupi lagu sebentar, jadi lagu terakhir dibiarkan.
        if (content is null || content.Payload is NowPlaying)
        {
            Post(() => ShowSong(content?.Payload as NowPlaying));
        }
    }

    private void OnTick(object? sender, DateTime now)
    {
        ShowWeather();
        ShowPrayer();
    }

    private void OnSettingsChanged(object? sender, LantingSettings settings) => Post(() =>
    {
        // Baru dinyalakan: langsung ambil cuacanya. Perubahan lain cukup menggambar ulang.
        var turnedOn = settings.ShowWeather && !_weatherEnabled;
        _weatherEnabled = settings.ShowWeather;
        if (turnedOn)
        {
            LoadWeather();
        }
        else
        {
            ShowWeather();
        }

        ShowLaptopBattery();
        ShowPrayer();
        ShowDevices();
    });

    private void OnDevicesChanged(object? sender, EventArgs e) => Post(ShowDevices);

    private void OnLaptopBatteryChanged(object? sender, EventArgs e) => Post(ShowLaptopBattery);

    // Event bisa datang dari thread lain, dan bisa baru sampai di sini setelah jendela ditutup.
    private void Post(Action action) => _dispatcher.TryEnqueue(() =>
    {
        if (!_disposed)
        {
            action();
        }
    });

    private void ShowSong(NowPlaying? song)
    {
        _songState.Text = song is null ? T("Tidak ada lagu", "No song") : song.IsPlaying ? T("Sedang diputar", "Playing") : T("Dijeda", "Paused");
        _songTitle.Text = song?.Title ?? T("Belum ada lagu", "No song yet");
        _songArtist.Text = song is null ? T("Putar lagu untuk melihatnya di sini", "Play a song to see it here") : song.Artist;
        _songArtist.Visibility = _songArtist.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        _lyric.Text = song?.Lyric ?? string.Empty;
        if (!ReferenceEquals(_artBytes, song?.Thumbnail))
        {
            _artBytes = song?.Thumbnail;
            _ = ShowArtAsync(_artBytes);
        }
    }

    private async Task ShowArtAsync(byte[]? bytes)
    {
        BitmapImage? image = null;
        if (bytes is not null)
        {
            try
            {
                using var stream = new InMemoryRandomAccessStream();
                await stream.WriteAsync(bytes.AsBuffer());
                stream.Seek(0);
                var bitmap = new BitmapImage { DecodePixelType = DecodePixelType.Logical, DecodePixelWidth = 68 };
                await bitmap.SetSourceAsync(stream);
                image = bitmap;
            }
            catch (Exception ex)
            {
                StartupLog.Write($"Pengaturan: gambar album gagal dibaca: {ex.Message}");
            }
        }

        // Lagu bisa sudah berganti, atau jendela sudah ditutup, selama gambar dibaca.
        if (!_disposed && ReferenceEquals(bytes, _artBytes))
        {
            _art.ImageSource = image;
        }
    }

    private void ShowLaptopBattery()
    {
        var battery = _laptopBattery.Current;
        var settings = _store.Current;
        _batteryIndicator.Show(battery, settings.BatteryIcon, settings.ShowBatteryPercent, isDark: true);
        _batteryPill.Visibility = battery is null ? Visibility.Collapsed : Visibility.Visible;
        _batteryState.Text = battery switch
        {
            null => T(
                "Tidak ada baterai laptop, jadi ikonnya tidak tampil di dashboard.",
                "No laptop battery, so the icon isn't shown on the dashboard."),
            { PluggedIn: true } => T("Charger tersambung", "Charger connected"),
            _ => T("Memakai baterai", "On battery"),
        };
    }

    private void ShowPrayer()
    {
        if (_prayer.Today() is not { } schedule)
        {
            Prayer.Child = Text(T(
                "Lokasi belum diketahui. Pilih kota di atas, atau sambungkan internet lalu buka halaman Sholat di dashboard.",
                "Location unknown. Choose a city above, or connect to the internet and open the Prayer page on the dashboard."), 13, Subtext);
            return;
        }

        var offset = schedule.Location.UtcOffset(schedule.Now);
        var zone = $"UTC{(offset < TimeSpan.Zero ? "-" : "+")}{offset:h\\:mm}";
        var place = Line($"{schedule.Location.Place} · {ClockTicker.Date(schedule.Now)}", 13, bold: true);

        var times = new Grid { ColumnSpacing = 8 };
        foreach (var time in schedule.Today.Where(t => t.IsPrayer))
        {
            // Setelah Isya, waktu berikutnya adalah Subuh besok.
            var isNext = time.Name == schedule.Next.Name;
            var tomorrow = isNext && schedule.Next.Time.Date > schedule.Now.Date;
            var note = !isNext ? string.Empty : tomorrow ? T("Besok", "Tomorrow") : T("Berikutnya", "Next");
            var cell = PrayerCell(isNext ? schedule.Next : time, note);
            Grid.SetColumn(cell, times.ColumnDefinitions.Count);
            times.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            times.Children.Add(cell);
        }

        var stack = new StackPanel { Spacing = 12 };
        stack.Children.Add(Columns(12, 0, place, Badge(Text(zone, 12, Subtext), Raised)));
        stack.Children.Add(times);
        Prayer.Child = stack;
    }

    /// <param name="note">Keterangan untuk waktu berikutnya; kosong untuk waktu lain.</param>
    private static Border PrayerCell(PrayerTime time, string note)
    {
        var isNext = note.Length > 0;
        var stack = new StackPanel { Spacing = 4 };
        TextBlock[] lines =
        [
            Text(PrayerPage.Emoji(time.Name), 18),
            Text(time.Label, 12, isNext ? Teal : Subtext),
            Text(ClockTicker.Time(time.Time), 15, isNext ? Teal : null, bold: true),
            Text(note, 11, Teal),
        ];
        foreach (var line in lines)
        {
            line.HorizontalAlignment = HorizontalAlignment.Center;
            stack.Children.Add(line);
        }

        var cell = Card(stack, padding: 8);
        cell.Background = Brush(isNext ? TealTint : Raised);
        cell.BorderBrush = Brush(isNext ? TealPressed : Stroke);
        return cell;
    }

    private void ShowDevices()
    {
        var devices = DeviceList.Merge(_inputs.Devices, _battery.Devices).Where(d => d.Connected).ToList();
        if (devices.Count == 0)
        {
            Devices.Child = Text(T(
                "Tidak ada keyboard, mouse, atau perangkat Bluetooth yang tersambung.",
                "No keyboard, mouse, or Bluetooth device connected."), 13, Subtext);
            return;
        }

        var low = _store.Current.LowBatteryPercent;
        var stack = new StackPanel { Spacing = 12 };
        foreach (var device in devices)
        {
            var words = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            words.Children.Add(Line(device.Name, 14));
            words.Children.Add(Text(DevicesPage.Describe(device), 12, Subtext));
            var icon = IconBox(DevicesPage.DeviceGlyph(device.Kind), Teal, TealTint);
            if (device.Percent is { } percent)
            {
                var color = percent <= Math.Min(10, low / 2) ? Red : percent <= low ? Amber : Teal;
                stack.Children.Add(Columns(14, 1, icon, words, Badge(Text($"{percent}%", 12, color, bold: true), Raised)));
            }
            else
            {
                stack.Children.Add(Columns(14, 1, icon, words));
            }
        }

        Devices.Child = stack;
    }
}
