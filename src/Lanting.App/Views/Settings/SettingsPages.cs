using Lanting.App.Shell;
using Lanting.Core.Location;
using Lanting.Core.Settings;
using Microsoft.UI;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.UI;
using static Lanting.App.Views.Settings.SettingsStyle;

namespace Lanting.App.Views.Settings;

/// <summary>
/// Isi keenam halaman Pengaturan. Setiap perubahan langsung disimpan dan langsung berlaku; tidak ada tombol "Simpan".
/// </summary>
internal sealed class SettingsPages : IDisposable
{
    // Urutannya sama dengan IslandBackground.
    private static readonly string[] BackgroundNames = ["Transparan", "Solid", "Hitam pekat"];

    // Urutannya sama dengan BatteryIconStyle.
    private static readonly string[] BatteryIconNames = ["Baterai", "Lingkaran"];

    private readonly SettingsStore _store;
    private readonly LocationService _location;
    private readonly SettingsPreviews _previews;
    private readonly Color _eyeColor;
    private CancellationTokenSource? _search;

    public SettingsPages(SettingsStore store, LocationService location, SettingsPreviews previews, Color eyeColor)
    {
        _store = store;
        _location = location;
        _previews = previews;
        _eyeColor = eyeColor;
        var settings = store.Current;
        All = [Island(settings), Music(settings), Dashboard(settings), Prayer(settings), Messages(settings), Devices(settings)];
    }

    /// <summary>Semua halaman, sesuai urutan menu.</summary>
    public IReadOnlyList<SettingsPage> All { get; }

    /// <summary>Batalkan pencarian kota yang masih berjalan.</summary>
    public void Dispose() => _search?.Cancel();

    private SettingsPage Island(LantingSettings settings)
    {
        var page = new SettingsPage("Island & Tampilan", "Atur bentuk, latar, wajah, dan kapan island terlihat.", "");
        page.AddRows(
            "Desain dan penampilan",
            ShapePicker.Create(settings.Mode, _eyeColor, mode => _store.Update(s => s with { Mode = mode })),
            Choice(
                "Latar island",
                "Terang atau gelap mengikuti tema Windows (Setelan > Personalisasi > Warna), kecuali Hitam pekat.",
                BackgroundNames,
                (int)settings.Background,
                index => _store.Update(s => s with { Background = (IslandBackground)index })));
        page.AddRows(
            "Interaksi dan perilaku",
            Toggle(
                "Wajah",
                "Saat tidak ada lagu, pil kecil bergantian menampilkan mata dan jam. Matanya berekspresi: berkedip, mengikuti kursor, ngantuk, cemas saat baterai lemah.",
                settings.ShowFace,
                on => _store.Update(s => s with { ShowFace = on })),
            Toggle(
                "Tampilkan pil saat tidak ada lagu",
                "Pil kecil berisi jam tetap ada di atas layar walau tidak ada yang diputar.",
                settings.ShowWhenIdle,
                on => _store.Update(s => s with { ShowWhenIdle = on })),
            Toggle(
                "Sembunyikan saat layar penuh",
                "Island hilang selama game, video, atau presentasi layar penuh.",
                settings.HideInFullscreen,
                on => _store.Update(s => s with { HideInFullscreen = on })));
        return page;
    }

    private SettingsPage Music(LantingSettings settings)
    {
        var page = new SettingsPage("Musik & Audio", "Atur lirik dan visualizer di island.", "");
        page.AddElement("Pratinjau", _previews.Media);
        page.AddRows(
            "Pengaturan tampilan",
            Toggle(
                "Tampilkan lirik",
                "Lirik dari lrclib.net, atau NetEase (music.163.com) bila tidak ketemu. Judul dan artis lagu dikirim ke sana untuk dicari.",
                settings.ShowLyrics,
                on => _store.Update(s => s with { ShowLyrics = on })),
            Toggle(
                "Visualizer bergerak",
                "Bar kecil yang bergerak saat lagu diputar. Memakai sedikit CPU (sekitar 0,5%).",
                settings.ShowVisualizer,
                on => _store.Update(s => s with { ShowVisualizer = on })));
        return page;
    }

    private SettingsPage Dashboard(LantingSettings settings)
    {
        var page = new SettingsPage("Dashboard & Cuaca", "Atur cuaca dan ikon baterai laptop di dashboard.", "")
        {
            Refresh = _previews.LoadWeather,
        };
        page.AddElement("Cuaca saat ini", _previews.Weather);
        page.AddRows(
            "Pengaturan cuaca",
            Toggle(
                "Tampilkan cuaca",
                "Cuaca dari Open-Meteo untuk kota di halaman Sholat & Lokasi. Diperbarui paling sering 30 menit sekali.",
                settings.ShowWeather,
                on => _store.Update(s => s with { ShowWeather = on })));
        page.AddElement("Baterai laptop saat ini", _previews.LaptopBattery);
        page.AddRows(
            "Pengaturan baterai laptop",
            Choice(
                "Bentuk ikon baterai",
                "Ikon baterai laptop di dashboard. Tidak tampil di PC tanpa baterai.",
                BatteryIconNames,
                (int)settings.BatteryIcon,
                index => _store.Update(s => s with { BatteryIcon = (BatteryIconStyle)index })),
            Toggle(
                "Tampilkan persen baterai",
                "Angka persen di samping ikon baterai laptop.",
                settings.ShowBatteryPercent,
                on => _store.Update(s => s with { ShowBatteryPercent = on })));
        return page;
    }

    private SettingsPage Prayer(LantingSettings settings)
    {
        var page = new SettingsPage("Sholat & Lokasi", "Atur kota dan pengingat waktu sholat.", "");
        page.AddRows("Lokasi", City(settings));
        page.AddRows(
            "Notifikasi",
            Toggle(
                "Notifikasi waktu sholat",
                "Island menampilkan \"Waktunya Dzuhur\" dan seterusnya saat masuk waktu sholat. Jadwal dihitung di laptop dengan kriteria Kemenag.",
                settings.PrayerNotifications,
                on => _store.Update(s => s with { PrayerNotifications = on })));
        page.AddElement("Jadwal sholat", _previews.Prayer);
        return page;
    }

    private SettingsPage Messages(LantingSettings settings)
    {
        var page = new SettingsPage("Notifikasi Pesan", "Pilih aplikasi yang pesannya tampil di island.", "");
        page.AddRows(
            "Aplikasi",
            Toggle(
                "WhatsApp",
                "Pesan dari aplikasi WhatsApp dan WhatsApp Web (Chrome, Edge, dll.) tampil di island. Klik untuk membukanya.",
                settings.WhatsAppNotifications,
                on => _store.Update(s => s with { WhatsAppNotifications = on }),
                ChatIcon(MessageView.WhatsAppGreen)),
            Toggle(
                "Discord",
                "Pesan dari aplikasi Discord dan Discord di browser tampil di island.",
                settings.DiscordNotifications,
                on => _store.Update(s => s with { DiscordNotifications = on }),
                ChatIcon(MessageView.DiscordBlurple)));
        return page;
    }

    private SettingsPage Devices(LantingSettings settings)
    {
        var choices = LantingSettings.LowBatteryChoices;
        var page = new SettingsPage("Baterai & Perangkat", "Atur peringatan perangkat dan cara Lanting dimulai.", "")
        {
            Refresh = _previews.StartDevices,
        };
        page.AddElement("Perangkat tersambung", _previews.Devices);
        page.AddRows(
            "Baterai perangkat",
            Toggle(
                "Baterai lemah dan hampir habis",
                "Untuk perangkat yang melaporkan baterai ke Windows (biasanya Bluetooth). Banyak dongle 2.4 GHz tidak melaporkannya.",
                settings.BatteryNotifications,
                on => _store.Update(s => s with { BatteryNotifications = on })),
            Toggle(
                "Tersambung dan terputus",
                "Pemberitahuan singkat saat perangkat Bluetooth tersambung atau terputus.",
                settings.ConnectionNotifications,
                on => _store.Update(s => s with { ConnectionNotifications = on })),
            Choice(
                "Peringatan baterai lemah",
                "Beri tahu saat baterai turun ke angka ini.",
                choices.Select(percent => $"{percent}%"),
                Math.Max(0, choices.ToList().IndexOf(settings.LowBatteryPercent)),
                index => _store.Update(s => s with { LowBatteryPercent = choices[index] })));
        page.AddRows(
            "Umum",
            Toggle("Mulai bersama Windows", "Lanting langsung berjalan setelah login.", AutoStart.IsEnabled, AutoStart.Set));
        return page;
    }

    private static Border ChatIcon(Color brand) => IconBox(MessageView.ChatGlyph, Colors.White, brand);

    /// <summary>
    /// Kota untuk cuaca dan jadwal sholat: ketik nama kota lalu pilih dari daftar, atau kembali ke otomatis.
    /// Pencarian menunggu sebentar setelah berhenti mengetik supaya tidak mengirim permintaan tiap huruf.
    /// </summary>
    private SettingsRow City(LantingSettings settings)
    {
        var description = Text(string.Empty, 12, Subtext);
        void ShowChoice(GeoLocation? city) => description.Text = city is null
            ? $"Otomatis dari alamat internet{(_location.Current is { } auto ? $" (sekarang: {auto.Place})" : string.Empty)}."
            : $"Dipilih: {city.Place}.";
        ShowChoice(settings.City);

        var results = new List<GeoLocation>();
        var box = new AutoSuggestBox { PlaceholderText = "Cari kota...", Width = 200, QueryIcon = new SymbolIcon(Symbol.Find) };
        AutomationProperties.SetName(box, "Cari kota");
        box.TextChanged += async (sender, args) =>
        {
            if (args.Reason != AutoSuggestionBoxTextChangeReason.UserInput)
            {
                return;
            }

            _search?.Cancel();
            var search = _search = new CancellationTokenSource();
            try
            {
                await Task.Delay(400, search.Token);
                var found = await _location.SearchAsync(sender.Text, search.Token);
                results.Clear();
                results.AddRange(found);
                sender.ItemsSource = found.Count > 0 ? found.Select(c => c.Place).ToList() : ["Kota tidak ditemukan"];
            }
            catch (OperationCanceledException)
            {
            }
            catch (Exception ex)
            {
                StartupLog.Write($"Cari kota gagal: {ex.Message}");
                sender.ItemsSource = new[] { "Gagal mencari (cek internet)" };
            }
        };
        box.SuggestionChosen += (sender, args) =>
        {
            var city = results.FirstOrDefault(c => c.Place == args.SelectedItem as string);
            if (city is null)
            {
                return;
            }

            _store.Update(s => s with { City = city });
            ShowChoice(city);
            sender.Text = string.Empty;
        };

        var automatic = new Button { Content = "Otomatis" };
        automatic.Click += (_, _) =>
        {
            _store.Update(s => s with { City = null });
            ShowChoice(null);
        };

        var controls = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        controls.Children.Add(box);
        controls.Children.Add(automatic);
        return Row("Kota", description, controls);
    }
}
