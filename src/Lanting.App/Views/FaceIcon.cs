using System.Numerics;
using Microsoft.UI.Composition;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Hosting;
using Windows.UI;

namespace Lanting.App.Views;

/// <summary>
/// Gambar diam dari mata biasa di <see cref="FaceView"/>, untuk ikon dan pratinjau. Ukuran dan cahayanya diambil
/// dari sana supaya selalu sama dengan wajah aslinya, tetapi tanpa animasi dan timer.
/// </summary>
internal static class FaceIcon
{
    /// <param name="scale">1 berarti sebesar wajah asli di pil.</param>
    public static FrameworkElement Create(Color color, float scale)
    {
        var eye = new Vector2(FaceView.EyeWidth, FaceView.EyeHeight) * scale;
        var gap = FaceView.EyeGap * scale;
        var size = new Vector2(gap + eye.X, eye.Y);
        var host = new Grid
        {
            Width = size.X,
            Height = size.Y,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };

        var compositor = ElementCompositionPreview.GetElementVisual(host).Compositor;
        var brush = compositor.CreateColorBrush(color);
        var eyes = compositor.CreateShapeVisual();
        eyes.Size = size;
        foreach (var x in new[] { 0f, gap })
        {
            var body = compositor.CreateRoundedRectangleGeometry();
            body.Size = eye;
            body.Offset = new Vector2(x, 0);
            body.CornerRadius = new Vector2(FaceView.EyeRadius * scale);
            var shape = compositor.CreateSpriteShape(body);
            shape.FillBrush = brush;
            eyes.Shapes.Add(shape);
        }

        var glow = compositor.CreateDropShadow();
        glow.BlurRadius = FaceView.GlowRadius * scale;
        glow.Offset = Vector3.Zero;
        glow.Opacity = FaceView.GlowOpacity;
        glow.Color = color;
        glow.SourcePolicy = CompositionDropShadowSourcePolicy.InheritFromVisualContent;
        var layer = compositor.CreateLayerVisual();
        layer.Size = size;
        layer.Shadow = glow;
        layer.Children.InsertAtTop(eyes);
        ElementCompositionPreview.SetElementChildVisual(host, layer);
        return host;
    }
}
