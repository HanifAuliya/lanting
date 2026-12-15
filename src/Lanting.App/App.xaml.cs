using System.Diagnostics;
using Lanting.App.Battery;
using Lanting.App.Face;
using Lanting.App.Messages;
using Lanting.App.Media;
using Lanting.App.Shell;
using Lanting.App.Views;
using Lanting.App.Views.Dashboard;
using Lanting.Core.Battery;
using Lanting.Core.Face;
using Lanting.Core.Island;
using Lanting.Core.Localization;
using Lanting.Core.Location;
using Lanting.Core.Lyrics;
using Lanting.Core.Media;
using Lanting.Core.Messages;
using Lanting.Core.Modules;
using Lanting.Core.Prayer;
using Lanting.Core.Settings;
using Lanting.Core.Update;
using Lanting.Core.Weather;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI.Xaml;
using WinRT.Interop;

namespace Lanting.App;

public partial class App : Application
{
    private Mutex? _singleInstance;
    private ServiceProvider? _services;
    private ForegroundWatcher? _foreground;
    private SettingsWindow? _settingsWindow;
    private bool _shuttingDown;
    // Menghentikan pengecekan pembaruan berkala saat Lanting keluar.
    private readonly CancellationTokenSource _updateLoop = new();

    public App()
    {
        StartupLog.Write($"Lanting mulai (versi {typeof(App).Assembly.GetName().Version}, {Environment.OSVersion})");

        UnhandledException += (_, e) => StartupLog.Fatal("UI", e.Exception);
        AppDomain.CurrentDomain.UnhandledException += (_, e) => StartupLog.Fatal("AppDomain", e.ExceptionObject as Exception);
        TaskScheduler.UnobservedTaskException += (_, e) => StartupLog.Write($"Task error: {e.Exception}");

        InitializeComponent();
    }

    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        try
        {
            // Bahasa harus dipilih sebelum ada teks yang tampil, termasuk pesan "sudah berjalan" di bawah.
            var settings = new SettingsStore(Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Lanting", "settings.json"));
            Lang.Current = settings.Current.Language;

            // Cukup satu island: kalau Lanting sudah jalan, beri tahu lalu keluar.
            _singleInstance = new Mutex(initiallyOwned: true, @"Local\Lanting.SingleInstance", out var isFirst);
            if (!isFirst)
            {
                StartupLog.Write("Instance lain sudah berjalan, keluar.");
                StartupLog.ShowMessage(T(
                    "Lanting sudah berjalan.\n\nKlik ikon Lanting di system tray, atau klik kanan pil di tengah atas layar, untuk pengaturan atau keluar.",
                    "Lanting is already running.\n\nClick the Lanting icon in the system tray, or right-click the pill at the top center of the screen, to open settings or exit."));
                Exit();
                return;
            }

            if (XamlDiagnostics.IsEnabled)
            {
                XamlDiagnostics.Run();
            }

            _services = ConfigureServices(settings);

            var window = _services.GetRequiredService<IslandWindow>();
            window.ExitRequested += async (_, _) => await ShutdownAsync();
            window.SettingsRequested += (_, _) => OpenSettings();
            window.Activate();
            window.EnsureTopmost();
            StartupLog.Write("Window aktif.");

            var tray = _services.GetRequiredService<TrayMenu>();
            tray.ExitRequested += async (_, _) => await ShutdownAsync();
            tray.SettingsRequested += (_, _) => OpenSettings();

            _services.GetRequiredService<FaceSignals>().Start();

            _foreground = new ForegroundWatcher(window, WindowNative.GetWindowHandle(window));
            _services.GetRequiredService<SettingsApplier>().Attach(_foreground);

            _services.GetRequiredService<MediaModule>().LyricsFailed += (_, e) => StartupLog.Write($"Lirik gagal dicari: {e.Message}");

            var modules = _services.GetRequiredService<ModuleHost>();
            modules.ModuleFaulted += (_, e) => StartupLog.Write($"Modul '{e.ModuleId}' error: {e.Exception}");
            await modules.StartAsync(CancellationToken.None);
            StartupLog.Write($"{modules.Started.Count} modul berjalan.");

            _ = RunUpdateLoopAsync(_updateLoop.Token);

            // Smoke test CI: buka Pengaturan juga, supaya error yang hanya muncul di build Release ikut ketahuan.
            // Smoke test CI: buka dashboard juga (seolah di-hover), supaya error di sana ikut ketahuan dan terlihat di screenshot.
            if (Environment.GetEnvironmentVariable("LANTING_SMOKE_EXPANDED") == "1")
            {
                _services.GetRequiredService<IslandStateMachine>().OnPointerEntered();
                StartupLog.Write("Dashboard dibuka (smoke test).");
            }

            if (Environment.GetEnvironmentVariable("LANTING_SMOKE_SETTINGS") == "1")
            {
                OpenSettings();
                StartupLog.Write("Pengaturan dibuka (smoke test).");
            }

            // Tes: keluar sendiri setelah sebentar, seperti memilih "Keluar dari Lanting", supaya error saat keluar ketahuan.
            if (Environment.GetEnvironmentVariable("LANTING_SMOKE_EXIT") == "1")
            {
                var timer = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread().CreateTimer();
                timer.Interval = TimeSpan.FromSeconds(3);
                timer.IsRepeating = false;
                timer.Tick += async (_, _) => await ShutdownAsync();
                timer.Start();
            }

            // Tes: tampilkan pesan WhatsApp contoh.
            if (Environment.GetEnvironmentVariable("LANTING_SMOKE_MESSAGE") == "1")
            {
                _services.GetRequiredService<IIslandHost>().Show(new IslandContent(
                    MessageModule.ModuleId, "smoke", IslandPriority.Alert,
                    new MessageNotice(ChatApp.WhatsApp, "Budi", "Nanti jadi ke kampus jam berapa?", "https://web.whatsapp.com"), TimeSpan.FromSeconds(8)));
                StartupLog.Write("Pesan contoh ditampilkan (smoke test).");
            }

            // Tes: tampilkan notifikasi waktu sholat tanpa menunggu waktunya.
            if (Environment.GetEnvironmentVariable("LANTING_SMOKE_PRAYER") == "1"
                && _services.GetRequiredService<PrayerModule>().Today() is { } today)
            {
                _services.GetRequiredService<IIslandHost>().Show(new IslandContent(
                    PrayerModule.ModuleId, "time", IslandPriority.Alert, new PrayerNotice(today.Next, today.Location.Place), TimeSpan.FromSeconds(8)));
                StartupLog.Write("Notifikasi sholat ditampilkan (smoke test).");
            }
        }
        catch (Exception ex)
        {
            StartupLog.Fatal("OnLaunched", ex);
            Exit();
        }
    }

    private static ServiceProvider ConfigureServices(SettingsStore settings)
    {
        var services = new ServiceCollection();

        // Core
        services.AddSingleton(TimeProvider.System);
        services.AddSingleton(new IslandOptions());
        services.AddSingleton(settings);
        services.AddSingleton<IslandController>();
        services.AddSingleton<IIslandHost>(sp => sp.GetRequiredService<IslandController>());
        services.AddSingleton<IslandStateMachine>();
        services.AddSingleton<ModuleHost>();

        // Warna island (tema Windows + pengaturan latar), dipakai semua view.
        services.AddSingleton<IslandTheme>();

        // Modul fitur: modul di Core + tampilannya (IIslandView) di App.
        services.AddSingleton<SmtcMediaSource>();
        services.AddSingleton<IMediaSource>(sp => sp.GetRequiredService<SmtcMediaSource>());
        services.AddSingleton<IMediaControls>(sp => sp.GetRequiredService<SmtcMediaSource>());
        services.AddSingleton<ILyricsProvider>(_ => new FallbackLyricsProvider(
            new LrcLibClient(new HttpClient
            {
                BaseAddress = new Uri("https://lrclib.net/"),
                Timeout = TimeSpan.FromSeconds(10),
                DefaultRequestHeaders =
                {
                    // LRCLIB meminta aplikasi memperkenalkan diri lewat User-Agent.
                    { "User-Agent", $"Lanting/{typeof(App).Assembly.GetName().Version?.ToString(3)} (https://github.com/HanifAuliya/lanting)" },
                },
            }),
            new NetEaseClient(new HttpClient
            {
                BaseAddress = new Uri("https://music.163.com/"),
                Timeout = TimeSpan.FromSeconds(10),
                DefaultRequestHeaders =
                {
                    {"Referer", "https://music.163.com/"},
                },
            })));
        services.AddSingleton<MediaModule>();
        // Tes wajah (LANTING_SMOKE_FACE): lagu yang sedang diputar tidak ditampilkan supaya wajah terlihat.
        if (Environment.GetEnvironmentVariable("LANTING_SMOKE_FACE") is null)
        {
            services.AddSingleton<IIslandModule>(sp => sp.GetRequiredService<MediaModule>());
        }
        services.AddSingleton<MediaView>();
        services.AddSingleton<IIslandView>(sp => sp.GetRequiredService<MediaView>());

        services.AddSingleton(new BatteryOptions());
        services.AddSingleton<IBatterySource, PnpBatterySource>();
        services.AddSingleton<BatteryModule>();
        services.AddSingleton<IIslandModule>(sp => sp.GetRequiredService<BatteryModule>());
        services.AddSingleton<IIslandView, BatteryView>();
        services.AddSingleton<InputDeviceWatcher>();
        services.AddSingleton<LaptopBattery>();

        // Lokasi (kota pilihan atau dari alamat internet), dipakai cuaca dan jadwal sholat.
        services.AddSingleton(new HttpClient
        {
            Timeout = TimeSpan.FromSeconds(10),
            DefaultRequestHeaders = { { "User-Agent", $"Lanting/{typeof(App).Assembly.GetName().Version?.ToString(3)} (https://github.com/HanifAuliya/lanting)" } },
        });
        services.AddSingleton(sp => new LocationService(
            sp.GetRequiredService<HttpClient>(), sp.GetRequiredService<TimeProvider>(), sp.GetRequiredService<SettingsStore>()));

        // Pembaruan dari GitHub Releases. GitHub menolak permintaan tanpa User-Agent.
        services.AddSingleton(_ => new UpdateChecker(new HttpClient
        {
            BaseAddress = new Uri("https://api.github.com/"),
            Timeout = TimeSpan.FromSeconds(15),
            DefaultRequestHeaders =
            {
                { "User-Agent", $"Lanting/{typeof(App).Assembly.GetName().Version?.ToString(3)} (https://github.com/HanifAuliya/lanting)" },
                { "Accept", "application/vnd.github+json" },
            },
        }));
        services.AddSingleton<AppUpdater>();

        services.AddSingleton<IToastSource, ToastSource>();
        services.AddSingleton<MessageModule>();
        services.AddSingleton<IIslandModule>(sp => sp.GetRequiredService<MessageModule>());
        services.AddSingleton<IIslandView, MessageView>();

        services.AddSingleton<PrayerModule>();
        services.AddSingleton<IIslandModule>(sp => sp.GetRequiredService<PrayerModule>());
        services.AddSingleton<IIslandView, PrayerView>();

        // Dashboard (isi island saat dibuka).
        services.AddSingleton<WeatherService>();
        services.AddSingleton<ClockTicker>();
        services.AddSingleton<FaceController>();
        services.AddSingleton<FaceSignals>();
        services.AddSingleton<FaceView>();
        services.AddSingleton<IdleView>();
        services.AddSingleton<DashboardView>();

        // UI
        services.AddSingleton<IslandWindow>();
        services.AddSingleton<TrayMenu>();
        services.AddSingleton<SettingsApplier>();

        return services.BuildServiceProvider();
    }

    private void OpenSettings()
    {
        if (_services is null)
        {
            return;
        }

        if (_settingsWindow is null)
        {
            _settingsWindow = ActivatorUtilities.CreateInstance<SettingsWindow>(_services);
            _settingsWindow.RestartRequested += async (_, _) => await ShutdownAsync(restart: true);
            _settingsWindow.InstallRequested += async (_, path) => await ShutdownAsync(installerPath: path);
            _settingsWindow.Closed += (_, _) => _settingsWindow = null;
        }

        _settingsWindow.Activate();
    }

    private static void StartAgain()
    {
        try
        {
            Process.Start(new ProcessStartInfo(Environment.ProcessPath!))?.Dispose();
        }
        catch (Exception ex)
        {
            StartupLog.Write($"Gagal mulai ulang: {ex.Message}");
        }
    }

    /// <summary>Cek pembaruan 1 menit setelah mulai, lalu setiap 12 jam.</summary>
    private async Task RunUpdateLoopAsync(CancellationToken cancellationToken)
    {
        try
        {
            // Tunggu sebentar supaya cek pembaruan tidak memperlambat saat Windows baru menyala.
            await Task.Delay(TimeSpan.FromMinutes(1), cancellationToken);
            using var timer = new PeriodicTimer(TimeSpan.FromHours(12));
            do
            {
                await TryAutoUpdateAsync(cancellationToken);
            }
            while (await timer.WaitForNextTickAsync(cancellationToken));
        }
        catch (OperationCanceledException)
        {
            // Lanting keluar; berhenti dengan tenang.
        }
    }

    /// <summary>Bila "Perbarui otomatis" menyala dan ada versi baru: unduh, periksa, lalu pasang.</summary>
    private async Task TryAutoUpdateAsync(CancellationToken cancellationToken)
    {
        // Dibaca setiap kali, supaya mematikan "Perbarui otomatis" langsung berlaku tanpa mulai ulang.
        if (_services is null || !AppUpdater.IsInstalled || !_services.GetRequiredService<SettingsStore>().Current.AutoUpdate)
        {
            return;
        }

        try
        {
            var updater = _services.GetRequiredService<AppUpdater>();
            var release = await updater.CheckAsync(cancellationToken);
            if (release is null)
            {
                return;
            }

            StartupLog.Write($"Versi baru {release.Version} tersedia, mengunduh.");
            var installer = await updater.DownloadAsync(release, cancellationToken);
            await ShutdownAsync(installerPath: installer);
        }
        catch (Exception ex) when (ex is not OperationCanceledException || !cancellationToken.IsCancellationRequested)
        {
            // Offline, GitHub sibuk, sidik jari tidak cocok, dan sebagainya: coba lagi 12 jam kemudian.
            StartupLog.Write($"Pembaruan gagal: {ex.Message}");
        }
    }

    private async Task ShutdownAsync(bool restart = false, string? installerPath = null)
    {
        if (_shuttingDown)
        {
            return;
        }

        _shuttingDown = true;

        StartupLog.Write(installerPath is not null ? "Keluar untuk memasang pembaruan." : restart ? "Mulai ulang." : "Keluar.");
        _updateLoop.Cancel();
        _settingsWindow?.Close();
        _foreground?.Dispose();
        _foreground = null;
        if (_services is not null)
        {
            // Jendela island ditutup dulu dengan rapi. Tanpa ini, Exit() membongkar jendela yang timer dan ikon tray-nya
            // sudah dilepas, lalu crash di CoreMessagingXP (0xC000027B, "invalid window handle").
            _services.GetRequiredService<IslandWindow>().Close();
            await _services.GetRequiredService<ModuleHost>().DisposeAsync();
            await _services.DisposeAsync();
            _services = null;
        }

        _singleInstance?.ReleaseMutex();
        _singleInstance?.Dispose();
        _singleInstance = null;

        if (installerPath is not null)
        {
            // Setelah mutex dilepas: Inno menunggu sampai Lanting tidak berjalan (AppMutex).
            AppUpdater.LaunchInstaller(installerPath);
        }
        else if (restart)
        {
            // Setelah mutex dilepas, supaya yang baru tidak mengira Lanting masih berjalan.
            StartAgain();
        }

        Exit();
    }
}
