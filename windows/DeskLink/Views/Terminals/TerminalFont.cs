using System.Numerics;
using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.Brushes;
using Microsoft.Graphics.Canvas.Text;
using Windows.UI.Text;

namespace DeskLink.Views.Terminals;

/// <summary>The terminal's font at one size: a cell in whole pixels, and each character's glyph.</summary>
sealed class TerminalFont
{
    static readonly string Family = CanvasTextFormat.GetSystemFontFamilies() is var all && all.Contains("Cascadia Mono") ? "Cascadia Mono" : "Consolas";

    readonly CanvasFontFace[] faces;
    readonly Dictionary<char, int>[] glyphs = [[], [], [], []];
    readonly CanvasTextFormat[] formats;

    public float Size { get; }
    public float CellWidth { get; }
    public float CellHeight { get; }
    /// <summary>From the top of a cell to the line the letters stand on.</summary>
    public float Baseline { get; }

    public TerminalFont(float size, float scale)
    {
        Size = size;
        var set = CanvasFontSet.GetSystemFontSet();
        CanvasFontFace Face(bool bold, bool italic) => set.GetMatchingFonts(Family, bold ? new FontWeight(700) : new FontWeight(400), FontStretch.Normal, italic ? FontStyle.Italic : FontStyle.Normal).Fonts[0];
        faces = [Face(false, false), Face(true, false), Face(false, true), Face(true, true)];
        // For what the font does not have: Windows finds one that does.
        formats = [.. Enumerable.Range(0, 4).Select(at => new CanvasTextFormat
        {
            FontFamily = Family, FontSize = size, FontWeight = new((ushort)((at & 1) != 0 ? 700 : 400)), FontStyle = (at & 2) != 0 ? FontStyle.Italic : FontStyle.Normal,
            WordWrapping = CanvasWordWrapping.NoWrap, HorizontalAlignment = CanvasHorizontalAlignment.Center, VerticalAlignment = CanvasVerticalAlignment.Center, Options = CanvasDrawTextOptions.EnableColorFont,
        })];
        using var ten = new CanvasTextLayout(CanvasDevice.GetSharedDevice(), "MMMMMMMMMM", formats[0], 0, 0);
        float Whole(double length) => (float)Math.Max(1, Math.Round(length * scale)) / scale;
        CellWidth = Whole(ten.LayoutBoundsIncludingTrailingWhitespace.Width / 10);
        var (up, down) = (faces[0].Ascent * size, faces[0].Descent * size);
        CellHeight = Whole((up + down) * 1.05);
        Baseline = Whole(up + (CellHeight - up - down) / 2);
    }

    static int Look(bool bold, bool italic) => (bold ? 1 : 0) + (italic ? 2 : 0);

    /// <summary>Draws one character a cell from <paramref name="x"/> on; false when the font lacks one of them.</summary>
    public bool Draw(CanvasDrawingSession to, string text, float x, float y, bool bold, bool italic, CanvasSolidColorBrush brush)
    {
        var (face, known) = (faces[Look(bold, italic)], glyphs[Look(bold, italic)]);
        var run = new CanvasGlyph[text.Length];
        for (var at = 0; at < text.Length; at++)
        {
            if (!known.TryGetValue(text[at], out var glyph))
            {
                glyph = char.IsSurrogate(text[at]) ? 0 : face.GetGlyphIndices([text[at]])[0];
                known[text[at]] = glyph;
            }
            if (glyph == 0) return false;
            run[at] = new() { Index = glyph, Advance = CellWidth };
        }
        to.DrawGlyphRun(new Vector2(x, y + Baseline), face, Size, run, false, 0, brush);
        return true;
    }

    /// <summary>Draws <paramref name="text"/> as one shape in the middle of its cells.</summary>
    public void DrawShape(CanvasDrawingSession to, string text, float x, float y, float width, bool bold, bool italic, CanvasSolidColorBrush brush) =>
        to.DrawText(text, new Windows.Foundation.Rect(x, y, width, CellHeight), brush, formats[Look(bold, italic)]);
}
