using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using static Lanting.App.Views.Settings.SettingsStyle;

namespace Lanting.App.Views.Settings;

/// <summary>Satu pengaturan. Judul dan penjelasannya juga dipakai untuk pencarian.</summary>
internal sealed class SettingsRow(string title, string description, UIElement content)
{
    public string Title { get; } = title;

    public string Description { get; } = description;

    public Border Root { get; } = new() { Child = content, Padding = new Thickness(16, 14, 16, 14) };
}

/// <summary>Satu halaman di jendela Pengaturan: judul, lalu kartu-kartu berisi baris pengaturan.</summary>
internal sealed class SettingsPage
{
    private readonly List<SettingsRow> _rows = [];

    public SettingsPage(string title, string subtitle, string glyph)
    {
        Title = title;
        Glyph = glyph;
        Root = new StackPanel { Margin = new Thickness(28, 20, 28, 28), MaxWidth = 800 };
        Root.Children.Add(Text(title, 26, bold: true));
        Root.Children.Add(Text(subtitle, 13, Subtext));
    }

    public string Title { get; }

    public string Glyph { get; }

    public StackPanel Root { get; }

    /// <summary>Semua pengaturan di halaman ini, untuk pencarian.</summary>
    public IReadOnlyList<SettingsRow> Rows => _rows;

    /// <summary>Dipanggil setiap kali halaman dibuka, untuk memperbarui pratinjau.</summary>
    public Action? Refresh { get; init; }

    /// <summary>Kelompok berisi satu elemen bebas, misalnya pratinjau.</summary>
    public void AddElement(string caption, UIElement content)
    {
        Root.Children.Add(Caption(caption));
        Root.Children.Add(content);
    }

    /// <summary>Satu kartu berisi beberapa pengaturan yang dipisahkan garis.</summary>
    public void AddRows(string caption, params SettingsRow[] rows)
    {
        var stack = new StackPanel();
        foreach (var row in rows)
        {
            if (stack.Children.Count > 0)
            {
                stack.Children.Add(new Border { Height = 1, Background = Brush(Stroke) });
            }

            stack.Children.Add(row.Root);
            _rows.Add(row);
        }

        AddElement(caption, Card(stack, padding: 0));
    }
}
