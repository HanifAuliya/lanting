using Lanting.Core.Settings;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.UI;
using static Lanting.App.Views.Settings.SettingsStyle;

namespace Lanting.App.Views.Settings;

/// <summary>Pilihan bentuk island dengan gambar kecil. Gambarnya juga bisa diklik.</summary>
internal static class ShapePicker
{
    public static SettingsRow Create(IslandMode current, Color eyeColor, Action<IslandMode> changed)
    {
        var title = T("Bentuk island", "Island shape");
        var description = T(
            "Notch menyatu dengan tepi atas layar. Dynamic melayang sedikit di bawahnya, seperti di iPhone.",
            "Notch blends into the top edge of the screen. Dynamic floats slightly below it, like on iPhone.");

        var options = new Grid { ColumnSpacing = 12, Margin = new Thickness(0, 12, 0, 0) };
        options.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        options.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        options.Children.Add(Option(T("Notch (menempel)", "Notch (attached)"), IslandMode.Notch, current, eyeColor, changed));
        var floating = Option(T("Dynamic (melayang)", "Dynamic (floating)"), IslandMode.Dynamic, current, eyeColor, changed);
        Grid.SetColumn(floating, 1);
        options.Children.Add(floating);

        var content = new StackPanel { Spacing = 2 };
        content.Children.Add(Text(title, 14));
        content.Children.Add(Text(description, 12, Subtext));
        content.Children.Add(options);
        return new SettingsRow(title, description, content);
    }

    private static Border Option(string name, IslandMode mode, IslandMode current, Color eyeColor, Action<IslandMode> changed)
    {
        var radio = new RadioButton { Content = name, GroupName = nameof(IslandMode), IsChecked = mode == current };
        var content = new StackPanel { Spacing = 8 };
        content.Children.Add(radio);
        content.Children.Add(Preview(mode, eyeColor));
        var card = Card(content, padding: 12);

        void Paint()
        {
            var selected = radio.IsChecked == true;
            card.Background = Brush(selected ? Hover : Raised);
            card.BorderBrush = Brush(selected ? Teal : Stroke);
        }

        radio.Checked += (_, _) =>
        {
            Paint();
            changed(mode);
        };
        radio.Unchecked += (_, _) => Paint();
        card.Tapped += (_, _) => radio.IsChecked = true;
        Paint();
        return card;
    }

    // Layar kecil dengan island di tepi atas (notch) atau melayang di bawahnya (dynamic).
    private static Border Preview(IslandMode mode, Color eyeColor)
    {
        var notch = mode == IslandMode.Notch;
        FrameworkElement content = notch ? FaceIcon.Create(eyeColor, 0.7f) : Text("14:45", 10, Subtext);
        content.HorizontalAlignment = HorizontalAlignment.Center;
        content.VerticalAlignment = VerticalAlignment.Center;
        var island = new Border
        {
            Width = 96,
            Height = 20,
            Margin = new Thickness(0, notch ? 0 : 10, 0, 0),
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Top,
            CornerRadius = notch ? new CornerRadius(0, 0, 8, 8) : new CornerRadius(10),
            Background = Brush(Raised),
            BorderBrush = Brush(notch ? TealPressed : Subtext),
            BorderThickness = notch ? new Thickness(1, 0, 1, 1) : new Thickness(1),
            Child = content,
        };
        return new Border
        {
            Height = 60,
            CornerRadius = new CornerRadius(6),
            Background = Brush(Black),
            Child = island,
        };
    }
}
