using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using Windows.UI;

namespace DeskLink.Views.Terminals;

/// <summary>Cells side by side that look the same. <c>Even</c>: a character a cell; else the text is one shape.</summary>
readonly record struct Run(int At, int Cells, string Text, bool Even, Color? Ink, Color? Ground, bool Bold, bool Italic, bool Underline);

/// <summary>A terminal's screen as the engine last told it (engine/src/terminals/frame.rs).</summary>
sealed class Screen
{
    public Run[][] Rows { get; private set; } = [];
    public int Columns { get; private set; } = 80;
    /// <summary>Row, column and shape ("block", "under", "bar"); none while it is hidden or the view is further up.</summary>
    public (int Row, int Column, string Shape)? Cursor { get; private set; }
    /// <summary>How many lines above its end the view is, and how many there are.</summary>
    public int Back { get; private set; }
    public int Above { get; private set; }
    /// <summary>Why it is over, once it is.</summary>
    public (string Title, string Words)? Ended { get; private set; }

    /// <summary>Asks for what is new; which rows it was.</summary>
    public List<int> Follow(string id, bool all) => Desk.Read("terminal_frame", new JsonArray(id, all), Take);

    List<int> Take(JsonElement frame)
    {
        var rows = frame.GetProperty("rows").GetInt32();
        if (rows != Rows.Length) Rows = [.. Enumerable.Range(0, rows).Select(row => row < Rows.Length ? Rows[row] : [])];
        Columns = frame.GetProperty("cols").GetInt32();
        var changed = new List<int>();
        foreach (var row in frame.GetProperty("changed").EnumerateArray())
        {
            changed.Add(row[0].GetInt32());
            Rows[row[0].GetInt32()] = [.. row[1].EnumerateArray().Select(run => new Run(
                run[0].GetInt32(), run[1].GetInt32(), run[2].GetString()!, run[3].GetBoolean(), Colour(run[4]), Colour(run[5]), run[6].GetBoolean(), run[7].GetBoolean(), run[8].GetBoolean()))];
        }
        Cursor = frame.GetProperty("cursor") is { ValueKind: JsonValueKind.Array } at ? (at[0].GetInt32(), at[1].GetInt32(), at[2].GetString()!) : null;
        Back = frame.GetProperty("back").GetInt32();
        Above = frame.GetProperty("above").GetInt32();
        Ended = frame.GetProperty("ended") is { ValueKind: JsonValueKind.Object } over ? (over.GetProperty("title").GetString()!, over.GetProperty("words").GetString()!) : null;
        return changed;
    }

    static Color? Colour(JsonElement hex) => hex.GetString() is { } text ? Ink.Of(text) : null;

    /// <summary>The words of a row, a cell a character.</summary>
    public string Words(int row)
    {
        var line = new string(' ', Columns).ToCharArray();
        foreach (var run in Rows[row])
            for (var at = 0; at < run.Cells && run.At + at < line.Length; at++)
                line[run.At + at] = run.Even ? run.Text[at] : at == 0 ? run.Text[0] : '\0';
        return new(line);
    }
}

/// <summary>The terminal's own colours; the rest come with the text. They are the same in light and dark.</summary>
static class Ink
{
    public static readonly Color Ground = Of("#0E0F11"), Text = Of("#D9DBE0"), Cursor = Of("#FF7A62"), Chosen = Color.FromArgb(0x80, 0x5B, 0x68, 0xF0);

    public static Color Of(string hex)
    {
        var number = Convert.ToUInt32(hex[1..], 16);
        return Color.FromArgb(255, (byte)(number >> 16), (byte)(number >> 8), (byte)number);
    }
}
