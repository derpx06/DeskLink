using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.Brushes;
using Windows.Foundation;

namespace DeskLink.Views.Terminals;

/// <summary>Straight box lines and blocks, drawn as shapes: a font's own leave gaps between the cells.</summary>
static class Lines
{
    /// <summary>Which arms a line character has, from its middle: left, up, right, down; 2 is a thick one.</summary>
    static readonly Dictionary<char, (int Left, int Up, int Right, int Down)> Arms = new()
    {
        ['─'] = (1, 0, 1, 0), ['│'] = (0, 1, 0, 1), ['┌'] = (0, 0, 1, 1), ['┐'] = (1, 0, 0, 1), ['└'] = (0, 1, 1, 0), ['┘'] = (1, 1, 0, 0),
        ['├'] = (0, 1, 1, 1), ['┤'] = (1, 1, 0, 1), ['┬'] = (1, 0, 1, 1), ['┴'] = (1, 1, 1, 0), ['┼'] = (1, 1, 1, 1),
        ['━'] = (2, 0, 2, 0), ['┃'] = (0, 2, 0, 2), ['┏'] = (0, 0, 2, 2), ['┓'] = (2, 0, 0, 2), ['┗'] = (0, 2, 2, 0), ['┛'] = (2, 2, 0, 0),
        ['┣'] = (0, 2, 2, 2), ['┫'] = (2, 2, 0, 2), ['┳'] = (2, 0, 2, 2), ['┻'] = (2, 2, 2, 0), ['╋'] = (2, 2, 2, 2),
        ['╴'] = (1, 0, 0, 0), ['╵'] = (0, 1, 0, 0), ['╶'] = (0, 0, 1, 0), ['╷'] = (0, 0, 0, 1),
    };

    /// <summary>The part of its cell a block fills, in eighths: x, y, width, height.</summary>
    static (int X, int Y, int Wide, int High)? Block(char block) => block switch
    {
        '█' => (0, 0, 8, 8),
        '▀' => (0, 0, 8, 4),
        >= '▁' and <= '▇' => (0, 8 - (block - '▀'), 8, block - '▀'),
        >= '▉' and <= '▏' => (0, 0, 8 - (block - '█'), 8),
        '▐' => (4, 0, 4, 8),
        '▔' => (0, 0, 8, 1),
        '▕' => (7, 0, 1, 8),
        '▖' => (0, 4, 4, 4), '▗' => (4, 4, 4, 4), '▘' => (0, 0, 4, 4), '▝' => (4, 0, 4, 4),
        _ => null,
    };

    /// <summary>Draws <paramref name="text"/>, a character a cell; false, and nothing drawn, when some of it is no line or block.</summary>
    public static bool Draw(CanvasDrawingSession to, string text, Rect place, float width, CanvasSolidColorBrush brush)
    {
        foreach (var each in text)
            if (!Arms.ContainsKey(each) && Block(each) is null) return false;
        var pixel = 96 / to.Dpi;
        for (var at = 0; at < text.Length; at++)
        {
            var cell = new Rect(place.X + at * width, place.Y, width, place.Height);
            if (Block(text[at]) is { } block)
            {
                // Whole pixels, so that a bar and the one under it meet.
                double Snap(double length) => Math.Round(length / pixel) * pixel;
                var (left, top) = (Snap(cell.X + cell.Width * block.X / 8), Snap(cell.Y + cell.Height * block.Y / 8));
                to.FillRectangle(new(left, top, Snap(cell.X + cell.Width * (block.X + block.Wide) / 8) - left, Snap(cell.Y + cell.Height * (block.Y + block.High) / 8) - top), brush);
                continue;
            }
            var arms = Arms[text[at]];
            double Thick(int arm) => Math.Max(1, Math.Round(arm * width / 9 / pixel)) * pixel;
            var most = Thick(Math.Max(Math.Max(arms.Left, arms.Right), Math.Max(arms.Up, arms.Down)));
            double Middle(double from, double length, double thick) => Math.Round((from + (length - thick) / 2) / pixel) * pixel;
            var (x, y) = (Middle(cell.X, cell.Width, most), Middle(cell.Y, cell.Height, most));
            if (arms.Left > 0) to.FillRectangle(new(cell.X, Middle(cell.Y, cell.Height, Thick(arms.Left)), x + most - cell.X, Thick(arms.Left)), brush);
            if (arms.Right > 0) to.FillRectangle(new(x, Middle(cell.Y, cell.Height, Thick(arms.Right)), cell.X + cell.Width - x, Thick(arms.Right)), brush);
            if (arms.Up > 0) to.FillRectangle(new(Middle(cell.X, cell.Width, Thick(arms.Up)), cell.Y, Thick(arms.Up), y + most - cell.Y), brush);
            if (arms.Down > 0) to.FillRectangle(new(Middle(cell.X, cell.Width, Thick(arms.Down)), y, Thick(arms.Down), cell.Y + cell.Height - y), brush);
        }
        return true;
    }
}
