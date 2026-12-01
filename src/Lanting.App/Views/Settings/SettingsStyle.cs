using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Lanting.App.Views.Settings;

/// <summary>
/// Warna dan bentuk yang dipakai bersama oleh jendela Pengaturan. Jendela ini selalu gelap, apa pun tema Windows-nya.
/// Warna ditulis sendiri, tidak dicari lewat Application.Current.Resources: di build Release sumber daya itu
/// tidak ketemu dan membuat aplikasi crash saat Pengaturan dibuka.
/// </summary>
internal static class SettingsStyle
{
    public static readonly Color Background = Rgb(0x141417);
    public static readonly Color Sidebar = Rgb(0x191B20);
    public static readonly Color Surface = Rgb(0x202227);
    public static readonly Color Raised = Rgb(0x272930);
    public static readonly Color Hover = Rgb(0x2D3039);
    public static readonly Color Stroke = Rgb(0x333742);
    public static readonly Color Subtext = Rgb(0x9BA3B4);
    public static readonly Color Teal = Rgb(0x2DD4BF);
    public static readonly Color TealHover = Rgb(0x5EEAD4);
    public static readonly Color TealPressed = Rgb(0x14B8A6);
    public static readonly Color TealTint = Color.FromArgb(0x26, 0x2D, 0xD4, 0xBF);
    public static readonly Color Amber = Rgb(0xF5B83D);
    public static readonly Color Red = Rgb(0xF87171);
    public static readonly Color Black = Rgb(0x000000);

    public static SolidColorBrush Brush(Color color) => new(color);

    /// <summary>
    /// Ganti warna bawaan kontrol WinUI (biru aksen Windows) dengan warna Lanting, hanya untuk elemen di bawah
    /// pemilik <paramref name="resources"/>. Harus dipanggil sebelum elemennya tampil.
    /// </summary>
    public static void Apply(ResourceDictionary resources)
    {
        Set(resources, Sidebar, "NavigationViewDefaultPaneBackground", "NavigationViewExpandedPaneBackground");
        Set(resources, Background, "NavigationViewContentBackground");
        Set(resources, Stroke, "NavigationViewContentGridBorderBrush");
        Set(resources, Hover, "NavigationViewItemBackgroundSelected", "NavigationViewItemBackgroundSelectedPointerOver");
        Set(resources, Teal, "NavigationViewSelectionIndicatorForeground");

        Set(resources, Teal, "ToggleSwitchFillOn", "ToggleSwitchStrokeOn");
        Set(resources, TealHover, "ToggleSwitchFillOnPointerOver", "ToggleSwitchStrokeOnPointerOver");
        Set(resources, TealPressed, "ToggleSwitchFillOnPressed", "ToggleSwitchStrokeOnPressed");
        Set(resources, Black, "ToggleSwitchKnobFillOn", "ToggleSwitchKnobFillOnPointerOver", "ToggleSwitchKnobFillOnPressed");

        Set(resources, Teal, "RadioButtonOuterEllipseCheckedFill", "RadioButtonOuterEllipseCheckedStroke");
        Set(resources, TealHover, "RadioButtonOuterEllipseCheckedFillPointerOver", "RadioButtonOuterEllipseCheckedStrokePointerOver");
        Set(resources, TealPressed, "RadioButtonOuterEllipseCheckedFillPressed", "RadioButtonOuterEllipseCheckedStrokePressed");

        Set(resources, Teal, "HyperlinkButtonForeground", "ComboBoxItemPillFillBrush");
        Set(resources, TealHover, "HyperlinkButtonForegroundPointerOver");
        Set(resources, TealPressed, "HyperlinkButtonForegroundPressed");

        // Kotak teks: garis 1px merata. Bawaan WinUI menebalkan garis bawah, yang terlihat janggal bila semua sisinya teal.
        Set(resources, Surface, "TextControlBackground", "TextControlBackgroundFocused");
        Set(resources, Raised, "TextControlBackgroundPointerOver");
        Set(resources, Stroke, "TextControlBorderBrush", "TextControlBorderBrushPointerOver");
        Set(resources, Teal, "TextControlBorderBrushFocused");
        resources["TextControlBorderThemeThicknessFocused"] = new Thickness(1);
    }

    public static TextBlock Text(string text, double size, Color? color = null, bool bold = false)
    {
        var block = new TextBlock
        {
            Text = text,
            FontSize = size,
            FontWeight = bold ? FontWeights.SemiBold : FontWeights.Normal,
            TextWrapping = TextWrapping.Wrap,
        };
        if (color is { } c)
        {
            block.Foreground = Brush(c);
        }

        return block;
    }

    /// <summary>Teks satu baris yang dipotong dengan "..." bila tidak muat, untuk judul lagu dan nama perangkat.</summary>
    public static TextBlock Line(string text, double size, Color? color = null, bool bold = false)
    {
        var block = Text(text, size, color, bold);
        block.TextWrapping = TextWrapping.NoWrap;
        block.TextTrimming = TextTrimming.CharacterEllipsis;
        block.VerticalAlignment = VerticalAlignment.Center;
        return block;
    }

    /// <summary>Judul kelompok berhuruf kapital, misalnya "INTERAKSI DAN PERILAKU".</summary>
    public static TextBlock Caption(string text)
    {
        var caption = Text(text.ToUpperInvariant(), 12, Subtext, bold: true);
        caption.CharacterSpacing = 40;
        caption.Margin = new Thickness(0, 20, 0, 8);
        return caption;
    }

    public static Border Card(UIElement content, double padding = 16) => new()
    {
        Child = content,
        Padding = new Thickness(padding),
        CornerRadius = new CornerRadius(10),
        Background = Brush(Surface),
        BorderBrush = Brush(Stroke),
        BorderThickness = new Thickness(1),
    };

    /// <summary>Label kecil bersudut bulat, misalnya "84%".</summary>
    public static Border Badge(TextBlock text, Color background) => new()
    {
        Child = text,
        Padding = new Thickness(8, 2, 8, 3),
        CornerRadius = new CornerRadius(6),
        Background = Brush(background),
        VerticalAlignment = VerticalAlignment.Center,
    };

    /// <summary>Kotak ikon di kiri baris.</summary>
    public static Border IconBox(string glyph, Color foreground, Color background) => new()
    {
        Width = 36,
        Height = 36,
        CornerRadius = new CornerRadius(8),
        Background = Brush(background),
        VerticalAlignment = VerticalAlignment.Center,
        Child = new FontIcon { Glyph = glyph, FontSize = 16, Foreground = Brush(foreground) },
    };

    /// <summary>Elemen berjajar ke samping. Elemen nomor <paramref name="stretch"/> (mulai dari 0) mengisi sisa lebar.</summary>
    public static Grid Columns(double spacing, int stretch, params FrameworkElement[] items)
    {
        var grid = new Grid { ColumnSpacing = spacing };
        for (var i = 0; i < items.Length; i++)
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = i == stretch ? new GridLength(1, GridUnitType.Star) : GridLength.Auto });
            Grid.SetColumn(items[i], i);
            grid.Children.Add(items[i]);
        }

        return grid;
    }

    /// <summary>Satu pengaturan: judul dan penjelasan di kiri, kontrol di kanan.</summary>
    public static SettingsRow Row(string title, string description, FrameworkElement control, FrameworkElement? icon = null) =>
        Row(title, Text(description, 12, Subtext), control, icon);

    public static SettingsRow Row(string title, TextBlock description, FrameworkElement control, FrameworkElement? icon = null)
    {
        var words = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Spacing = 2 };
        words.Children.Add(Text(title, 14));
        words.Children.Add(description);
        control.VerticalAlignment = VerticalAlignment.Center;
        var content = icon is null ? Columns(16, 0, words, control) : Columns(16, 1, icon, words, control);

        // Dibaca oleh pembaca layar, karena judulnya elemen terpisah dari kontrolnya.
        AutomationProperties.SetName(control, title);
        return new SettingsRow(title, description.Text, content);
    }

    public static SettingsRow Toggle(string title, string description, bool value, Action<bool> changed, FrameworkElement? icon = null)
    {
        // Teks On/Off dikosongkan; judul baris sudah menjelaskan. Margin negatif menghapus sisa jarak teks itu.
        var toggle = new ToggleSwitch
        {
            IsOn = value,
            OnContent = string.Empty,
            OffContent = string.Empty,
            MinWidth = 0,
            Margin = new Thickness(0, 0, -12, 0),
        };
        toggle.Toggled += (_, _) => changed(toggle.IsOn);
        return Row(title, description, toggle, icon);
    }

    public static SettingsRow Choice(string title, string description, IEnumerable<string> names, int selected, Action<int> changed)
    {
        var box = new ComboBox { MinWidth = 150 };
        foreach (var name in names)
        {
            box.Items.Add(name);
        }

        box.SelectedIndex = selected;
        box.SelectionChanged += (_, _) =>
        {
            if (box.SelectedIndex >= 0)
            {
                changed(box.SelectedIndex);
            }
        };
        return Row(title, description, box);
    }

    private static void Set(ResourceDictionary resources, Color color, params string[] keys)
    {
        foreach (var key in keys)
        {
            resources[key] = Brush(color);
        }
    }

    private static Color Rgb(int value) => Color.FromArgb(255, (byte)(value >> 16), (byte)(value >> 8), (byte)value);
}
