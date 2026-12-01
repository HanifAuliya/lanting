using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Path = Microsoft.UI.Xaml.Shapes.Path;
using static Lanting.App.Views.Dashboard.DashboardStyle;

namespace Lanting.App.Views.Dashboard;

internal sealed class BatteryRing
{
    private const double Diameter = 18;
    private const double StrokeWidth = 2.5;
    private const double Center = Diameter / 2;
    private const double Radius = (Diameter - StrokeWidth) / 2;

    private readonly ArcSegment _arc = new()
    {
        Size = new Size(Radius, Radius),
        SweepDirection = SweepDirection.Clockwise,
    };

    private readonly Polygon _bolt;

    public BatteryRing(Brush brush)
    {
        var track = new Ellipse
        {
            Width = Diameter,
            Height = Diameter,
            Stroke = brush,
            StrokeThickness = StrokeWidth,
            Opacity = 0.3,
        };

        var figure = new PathFigure
        {
            StartPoint = new Point(Center, StrokeWidth / 2),
            Segments = new PathSegmentCollection { _arc },
        };
        var progress = new Path
        {
            Width = Diameter,
            Height = Diameter,
            Data = new PathGeometry { Figures = new PathFigureCollection { figure } },
            Stroke = brush,
            StrokeThickness = StrokeWidth,
            StrokeStartLineCap = PenLineCap.Round,
            StrokeEndLineCap = PenLineCap.Round,
        };

        _bolt = Bolt(brush);
        _bolt.Width = 6;
        _bolt.Height = 9;
        _bolt.Stretch = Stretch.Uniform;
        _bolt.HorizontalAlignment = HorizontalAlignment.Center;
        _bolt.VerticalAlignment = VerticalAlignment.Center;
        _bolt.Visibility = Visibility.Collapsed;

        Root = new Grid
        {
            Width = Diameter,
            Height = Diameter,
            VerticalAlignment = VerticalAlignment.Center,
            Children =
            {
                track,
                progress,
                _bolt,
            },
        };
        SetPercentage(0);
    }

    public FrameworkElement Root { get; }

    public void SetPercentage(int percentage)
    {
        var fraction = Math.Clamp(percentage / 100.0, 0, 0.999);
        var angle = fraction * 2 * Math.PI;
        _arc.IsLargeArc = fraction > 0.5;
        _arc.Point = new Point(
            Center + (Radius * Math.Sin(angle)),
            Center - (Radius * Math.Cos(angle))
        );
    }

    public void SetPluggedIn(bool pluggedIn) =>
    _bolt.Visibility = pluggedIn ? Visibility.Visible : Visibility.Collapsed;
}
