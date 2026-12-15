using System.Diagnostics;
using Lanting.App.Shell;
using Lanting.Core.Localization;
using Lanting.Core.Location;
using Lanting.Core.Settings;
using Microsoft.UI;
using Microsoft.UI.Xaml;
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
    private static string[] BackgroundNames => [T("Transparan", "Translucent"), "Solid", T("Hitam pekat", "Pure black")];

    // Urutannya sama dengan BatteryIconStyle.
    private static string[] BatteryIconNames => [T("Baterai", "Battery"), T("Lingkaran", "Circle")];

    // Urutannya sama dengan AppLanguage. Tidak diterjemahkan, supaya setiap orang bisa mengenali bahasanya.
    private static readonly string[] LanguageNames = ["Bahasa Indonesia", "English"];

    private readonly SettingsStore _store;
    private readonly LocationService _location;
    private readonly SettingsPreviews _previews;
    private readonly Color _eyeColor;
    private readonly Action _restart;
    private readonly AppUpdater _updater;
    private readonly Action<string> _install;
    private CancellationTokenSource? _search;

    public SettingsPages(SettingsStore store, LocationService location, SettingsPreviews previews, Color eyeColor, Action restart, AppUpdater updater, Action<string> install)
    {
        _store = store;
        _location = location;
        _previews = previews;
        _eyeColor = eyeColor;
        _restart = restart;
        _updater = updater;
        _install = install;
        var settings = store.Current;
        All = [Island(settings), Music(settings), Weather(settings), Prayer(settings), Messages(settings), Devices(settings), General(settings)];
    }

    /// <summary>Semua halaman, sesuai urutan menu.</summary>
    public IReadOnlyList<SettingsPage> All { get; }

    /// <summary>Batalkan pencarian kota yang masih berjalan.</summary>
    public void Dispose() => _search?.Cancel();

    private SettingsPage Island(LantingSettings settings)
    {
        var page = new SettingsPage(T("Island & Tampilan", "Island & Appearance"), T("Atur bentuk, latar, wajah, dan kapan island terlihat.", "Set the shape, background, face, and when the island is visible."), "");
        page.AddRows(
            T("Desain dan penampilan", "Design and appearance"),
            ShapePicker.Create(settings.Mode, _eyeColor, mode => _store.Update(s => s with { Mode = mode })),
            Choice(
                T("Latar island", "Island background"),
                T(
                    "Terang atau gelap mengikuti tema Windows (Setelan > Personalisasi > Warna), kecuali Hitam pekat.",
                    "Light or dark follows your Windows theme (Settings > Personalization > Colors), except Pure black."),
                BackgroundNames,
                (int)settings.Background,
                index => _store.Update(s => s with { Background = (IslandBackground)index })));
        page.AddRows(
            T("Interaksi dan perilaku", "Interaction and behavior"),
            Toggle(
                T("Wajah", "Face"),
                T(
                    "Saat tidak ada lagu, pil kecil bergantian menampilkan mata dan jam. Matanya berekspresi: berkedip, mengikuti kursor, ngantuk, cemas saat baterai lemah.",
                    "When nothing is playing, the small pill alternates between eyes and the clock. The eyes are expressive: they blink, follow the cursor, get sleepy, and worry when the battery is low."),
                settings.ShowFace,
                on => _store.Update(s => s with { ShowFace = on })),
            Toggle(
                T("Tampilkan pil saat tidak ada lagu", "Show the pill when nothing is playing"),
                T(
                    "Pil kecil berisi jam tetap ada di atas layar walau tidak ada yang diputar.",
                    "The small pill with the clock stays at the top of the screen even when nothing is playing."),
                settings.ShowWhenIdle,
                on => _store.Update(s => s with { ShowWhenIdle = on })),
            Toggle(
                T("Kecilkan saat window di-maximize", "Tuck away over maximized windows"),
                T(
                    "Pil tinggal garis tipis di tepi atas supaya tidak menutupi aplikasi. Matikan agar lirik tetap terlihat.",
                    "The pill shrinks to a thin line at the top edge so it doesn't cover the app. Turn off to keep lyrics visible."),
                settings.TuckWhenMaximized,
                on => _store.Update(s => s with { TuckWhenMaximized = on })));
        return page;
    }

    private SettingsPage Music(LantingSettings settings)
    {
        var page = new SettingsPage(T("Musik & Audio", "Music & Audio"), T("Atur lirik dan visualizer di island.", "Set up lyrics and the visualizer on the island."), "");
        page.AddElement(T("Pratinjau", "Preview"), _previews.Media);
        page.AddRows(
            T("Pengaturan tampilan", "Display settings"),
            Toggle(
                T("Tampilkan lirik", "Show lyrics"),
                T(
                    "Lirik dari lrclib.net, atau NetEase (music.163.com) bila tidak ketemu. Judul dan artis lagu dikirim ke sana untuk dicari.",
                    "Lyrics come from lrclib.net, or NetEase (music.163.com) if none are found. The song title and artist are sent there for the search."),
                settings.ShowLyrics,
                on => _store.Update(s => s with { ShowLyrics = on })),
            Toggle(
                T("Visualizer bergerak", "Animated visualizer"),
                T(
                    "Bar kecil yang bergerak saat lagu diputar. Memakai sedikit CPU (sekitar 0,5%).",
                    "Small bars that move while a song plays. Uses a little CPU (about 0.5%)."),
                settings.ShowVisualizer,
                on => _store.Update(s => s with { ShowVisualizer = on })));
        return page;
    }

    private SettingsPage Weather(LantingSettings settings)
    {
        var page = new SettingsPage(T("Cuaca", "Weather"), T("Atur cuaca yang tampil di dashboard.", "Set up the weather shown on the dashboard."), "")
        {
            Refresh = _previews.LoadWeather,
        };
        page.AddElement(T("Cuaca saat ini", "Current weather"), _previews.Weather);
        page.AddRows(
            T("Pengaturan cuaca", "Weather settings"),
            Toggle(
                T("Tampilkan cuaca", "Show weather"),
                T(
                    "Cuaca dari Open-Meteo untuk kota di halaman Sholat & Lokasi. Diperbarui paling sering 30 menit sekali.",
                    "Weather from Open-Meteo for the city on the Prayer & Location page. Updated at most every 30 minutes."),
                settings.ShowWeather,
                on => _store.Update(s => s with { ShowWeather = on })));
        return page;
    }

    private SettingsPage Prayer(LantingSettings settings)
    {
        var page = new SettingsPage(T("Sholat & Lokasi", "Prayer & Location"), T("Atur kota dan pengingat waktu sholat.", "Set your city and prayer time reminders."), "");
        page.AddRows(T("Lokasi", "Location"), City(settings));
        page.AddRows(
            T("Notifikasi", "Notifications"),
            Toggle(
                T("Notifikasi waktu sholat", "Prayer time notifications"),
                T(
                    "Island menampilkan \"Waktunya Dzuhur\" dan seterusnya saat masuk waktu sholat. Jadwal dihitung di laptop dengan kriteria Kemenag.",
                    "The island shows \"Time for Dhuhr\" and so on when a prayer time begins. Times are calculated on your laptop using the criteria of Kemenag (Indonesia's Ministry of Religious Affairs)."),
                settings.PrayerNotifications,
                on => _store.Update(s => s with { PrayerNotifications = on })));
        page.AddElement(T("Jadwal sholat", "Prayer times"), _previews.Prayer);
        return page;
    }

    private SettingsPage Messages(LantingSettings settings)
    {
        var page = new SettingsPage(T("Notifikasi Pesan", "Message Notifications"), T("Pilih aplikasi yang pesannya tampil di island.", "Choose which apps show messages on the island."), "");
        page.AddRows(
            T("Aplikasi", "Apps"),
            Toggle(
                "WhatsApp",
                T(
                    "Pesan dari aplikasi WhatsApp dan WhatsApp Web (Chrome, Edge, dll.) tampil di island. Klik untuk membukanya.",
                    "Messages from the WhatsApp app and WhatsApp Web (Chrome, Edge, etc.) appear on the island. Click one to open it."),
                settings.WhatsAppNotifications,
                on => _store.Update(s => s with { WhatsAppNotifications = on }),
                ChatIcon(MessageView.WhatsAppGreen)),
            Toggle(
                "Discord",
                T(
                    "Pesan dari aplikasi Discord dan Discord di browser tampil di island.",
                    "Messages from the Discord app and Discord in a browser appear on the island."),
                settings.DiscordNotifications,
                on => _store.Update(s => s with { DiscordNotifications = on }),
                ChatIcon(MessageView.DiscordBlurple)));
        return page;
    }

    private SettingsPage Devices(LantingSettings settings)
    {
        var choices = LantingSettings.LowBatteryChoices;
        var page = new SettingsPage(
            T("Baterai & Perangkat", "Battery & Devices"),
            _previews.HasLaptopBattery
                ? T("Atur baterai laptop dan peringatan untuk perangkat seperti mouse dan keyboard.", "Set up the laptop battery and alerts for devices like your mouse and keyboard.")
                : T("Atur peringatan untuk perangkat seperti mouse dan keyboard.", "Set up alerts for devices like your mouse and keyboard."),
            "")
        {
            Refresh = _previews.StartDevices,
        };
        // Di PC tanpa baterai, ikonnya tidak tampil di dashboard, jadi pengaturannya juga tidak perlu.
        if (_previews.HasLaptopBattery)
        {
            page.AddElement(T("Baterai laptop saat ini", "Current laptop battery"), _previews.LaptopBattery);
            page.AddRows(
                T("Pengaturan baterai laptop", "Laptop battery settings"),
                Choice(
                    T("Bentuk ikon baterai", "Battery icon style"),
                    T("Ikon baterai laptop di dashboard.", "The laptop battery icon on the dashboard."),
                    BatteryIconNames,
                    (int)settings.BatteryIcon,
                    index => _store.Update(s => s with { BatteryIcon = (BatteryIconStyle)index })),
                Toggle(
                    T("Tampilkan persen baterai", "Show battery percentage"),
                    T(
                        "Angka persen di samping ikon baterai laptop.",
                        "The percentage next to the laptop battery icon."),
                    settings.ShowBatteryPercent,
                    on => _store.Update(s => s with { ShowBatteryPercent = on })));
        }

        page.AddElement(T("Perangkat tersambung", "Connected devices"), _previews.Devices);
        page.AddRows(
            T("Baterai perangkat", "Device battery"),
            Toggle(
                T("Baterai lemah dan hampir habis", "Low and almost empty battery"),
                T(
                    "Untuk perangkat yang melaporkan baterai ke Windows (biasanya Bluetooth). Banyak dongle 2.4 GHz tidak melaporkannya.",
                    "For devices that report their battery to Windows (usually Bluetooth). Many 2.4 GHz dongles don't."),
                settings.BatteryNotifications,
                on => _store.Update(s => s with { BatteryNotifications = on })),
            Toggle(
                T("Tersambung dan terputus", "Connected and disconnected"),
                T(
                    "Pemberitahuan singkat saat perangkat Bluetooth tersambung atau terputus.",
                    "A short notification when a Bluetooth device connects or disconnects."),
                settings.ConnectionNotifications,
                on => _store.Update(s => s with { ConnectionNotifications = on })),
            Choice(
                T("Peringatan baterai lemah", "Low battery alert"),
                T(
                    "Beri tahu saat baterai turun ke angka ini.",
                    "Notify me when the battery drops to this level."),
                choices.Select(percent => $"{percent}%"),
                Math.Max(0, choices.ToList().IndexOf(settings.LowBatteryPercent)),
                index => _store.Update(s => s with { LowBatteryPercent = choices[index] })));
        return page;
    }

    private SettingsPage General(LantingSettings settings)
    {
        var page = new SettingsPage(T("Umum", "General"), T("Atur bahasa, cara Lanting dimulai, dan pembaruan.", "Set the language, how Lanting starts, and updates."), "");
        page.AddRows(T("Bahasa", "Language"), Language(settings));
        page.AddRows(T("Memulai", "Startup"), Toggle(T("Mulai bersama Windows", "Start with Windows"), T("Lanting langsung berjalan setelah login.", "Lanting starts right after you sign in."), AutoStart.IsEnabled, AutoStart.Set));
        page.AddRows(
            T("Pembaruan", "Updates"),
            Toggle(
                T("Perbarui otomatis", "Update automatically"),
                T(
                    "Pasang versi baru dari GitHub tanpa bertanya. Lanting tertutup sebentar lalu menyala lagi.",
                    "Install new versions from GitHub without asking. Lanting closes briefly and starts again."),
                settings.AutoUpdate,
                on => _store.Update(s => s with { AutoUpdate = on })),
            CheckForUpdates());
        return page;
    }

    /// <summary>Tombol "Periksa sekarang": cek GitHub, lalu unduh dan pasang bila ada versi baru.</summary>
    private SettingsRow CheckForUpdates()
    {
        var status = Text(T("Versi terpasang: ", "Installed version: ") + $"v{AppUpdater.CurrentVersion.ToString(3)}", 12, Subtext);
        var button = new Button { Content = T("Periksa sekarang", "Check now") };

        // Diisi bila versi portable menemukan rilis baru: klik berikutnya membuka halaman unduhan.
        string? releasePage = null;

        button.Click += async (_, _) =>
        {
            if (releasePage is not null)
            {
                Process.Start(new ProcessStartInfo(releasePage) { UseShellExecute = true });
                return;
            }

            button.IsEnabled = false;
            try
            {
                status.Text = T("Memeriksa…", "Checking…");
                var release = await _updater.CheckAsync(CancellationToken.None);
                if (release is null)
                {
                    status.Text = T("Lanting sudah versi terbaru.", "Lanting is up to date.");
                    return;
                }

                if (!AppUpdater.IsInstalled)
                {
                    // Versi portable tidak bisa memasang sendiri; arahkan ke halaman unduhan.
                    status.Text = T($"Versi {release.Version} tersedia.", $"Version {release.Version} is available.");
                    button.Content = T("Buka halaman unduhan", "Open download page");
                    releasePage = release.PageUrl;
                    return;
                }

                status.Text = T($"Mengunduh versi {release.Version}…", $"Downloading version {release.Version}…");
                var installer = await _updater.DownloadAsync(release, CancellationToken.None);
                status.Text = T("Memasang… Lanting akan menyala lagi.", "Installing… Lanting will start again.");
                _install(installer);
            }
            catch (Exception ex)
            {
                StartupLog.Write($"Pembaruan gagal: {ex.Message}");
                status.Text = T("Gagal memeriksa pembaruan. Coba lagi nanti.", "Couldn't check for updates. Try again later.");
            }
            finally
            {
                button.IsEnabled = true;
            }
        };

        return Row(T("Periksa pembaruan", "Check for updates"), status, button);
    }

    private static Border ChatIcon(Color brand) => IconBox(MessageView.ChatGlyph, Colors.White, brand);

    /// <summary>Pilihan bahasa. Tombol mulai ulang hanya tampil bila pilihannya berbeda dari bahasa yang sedang dipakai.</summary>
    private SettingsRow Language(LantingSettings settings)
    {
        var restart = new Button();
        restart.Click += (_, _) =>
        {
            restart.IsEnabled = false;
            _restart();
        };

        // Teks tombol memakai bahasa yang baru dipilih, karena itu bahasa yang dimengerti pengguna.
        void ShowRestart(AppLanguage language)
        {
            restart.Content = language == AppLanguage.English ? "Restart now" : "Mulai ulang";
            restart.Visibility = language == Lang.Current ? Visibility.Collapsed : Visibility.Visible;
        }

        ShowRestart(settings.Language);

        var box = new ComboBox { MinWidth = 150, ItemsSource = LanguageNames, SelectedIndex = (int)settings.Language };
        box.SelectionChanged += (_, _) =>
        {
            if (box.SelectedIndex >= 0)
            {
                var language = (AppLanguage)box.SelectedIndex;
                _store.Update(s => s with { Language = language });
                ShowRestart(language);
            }
        };

        // "Language" ikut ditulis di versi Indonesia supaya bisa ditemukan oleh yang tidak mengerti bahasa Indonesia.
        var title = T("Bahasa tampilan (Language)", "Display language");
        AutomationProperties.SetName(box, title);
        var controls = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        controls.Children.Add(restart);
        controls.Children.Add(box);
        return Row(title, T("Berlaku setelah Lanting dimulai ulang.", "Takes effect after Lanting restarts."), controls);
    }

    /// <summary>
    /// Kota untuk cuaca dan jadwal sholat: ketik nama kota lalu pilih dari daftar, atau kembali ke otomatis.
    /// Pencarian menunggu sebentar setelah berhenti mengetik supaya tidak mengirim permintaan tiap huruf.
    /// </summary>
    private SettingsRow City(LantingSettings settings)
    {
        var description = Text(string.Empty, 12, Subtext);
        void ShowChoice(GeoLocation? city) => description.Text = city is null
            ? T("Otomatis dari alamat internet", "Automatic, based on your internet address")
                + (_location.Current is { } auto ? $" ({T("sekarang", "currently")}: {auto.Place})." : ".")
            : $"{T("Dipilih", "Selected")}: {city.Place}.";
        ShowChoice(settings.City);

        var results = new List<GeoLocation>();
        var box = new AutoSuggestBox { PlaceholderText = T("Cari kota...", "Search for a city..."), Width = 200, QueryIcon = new SymbolIcon(Symbol.Find) };
        AutomationProperties.SetName(box, T("Cari kota", "Search for a city"));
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
                sender.ItemsSource = found.Count > 0 ? found.Select(c => c.Place).ToList() : [T("Kota tidak ditemukan", "City not found")];
            }
            catch (OperationCanceledException)
            {
            }
            catch (Exception ex)
            {
                StartupLog.Write($"Cari kota gagal: {ex.Message}");
                sender.ItemsSource = new[] { T("Gagal mencari (cek internet)", "Search failed (check your internet)") };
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

        var automatic = new Button { Content = T("Otomatis", "Automatic") };
        automatic.Click += (_, _) =>
        {
            _store.Update(s => s with { City = null });
            ShowChoice(null);
        };

        var controls = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        controls.Children.Add(box);
        controls.Children.Add(automatic);
        return Row(T("Kota", "City"), description, controls);
    }
}
