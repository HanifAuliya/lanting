using Lanting.App.Battery;
using Lanting.App.Views.Dashboard;
using Lanting.Core.Settings;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.UI;
using static Lanting.App.Views.Dashboard.DashboardStyle;

namespace Lanting.App.Views;

/// <summary>
/// Ikon baterai laptop (baterai atau cincin) dan angka persennya. Dipakai di dashboard dan sebagai pratinjau di
/// Pengaturan, jadi keduanya selalu sama.
/// </summary>
internal sealed class LaptopBatteryIndicator
{
    private static readonly (Color Dark, Color Light) Green = (Color.FromArgb(255, 0x34, 0xD3, 0x99), Color.FromArgb(255, 0x04, 0x78, 0x57));

    private readonly SolidColorBrush _primary;
    private readonly SolidColorBrush _brush = new();
    private readonly StackPanel _panel;
    private readonly Polygon _bolt;
    private readonly FontIcon _icon;
    private readonly BatteryRing _ring;
    private readonly TextBlock _percent;

    /// <param name="primary">Warna angka persen, dan warna ikon saat baterai tidak lemah dan tidak dicas.</param>
    public LaptopBatteryIndicator(SolidColorBrush primary)
    {
        _primary = primary;
        _bolt = Bolt(_brush);
        _bolt.VerticalAlignment = VerticalAlignment.Center;
        _bolt.Margin = new Thickness(0, 0, -2, 0);
        _icon = Icon(string.Empty, 20);
        _icon.Foreground = _brush;
        _icon.VerticalAlignment = VerticalAlignment.Center;
        _ring = new BatteryRing(_brush);
        _percent = Text(primary, 12);
        _percent.VerticalAlignment = VerticalAlignment.Center;
        _panel = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, VerticalAlignment = VerticalAlignment.Center };
        _panel.Children.Add(_bolt);
        _panel.Children.Add(_icon);
        _panel.Children.Add(_ring.Root);
        _panel.Children.Add(_percent);
    }

    public FrameworkElement Root => _panel;

    /// <param name="battery"><c>null</c> bila tidak ada baterai (PC); ikonnya disembunyikan.</param>
    /// <param name="isDark">Latar di belakang ikon gelap.</param>
    public void Show(LaptopBatteryState? battery, BatteryIconStyle style, bool showPercent, bool isDark)
    {
        if (battery is null)
        {
            _panel.Visibility = Visibility.Collapsed;
            return;
        }

        _brush.Color = BatteryColor(battery, isDark);
        var useRing = style == BatteryIconStyle.Ring;
        _ring.Root.Visibility = useRing ? Visibility.Visible : Visibility.Collapsed;
        _icon.Visibility = useRing ? Visibility.Collapsed : Visibility.Visible;

        // Cincin punya petir sendiri di tengahnya.
        _bolt.Visibility = battery.PluggedIn && !useRing ? Visibility.Visible : Visibility.Collapsed;
        _ring.SetPluggedIn(battery.PluggedIn);

        _ring.SetPercentage(battery.Percentage);
        _icon.Glyph = BatteryGlyph(battery);
        _percent.Text = $"{battery.Percentage}%";
        _percent.Visibility = showPercent ? Visibility.Visible : Visibility.Collapsed;
        _panel.Visibility = Visibility.Visible;
    }

    private Color BatteryColor(LaptopBatteryState battery, bool isDark)
    {
        if (battery.PluggedIn)
        {
            return isDark ? Green.Dark : Green.Light;
        }

        return battery.Percentage switch
        {
            <= 10 => isDark ? BatteryView.Red.Dark : BatteryView.Red.Light,
            <= 20 => isDark ? BatteryView.Amber.Dark : BatteryView.Amber.Light,
            _ => _primary.Color,
        };
    }

    private static string BatteryGlyph(LaptopBatteryState battery)
    {
        var level = (int)Math.Round(battery.Percentage / 10.0);
        return char.ConvertFromUtf32(level == 10 ? 0xE83F : 0xE850 + level);
    }
}
