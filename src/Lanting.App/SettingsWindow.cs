using System.Diagnostics;
using Lanting.App.Shell;
using Lanting.App.Views;
using Lanting.App.Views.Settings;
using Lanting.Core.Location;
using Lanting.Core.Settings;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using WinUIEx;
using static Lanting.App.Views.Settings.SettingsStyle;

namespace Lanting.App;

/// <summary>
/// Jendela Pengaturan: title bar, menu samping dengan pencarian, dan halaman yang sedang dibuka.
/// Seperti <see cref="IslandWindow"/>, tampilannya dibangun lewat kode (bukan XAML).
/// Isi halamannya ada di <see cref="SettingsPages"/>.
/// </summary>
internal sealed partial class SettingsWindow : Window
{
    private const double TitleBarHeight = 48;
    private const int MaxResults = 8;

    private readonly SettingsPreviews _previews;
    private readonly SettingsPages _pages;
    private readonly ScrollViewer _pageHost = new();
    private readonly NavigationView _navigation;

    public SettingsWindow(IServiceProvider services, SettingsStore store, LocationService location, IslandTheme theme)
    {
        _previews = ActivatorUtilities.CreateInstance<SettingsPreviews>(services);
        _pages = new SettingsPages(
            store, location, _previews, theme.EyeColorOnDark, () => RestartRequested?.Invoke(this, EventArgs.Empty),
            services.GetRequiredService<AppUpdater>(), path => InstallRequested?.Invoke(this, path));

        Title = T("Pengaturan Lanting", "Lanting Settings");
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "lanting.ico"));
        this.SetWindowSize(1000, 720);
        var manager = WindowManager.Get(this);
        manager.MinWidth = 780;
        manager.MinHeight = 480;
        this.CenterOnScreen();

        var titleBar = BuildTitleBar();
        _navigation = BuildNavigation();
        var root = new Grid { RequestedTheme = ElementTheme.Dark, Background = Brush(Sidebar) };
        Apply(root.Resources);
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(TitleBarHeight) });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        root.Children.Add(titleBar);
        Grid.SetRow(_navigation, 1);
        root.Children.Add(_navigation);
        Content = root;

        // Tanpa ini, WinUI menaruh kursor di kotak pencarian setiap kali jendela dibuka.
        // Pointer (bukan Programmatic) supaya menu tidak diberi kotak fokus putih sebelum keyboard dipakai.
        root.Loaded += (_, _) => (_navigation.SelectedItem as Control)?.Focus(FocusState.Pointer);

        ExtendsContentIntoTitleBar = true;
        SetTitleBar(titleBar);
        AppWindow.TitleBar.PreferredTheme = TitleBarTheme.Dark;
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.TitleBar.ButtonBackgroundColor = Colors.Transparent;
        AppWindow.TitleBar.ButtonInactiveBackgroundColor = Colors.Transparent;

        Closed += OnClosed;
    }

    /// <summary>Tombol "Mulai ulang" diklik, setelah bahasa diganti.</summary>
    public event EventHandler? RestartRequested;

    /// <summary>Installer versi baru sudah diunduh dan diperiksa; isinya path installer.</summary>
    public event EventHandler<string>? InstallRequested;

    private void OnClosed(object sender, WindowEventArgs args)
    {
        _pages.Dispose();
        _previews.Dispose();
    }

    // Ikon dan judul di kiri. Tombol jendela di kanan digambar Windows.
    private Grid BuildTitleBar()
    {
        var name = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = 10,
            Margin = new Thickness(16, 0, 0, 0),
            VerticalAlignment = VerticalAlignment.Center,
        };
        name.Children.Add(new Image
        {
            Width = 20,
            Height = 20,
            Source = new BitmapImage(new Uri(Path.Combine(AppContext.BaseDirectory, "Assets", "lanting.ico"))),
        });
        name.Children.Add(Line(Title, 12));

        return new Grid { Background = Brush(Sidebar), Children = { name } };
    }

    private NavigationView BuildNavigation()
    {
        var navigation = new NavigationView
        {
            PaneDisplayMode = NavigationViewPaneDisplayMode.Left,
            OpenPaneLength = 240,
            IsPaneToggleButtonVisible = false,
            IsBackButtonVisible = NavigationViewBackButtonVisible.Collapsed,
            IsSettingsVisible = false,
            IsTitleBarAutoPaddingEnabled = false,
            AutoSuggestBox = BuildSearch(),
            PaneFooter = BuildFooter(),
            Content = _pageHost,
        };
        foreach (var page in _pages.All)
        {
            navigation.MenuItems.Add(new NavigationViewItem { Content = page.Title, Icon = new FontIcon { Glyph = page.Glyph } });
        }

        navigation.SelectionChanged += (_, args) =>
        {
            var index = navigation.MenuItems.IndexOf(args.SelectedItem);
            if (index >= 0)
            {
                ShowPage(_pages.All[index]);
            }
        };
        navigation.SelectedItem = navigation.MenuItems[0];
        return navigation;
    }

    private void ShowPage(SettingsPage page)
    {
        page.Refresh?.Invoke();
        _pageHost.Content = page.Root;
        _pageHost.ChangeView(null, 0, null, disableAnimation: true);
    }

    private AutoSuggestBox BuildSearch()
    {
        var found = new Dictionary<string, (int Page, SettingsRow Row)>();
        var box = new AutoSuggestBox
        {
            PlaceholderText = T("Cari pengaturan...", "Search settings..."),
            QueryIcon = new SymbolIcon(Symbol.Find),
            UpdateTextOnSelect = false,
        };
        AutomationProperties.SetName(box, T("Cari pengaturan", "Search settings"));

        box.TextChanged += (sender, args) =>
        {
            if (args.Reason != AutoSuggestionBoxTextChangeReason.UserInput)
            {
                return;
            }

            found.Clear();
            var query = sender.Text.Trim();
            if (query.Length == 0)
            {
                sender.ItemsSource = null;
                return;
            }

            foreach (var result in Search(query))
            {
                found[$"{result.Row.Title} ({_pages.All[result.Page].Title})"] = result;
            }

            sender.ItemsSource = found.Count > 0 ? found.Keys.ToList() : [T("Tidak ditemukan", "No results")];
        };

        // Dipicu saat hasil diklik maupun saat Enter ditekan. Enter tanpa memilih membuka hasil pertama.
        box.QuerySubmitted += (sender, args) =>
        {
            var key = args.ChosenSuggestion as string ?? found.Keys.FirstOrDefault();
            if (key is not null && found.TryGetValue(key, out var result))
            {
                found.Clear();
                sender.Text = string.Empty;
                sender.ItemsSource = null;
                Reveal(result.Page, result.Row);
            }
        };
        return box;
    }

    // Judul yang cocok didahulukan, lalu penjelasan dan nama halaman.
    private IEnumerable<(int Page, SettingsRow Row)> Search(string query)
    {
        bool Matches(string text) => text.Contains(query, StringComparison.CurrentCultureIgnoreCase);
        return _pages.All
            .SelectMany((page, index) => page.Rows.Select(row => (Page: index, Row: row)))
            .Where(r => Matches(r.Row.Title) || Matches(r.Row.Description) || Matches(_pages.All[r.Page].Title))
            .OrderByDescending(r => Matches(r.Row.Title))
            .Take(MaxResults);
    }

    /// <summary>Buka halaman, gulir ke pengaturan itu, lalu sorot sebentar supaya mudah ditemukan.</summary>
    private void Reveal(int page, SettingsRow row)
    {
        _navigation.SelectedItem = _navigation.MenuItems[page];
        row.Root.Background = Brush(TealTint);

        // Tunggu halaman baru selesai ditata; sebelum itu posisinya belum diketahui.
        DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, () => row.Root.StartBringIntoView());

        var timer = DispatcherQueue.CreateTimer();
        timer.Interval = TimeSpan.FromSeconds(1.5);
        timer.IsRepeating = false;
        timer.Tick += (_, _) => row.Root.Background = null;
        timer.Start();
    }

    private static StackPanel BuildFooter()
    {
        var version = typeof(App).Assembly.GetName().Version?.ToString(3);
        var footer = new StackPanel { Margin = new Thickness(16, 8, 16, 12) };
        footer.Children.Add(new Border { Height = 1, Background = Brush(Stroke), Margin = new Thickness(0, 0, 0, 12) });
        footer.Children.Add(Text($"Lanting v{version}", 12, Subtext));

        // Margin negatif: tombol link punya jarak bawaan, ini membuatnya sejajar dengan teks versi.
        var links = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(-11, 0, 0, 0) };
        links.Children.Add(new HyperlinkButton { Content = "GitHub", NavigateUri = new Uri("https://github.com/HanifAuliya/lanting") });
        links.Children.Add(Line("•", 12, Subtext));
        var openLog = new HyperlinkButton { Content = T("Buka log", "Open log") };
        openLog.Click += (_, _) => Process.Start(new ProcessStartInfo
        {
            FileName = Path.GetDirectoryName(StartupLog.FilePath)!,
            UseShellExecute = true,
        });
        links.Children.Add(openLog);
        footer.Children.Add(links);
        return footer;
    }
}
