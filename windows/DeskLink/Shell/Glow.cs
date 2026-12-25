using System.Runtime.InteropServices.WindowsRuntime;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.UI;

namespace DeskLink.Shell;

/// <summary>
/// The faint light on a window's pages, as the phone has it (Atmosphere.kt): the accent from the top right, away from
/// the menu, its neighbours on the colour wheel softer at the top left and the bottom, and a little grain, without which a slow
/// ramp shows as bands. It stands still, so it costs nothing once drawn. None with high contrast.
/// </summary>
sealed partial class Glow : Grid
{
    /// <summary>The eased way out, as on the phone: a straight one ends in a rim.</summary>
    static readonly (double At, double Strength)[] Falls = [(0, 1), (.2, .78), (.4, .46), (.6, .21), (.8, .06), (1, 0)];
    const int Tile = 256;

    readonly Rectangle accent = new(), cool = new(), warm = new();
    readonly Canvas grain = new();
    static WriteableBitmap? noise;

    public Glow()
    {
        IsHitTestVisible = false;
        Children.Add(accent);
        Children.Add(cool);
        Children.Add(warm);
        Children.Add(grain);
        SizeChanged += (_, _) => Draw();
        ActualThemeChanged += (_, _) => Draw();
        Loaded += (_, _) => { Look.Changed += Draw; Draw(); };
        Unloaded += (_, _) => Look.Changed -= Draw;
    }

    void Draw()
    {
        var (w, h) = (ActualWidth, ActualHeight);
        var plain = new Windows.UI.ViewManagement.AccessibilitySettings().HighContrast;
        Opacity = plain ? 0 : 1;
        if (plain || w == 0 || h == 0) return;
        var dark = ActualTheme == ElementTheme.Dark;
        var colour = Look.Accent(dark);
        var reach = Math.Max(w * .62, h);
        Paint(accent, colour, dark ? .13 : .11, new(w * .96, 0), reach);
        Paint(cool, Turned(colour, -35), dark ? .05 : .045, new(0, h * .1), reach * .8);
        Paint(warm, Turned(colour, 35), dark ? .04 : .035, new(w * .7, h * 1.1), reach * .8);
        Sprinkle(w, h);
    }

    static void Paint(Rectangle on, Color colour, double strength, Point centre, double reach)
    {
        var light = new RadialGradientBrush { MappingMode = BrushMappingMode.Absolute, Center = centre, GradientOrigin = centre, RadiusX = reach, RadiusY = reach };
        foreach (var (at, part) in Falls)
            light.GradientStops.Add(new() { Offset = at, Color = Color.FromArgb((byte)Math.Round(255 * strength * part), colour.R, colour.G, colour.B) });
        on.Fill = light;
    }

    /// <summary>One small picture of noise, side by side: half its points a touch lighter, half darker.</summary>
    void Sprinkle(double w, double h)
    {
        if (noise is null)
        {
            var random = new Random(7);
            var points = new byte[Tile * Tile * 4];
            // Lighter shows on a dark page and darker on a light one. (Premultiplied: 5, 5, 5, 5 is white.)
            for (var at = 0; at < points.Length; at += 4)
                if (random.Next(2) == 0) points.AsSpan(at, 4).Fill(5);
                else points[at + 3] = 4;
            noise = new(Tile, Tile);
            points.CopyTo(noise.PixelBuffer);
            noise.Invalidate();
        }
        // In the screen's own points: scaled, the grain would blur away.
        var side = Tile / (XamlRoot?.RasterizationScale ?? 1);
        var (across, down) = ((int)Math.Ceiling(w / side), (int)Math.Ceiling(h / side));
        while (grain.Children.Count > across * down) grain.Children.RemoveAt(grain.Children.Count - 1);
        while (grain.Children.Count < across * down) grain.Children.Add(new Image { Source = noise, Stretch = Stretch.Fill });
        for (var at = 0; at < grain.Children.Count; at++)
        {
            var one = (Image)grain.Children[at];
            one.Width = one.Height = side;
            Canvas.SetLeft(one, at % across * side);
            Canvas.SetTop(one, at / across * side);
        }
        grain.Clip = new() { Rect = new(0, 0, w, h) };
    }

    /// <summary><paramref name="from"/> with its hue turned: neighbours of the accent, so the lights are one family.</summary>
    static Color Turned(Color from, double degrees)
    {
        var (r, g, b) = (from.R / 255.0, from.G / 255.0, from.B / 255.0);
        var (top, low) = (Math.Max(r, Math.Max(g, b)), Math.Min(r, Math.Min(g, b)));
        var span = top - low;
        if (span == 0) return from;
        var hue = (top == r ? (g - b) / span : top == g ? 2 + (b - r) / span : 4 + (r - g) / span) * 60 + degrees;
        byte Part(int n)
        {
            var k = ((n + hue / 60) % 6 + 6) % 6;
            return (byte)Math.Round(255 * (top - span * Math.Clamp(Math.Min(k, 4 - k), 0, 1)));
        }
        return Color.FromArgb(from.A, Part(5), Part(3), Part(1));
    }
}
