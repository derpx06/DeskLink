using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Input;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;
using Windows.UI.Core;

namespace DeskLink.Views.Notes;

/// <summary>
/// Markdown edited as it looks: the text stays the plain Markdown that is saved and synced, its marks are hidden, and a
/// task has a real check box. What a line is and what a key does to it is the engine's to say; this draws it.
/// </summary>
public sealed partial class MarkdownBox : UserControl
{
    /// <summary>The room a list line leaves for its box or dot, and a step further in for each level.</summary>
    const float Marker = 28, Step = 24;
    /// <summary>The text box measures in points.</summary>
    const float Point = .75f;

    readonly List<Shot> undo = [], redo = [];
    /// <summary>What lies over the text is moved, never made again: a menu open on it stays open.</summary>
    readonly List<CheckBox> checks = [];
    readonly List<TextBlock> dots = [];
    readonly List<NoteFileCard> cards = [];
    NoteFile[] files = [];
    string text = "";
    string[] rows = [];
    NoteLine[] lines = [];
    /// <summary>How each line was last drawn, to redraw only what changed.</summary>
    string[] drawn = [];
    int caret;
    (string, bool) dressed = ("", false);
    bool ours, composing, placing;
    DateTime typedAt;

    /// <summary>The text and what was selected, to come back to.</summary>
    sealed record Shot(string Text, int From, int To);

    public MarkdownBox()
    {
        InitializeComponent();
        // Every restyling would be a step to undo: the box keeps no history, this does.
        Box.Document.UndoLimit = 0;
        Box.FontSize = 15.5;
        Box.TextCompositionStarted += (_, _) => composing = true;
        Box.TextCompositionEnded += (_, _) => { composing = false; CatchUp(); };
        SizeChanged += (_, e) =>
        {
            // The first time it is laid out, the box gives all of its text its own font and size.
            if (e.PreviousSize.Width == 0) Redraw();
            PlaceSoon();
        };
        ActualThemeChanged += (_, _) => Redraw();
        Over.Tapped += (_, _) => Box.Focus(FocusState.Programmatic);
    }

    /// <summary>The person changed the text.</summary>
    public event Action? Changed;
    /// <summary>The caret or the text moved: what the buttons show may be another thing now.</summary>
    public event Action? Moved;
    /// <summary>A link was followed: its style ("link" or "wiki") and where it leads.</summary>
    public event Action<string, string>? Followed;
    /// <summary>Files or a picture were pasted.</summary>
    internal event Action<DataPackageView>? FilesPasted;

    internal string Text => text;
    internal string Count { get; private set; } = "";
    internal NoteHeading[] Outline { get; private set; } = [];
    /// <summary>The note the text is of, which is not offered as a link to itself.</summary>
    internal string Note { get; set; } = "";
    /// <summary>The files with the note, for the cards on their lines.</summary>
    internal NoteFile[] Files
    {
        set
        {
            if (files.SequenceEqual(value)) return;
            files = value;
            Redraw();
        }
    }

    public bool ReadOnly
    {
        get => Box.IsReadOnly;
        set => Box.IsReadOnly = value;
    }

    internal string Hint { set => Box.PlaceholderText = value; }

    /// <summary>The page's own look: "serif", "mono" or its ordinary font; small text or not.</summary>
    internal void Dress(string font, bool small)
    {
        if (dressed == (font, small)) return;
        dressed = (font, small);
        Box.FontFamily = font switch
        {
            "serif" => new("Georgia"),
            "mono" => new("Consolas"),
            _ => FontFamily.XamlAutoFontFamily,
        };
        Box.FontSize = small ? 13.5 : 15.5;
        Redraw();
    }

    /// <summary>Another text, with nothing to undo.</summary>
    internal void Load(string words)
    {
        undo.Clear();
        redo.Clear();
        Become(new(words.ReplaceLineEndings("\n"), 0, 0));
    }

    /// <summary>The same note as it is now after a change from elsewhere: the caret stays where it was.</summary>
    internal void Refresh(string words) => Become(new(words, Math.Min(Selection.From, words.Length), Math.Min(Selection.To, words.Length)));

    internal (int From, int To) Selection
    {
        get
        {
            var (from, to) = (Box.Document.Selection.StartPosition, Box.Document.Selection.EndPosition);
            return (Math.Min(from, text.Length), Math.Min(to, text.Length));
        }
    }

    /// <summary>The line the caret is on, and whether it stands in a span of <paramref name="style"/>.</summary>
    internal NoteLine? Line => At(Selection.To) is var (row, _) && row < lines.Length ? lines[row] : null;
    internal bool Within(string style)
    {
        var (row, column) = At(Selection.To);
        return row < lines.Length && lines[row].Spans.Any(span => (string?)span[2] == style && (int)span[0]! < column && column < (int)span[1]!);
    }

    internal void GoTo(int line)
    {
        var at = StartOf(line);
        Box.Focus(FocusState.Programmatic);
        Box.Document.Selection.SetRange(at, at);
        Box.Document.Selection.ScrollIntoView(PointOptions.Start);
    }

    /// <summary>The caret goes where something is dropped, so that it is put there.</summary>
    internal void Land(DragEventArgs e)
    {
        var at = Box.Document.GetRangeFromPoint(e.GetPosition(Box), PointOptions.ClientCoordinates).StartPosition;
        Box.Document.Selection.SetRange(at, at);
    }

    public new void Focus(FocusState how) => Box.Focus(how);

    // ── Changes ─────────────────────────────────────────────────────────────

    /// <summary>Does one of the engine's changes to what is selected; false: there is none to do here.</summary>
    internal bool Do(JsonNode change)
    {
        if (ReadOnly) return false;
        CatchUp();
        var (from, to) = Selection;
        if (Desk.Ask<NoteEdit>("note_change", new JsonArray(text, from, to, change)) is not { } edit) return false;
        Remember();
        Put(edit);
        return true;
    }

    internal bool Do(string change) => Do(JsonValue.Create(change));

    /// <summary>Asks where the chosen words lead. Always true: the key is taken.</summary>
    internal bool AskLink()
    {
        if (!ReadOnly) _ = Ask();
        return true;

        async Task Ask()
        {
            CatchUp();
            var (from, to) = Selection;
            var about = Desk.Ask<JsonArray>("note_link", new JsonArray(text, from, to))!;
            var isLink = (bool)about[1]!;
            var address = new TextBox { Text = (string)about[0]!, Header = "Where the words lead", PlaceholderText = "example.org", InputScope = new InputScope { Names = { new InputScopeName(InputScopeNameValue.Url) } } };
            var ask = new ContentDialog { XamlRoot = XamlRoot, Title = "Link", Content = address, PrimaryButtonText = isLink ? "Save" : "Add", SecondaryButtonText = isLink ? "Remove link" : "", CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Primary };
            void Look() => ask.IsPrimaryButtonEnabled = address.Text.Trim().Length > 0;
            address.TextChanged += (_, _) => Look();
            address.Loaded += (_, _) => address.SelectAll();
            Look();
            var answer = await Dialogs.Show(ask);
            if (answer != ContentDialogResult.None) Do(new JsonObject { ["link"] = answer == ContentDialogResult.Primary ? address.Text : "" });
            Focus(FocusState.Programmatic);
        }
    }

    void Put(NoteEdit edit)
    {
        ours = true;
        Box.Document.BatchDisplayUpdates();
        Box.Document.GetRange(edit.Start, edit.End).SetText(TextSetOptions.None, edit.Text.Replace('\n', '\r'));
        Follow();
        Rest(edit.From, edit.To);
        Box.Document.ApplyDisplayUpdates();
        ours = false;
        Changed?.Invoke();
        Moved?.Invoke();
    }

    /// <summary>Makes the text another one, touching only what differs, so the page does not jump.</summary>
    void Become(Shot shot)
    {
        var (old, now) = (text, shot.Text);
        int same = 0, tail = 0;
        while (same < old.Length && same < now.Length && old[same] == now[same]) same++;
        while (tail < old.Length - same && tail < now.Length - same && old[^(tail + 1)] == now[^(tail + 1)]) tail++;
        var locked = Box.IsReadOnly;
        // A box that is only read refuses changes from the program too.
        Box.IsReadOnly = false;
        ours = true;
        Box.Document.BatchDisplayUpdates();
        Box.Document.GetRange(same, old.Length - tail).SetText(TextSetOptions.None, now[same..^tail].Replace('\n', '\r'));
        Follow();
        Rest(shot.From, shot.To);
        Box.Document.ApplyDisplayUpdates();
        ours = false;
        Box.IsReadOnly = locked;
    }

    void Rest(int from, int to)
    {
        caret = to;
        Box.Document.Selection.SetRange(from, to);
    }

    void Remember()
    {
        redo.Clear();
        undo.Add(new(text, Selection.From, Selection.To));
        if (undo.Count > 200) undo.RemoveAt(0);
        typedAt = default;
    }

    void Back(List<Shot> from, List<Shot> to)
    {
        CatchUp();
        if (ReadOnly || from.Count == 0) return;
        to.Add(new(text, Selection.From, Selection.To));
        Become(from[^1]);
        from.RemoveAt(from.Count - 1);
        Changed?.Invoke();
        Moved?.Invoke();
    }

    void Typed(object sender, RoutedEventArgs e)
    {
        CatchUp();
        if (!ours && !composing) Offer();
    }

    /// <summary>Takes in what was typed. The box says so a moment late: a quick shortcut would change a text that is no more.</summary>
    void CatchUp()
    {
        if (ours || composing) return;
        var before = new Shot(text, caret, caret);
        var (from, to) = (Box.Document.Selection.StartPosition, Box.Document.Selection.EndPosition);
        if (!Follow()) return;
        ours = true;
        Rest(from, to);
        ours = false;
        // A run of typing is one step back.
        if (DateTime.UtcNow - typedAt > TimeSpan.FromSeconds(1))
        {
            redo.Clear();
            undo.Add(before);
        }
        typedAt = DateTime.UtcNow;
        Changed?.Invoke();
        Moved?.Invoke();
    }

    // ── Drawing ─────────────────────────────────────────────────────────────

    string Held()
    {
        Box.Document.GetText(TextGetOptions.None, out var now);
        return (now.EndsWith('\r') ? now[..^1] : now).Replace('\r', '\n').Replace('\v', '\n');
    }

    /// <summary>Reads the box and draws the lines that are not as they were; false: nothing was changed.</summary>
    bool Follow()
    {
        var now = Held();
        // A text too long for a look has no drawn lines: that alone is no change to step back over.
        if (now == text && (drawn.Length > 0 || rows.Length > 0 && lines.Length == 0)) return false;
        text = now;
        var look = Desk.Ask<NoteLook>("note_look", text)!;
        (Count, Outline, lines) = (look.Count, look.Outline ?? [], look.Lines ?? []);
        rows = text.Split('\n');
        var marks = lines.Select((line, at) => Mark(line, rows[at])).ToArray();
        int same = 0, tail = 0;
        while (same < marks.Length && same < drawn.Length && marks[same] == drawn[same]) same++;
        while (tail < marks.Length - same && tail < drawn.Length - same && marks[^(tail + 1)] == drawn[^(tail + 1)]) tail++;
        var (was, start) = (ours, StartOf(same));
        ours = true;
        for (var row = same; row < marks.Length - tail; row++)
        {
            Draw(start, rows[row], lines[row]);
            start += rows[row].Length + 1;
        }
        ours = was;
        drawn = marks;
        PlaceSoon();
        return true;
    }

    static string Mark(NoteLine line, string row) => $"{line.Kind}{line.Detail} {row}";

    void Redraw()
    {
        drawn = [];
        Box.Document.BatchDisplayUpdates();
        Follow();
        Box.Document.ApplyDisplayUpdates();
    }

    void Draw(int start, string row, NoteLine line)
    {
        var whole = Box.Document.GetRange(start, start + row.Length + 1);
        whole.CharacterFormat = Box.Document.GetDefaultCharacterFormat();
        var size = (float)Box.FontSize * Point;
        var format = whole.CharacterFormat;
        format.Size = size;
        format.ForegroundColor = Colour("DlTextBrush");
        var (left, above) = (0f, 0f);
        switch (line.Kind)
        {
            case "heading":
                format.Size = size * line.Detail switch { 1 => 1.6f, 2 => 1.32f, 3 => 1.15f, _ => 1.05f };
                format.Weight = 600;
                above = line.Detail < 3 ? 10 : 4;
                break;
            case "quote": left = 18; format.ForegroundColor = Colour("DlDimBrush"); break;
            case "callout": left = 18; break;
            case "summary": format.Weight = 600; break;
            case "code" or "table":
                format.Name = "Consolas";
                format.Size = size * .92f;
                left = line.Kind == "code" ? 14 : 0;
                break;
            case "edge": left = 14; format.Size = size * .5f; break;
            case "bullet" or "numbered" or "task":
                left = Marker + Step * line.Depth;
                if (line is { Kind: "task", Detail: 1 })
                {
                    format.Strikethrough = FormatEffect.On;
                    format.ForegroundColor = Colour("DlHintBrush");
                }
                break;
        }
        whole.ParagraphFormat.SetIndents(0, left * Point, 0);
        whole.ParagraphFormat.SpaceBefore = above * Point;
        whole.ParagraphFormat.SpaceAfter = 3 * Point;
        if (line.File is not null) whole.ParagraphFormat.SetLineSpacing(LineSpacingRule.Exactly, (float)(NoteFileCard.HeightOf(FileOf(line)) + 12) * Point);
        else whole.ParagraphFormat.SetLineSpacing(LineSpacingRule.Multiple, 1.15f);

        foreach (var span in line.Spans)
        {
            var part = Box.Document.GetRange(start + (int)span[0]!, start + (int)span[1]!).CharacterFormat;
            switch ((string?)span[2])
            {
                case "bold": part.Weight = 700; break;
                case "italic": part.Italic = FormatEffect.On; break;
                case "strike": part.Strikethrough = FormatEffect.On; break;
                case "underline": part.Underline = UnderlineType.Single; break;
                case "code": part.Name = "Consolas"; part.BackgroundColor = Colour("DlRaisedBrush"); break;
                case "highlight": part.BackgroundColor = Colour("DlMarkBrush"); break;
                case "tag": part.ForegroundColor = Colour("DlAccentBrush"); break;
                case "link" or "wiki": part.ForegroundColor = Colour("DlAccentBrush"); part.Underline = UnderlineType.Single; break;
                case { } colour: part.ForegroundColor = Colour($"DlInk{char.ToUpper(colour[0])}{colour[1..]}Brush"); break;
            }
        }
        // Without its end, which keeps the line a line.
        if (line.Kind == "rule") Box.Document.GetRange(start, start + row.Length).CharacterFormat.Hidden = FormatEffect.On;
        foreach (var hidden in line.Hidden) Box.Document.GetRange(start + hidden[0], start + hidden[1]).CharacterFormat.Hidden = FormatEffect.On;
    }

    Windows.UI.Color Colour(string brush) => ((SolidColorBrush)Show.Brush(brush, ActualTheme)).Color;

    /// <summary>The boxes and grounds go where the lines are once those are laid out.</summary>
    void PlaceSoon()
    {
        if (placing) return;
        placing = true;
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => { placing = false; Place(); });
    }

    void Place()
    {
        if (!IsLoaded) return;
        Under.Children.Clear();
        int start = 0, check = 0, dot = 0, card = 0;
        Rectangle? ground = null;
        for (var row = 0; row < lines.Length; start += rows[row++].Length + 1)
        {
            var line = lines[row];
            var at = Where(start + Math.Min(line.Prefix, rows[row].Length));
            var x = Step * line.Depth;
            switch (line.Kind)
            {
                case "task":
                    var box = Next(checks, check++, NewCheck);
                    box.Tag = row;
                    box.IsChecked = line.Detail == 1;
                    box.IsEnabled = !ReadOnly;
                    AutomationProperties.SetName(box, rows[row][line.Prefix..]);
                    Put(box, x, at.Y + (at.Height - 20) / 2 - 2);
                    break;
                case "bullet" or "numbered":
                    var mark = Next(dots, dot++, () => new() { IsHitTestVisible = false, Width = Marker - 8, TextAlignment = TextAlignment.Right });
                    (mark.Text, mark.FontSize) = (line.Kind == "bullet" ? "\u2022" : $"{line.Number}.", Box.FontSize);
                    mark.Foreground = Show.Brush("DlHintBrush", ActualTheme);
                    Put(mark, x, at.Y);
                    break;
                case "rule": Ground(at.Y + at.Height / 2, "DlCardLineBrush", ActualWidth, 0).Height = 2; break;
                case "file":
                    var file = Next(cards, card++, () => new(this));
                    file.Draw(FileOf(line), row);
                    file.Width = Math.Min(420, Math.Max(0, ActualWidth));
                    Put(file, 0, at.Y + 4);
                    break;
                case "code" or "edge" or "quote" or "callout":
                    if (row == 0 || Family(lines[row - 1].Kind) != Family(line.Kind))
                        ground = Ground(at.Y - 2, line.Kind == "callout" ? "DlAccentSoftBrush" : "DlRaisedBrush", ActualWidth, 8);
                    var height = Math.Max(0, Where(start + rows[row].Length).Bottom + 1 - Canvas.GetTop(ground));
                    ground!.Height = height;
                    if (line.Kind is "quote" or "callout") Ground(Canvas.GetTop(ground), "DlAccentBrush", 3, 1.5).Height = height;
                    break;
            }
        }
        Spare(checks, check);
        Spare(dots, dot);
        Spare(cards, card);

        static void Put(UIElement what, double x, double y)
        {
            Canvas.SetLeft(what, x);
            Canvas.SetTop(what, y);
        }
    }

    Rectangle Ground(double y, string brush, double width, double round)
    {
        var ground = new Rectangle { RadiusX = round, RadiusY = round, Width = Math.Max(0, width), Fill = Show.Brush(brush, ActualTheme) };
        Canvas.SetTop(ground, y);
        Under.Children.Add(ground);
        return ground;
    }

    T Next<T>(List<T> known, int at, Func<T> make) where T : UIElement
    {
        if (at < known.Count) return known[at];
        var one = make();
        known.Add(one);
        Over.Children.Add(one);
        return one;
    }

    void Spare<T>(List<T> known, int used) where T : UIElement
    {
        while (known.Count > used)
        {
            Over.Children.Remove(known[^1]);
            known.RemoveAt(known.Count - 1);
        }
    }

    NoteFile FileOf(NoteLine line) =>
        files.FirstOrDefault(file => file.Hash == line.File) ?? new(line.File!, line.Name ?? "", line.Image, "", false);

    /// <summary>Takes the file on a line out of the note.</summary>
    internal void RemoveFile(int row)
    {
        Select(StartOf(row), StartOf(row));
        Do("delete");
    }

    internal void Select(int from, int to)
    {
        Box.Document.Selection.SetRange(from, to);
        Box.Document.Selection.ScrollIntoView(PointOptions.None);
    }

    static string Family(string kind) => kind == "edge" ? "code" : kind;

    CheckBox NewCheck()
    {
        var check = new CheckBox { MinWidth = 20, Width = 20, MinHeight = 20, Height = 20, Padding = new(0), IsTabStop = false };
        ToolTipService.SetToolTip(check, "Done or not (Ctrl+Enter)");
        check.Click += (_, _) => Do(new JsonObject { ["tick"] = (int)check.Tag });
        return check;
    }

    Windows.Foundation.Rect Where(int position)
    {
        Box.Document.GetRange(position, position).GetRect(PointOptions.ClientCoordinates, out var rect, out _);
        return rect;
    }

    /// <summary>The line and the place in it of a position in the text.</summary>
    (int Row, int Column) At(int position)
    {
        var row = 0;
        while (row < rows.Length - 1 && position > rows[row].Length) position -= rows[row++].Length + 1;
        return (row, position);
    }

    int StartOf(int row) => rows.Take(row).Sum(line => line.Length + 1);

    // ── The caret, the keys, the clipboard ──────────────────────────────────

    void CaretMoved(object sender, RoutedEventArgs e)
    {
        // The caret moves before the box says that something was typed: its place is judged once that is in.
        if (ours || composing || Held() != text) return;
        var (from, to) = Selection;
        if (from == to)
        {
            // It never rests on a mark: what is typed next goes where it looks.
            var fixedAt = Seen(to, to < caret);
            if (fixedAt != to)
            {
                ours = true;
                Rest(fixedAt, fixedAt);
                ours = false;
            }
            caret = fixedAt;
        }
        if (Complete.IsOpen) Offer();
        Moved?.Invoke();
    }

    /// <summary>The nearest place to <paramref name="position"/> that can be seen, going <paramref name="left"/> or right.</summary>
    int Seen(int position, bool left)
    {
        var (row, column) = At(position);
        if (row >= lines.Length || lines[row].Kind is "file" or "edge") return position;
        var start = position - column;
        if (column < lines[row].Prefix) return left && row > 0 && caret == start + lines[row].Prefix ? start - 1 : start + lines[row].Prefix;
        foreach (var hidden in lines[row].Hidden)
            if (hidden[0] < column && column < hidden[1]) return start + (left ? hidden[0] : hidden[1]);
        return position;
    }

    static bool Down(VirtualKey key) => InputKeyboardSource.GetKeyStateForCurrentThread(key).HasFlag(CoreVirtualKeyStates.Down);

    void Pressed(object sender, KeyRoutedEventArgs e)
    {
        var (ctrl, shift, alt) = (Down(VirtualKey.Control), Down(VirtualKey.Shift), Down(VirtualKey.Menu));
        if (Complete.IsOpen && !ctrl && !alt && ChooseWith(e.Key)) { e.Handled = true; return; }
        // AltGr arrives as Ctrl and Alt together and types a letter.
        if (composing || (ctrl && alt)) return;
        e.Handled = (ctrl, shift, alt, e.Key) switch
        {
            (true, false, _, VirtualKey.Z) => Then(() => Back(undo, redo)),
            (true, false, _, VirtualKey.Y) or (true, true, _, VirtualKey.Z) => Then(() => Back(redo, undo)),
            (true, false, _, VirtualKey.B) => Do("bold"),
            (true, false, _, VirtualKey.I) => Do("italic"),
            (true, false, _, VirtualKey.U) => Do("underline"),
            (true, true, _, VirtualKey.X) => Do("strike"),
            (true, true, _, VirtualKey.H) => Do("highlight"),
            (true, false, _, VirtualKey.K) => AskLink(),
            (true, false, _, >= VirtualKey.Number0 and <= VirtualKey.Number3) => Do(new JsonObject { ["heading"] = e.Key - VirtualKey.Number0 }),
            (true, true, _, VirtualKey.Number7) => Do(new JsonObject { ["insert"] = "numbered" }),
            (true, true, _, VirtualKey.Number8) => Do("bullet"),
            (true, true, _, VirtualKey.Number9) => Do("task"),
            (true, false, _, VirtualKey.Enter) => Open() || (Line?.Kind == "task" && Do(new JsonObject { ["tick"] = At(Selection.To).Row })),
            (false, false, true, VirtualKey.Up) => Do("up"),
            (false, false, true, VirtualKey.Down) => Do("down"),
            (false, _, false, VirtualKey.Enter) => (!shift && Do("enter")) || NewLine(),
            (false, _, false, VirtualKey.Back) => Do("backspace"),
            (false, false, false, VirtualKey.Delete) => Do("delete"),
            (false, false, false, VirtualKey.Space) => Do("space"),
            // Only in a list, where it nests: elsewhere Tab goes on to the next control.
            (false, _, false, VirtualKey.Tab) when Line?.Kind is "bullet" or "numbered" or "task" or "code" => Do(shift ? "outdent" : "indent"),
            _ => false,
        };

        static bool Then(Action act) { act(); return true; }
    }

    /// <summary>A new line that takes nothing of the last one's look with it.</summary>
    bool NewLine()
    {
        if (ReadOnly) return false;
        CatchUp();
        var (from, to) = Selection;
        Remember();
        Put(new(from, to, "\n", from + 1, from + 1));
        return true;
    }

    /// <summary>Follows the link the caret is in.</summary>
    bool Open()
    {
        var (row, column) = At(Selection.To);
        if (row >= lines.Length) return false;
        foreach (var span in lines[row].Spans)
            if ((string?)span[2] is "link" or "wiki" && (int)span[0]! <= column && column <= (int)span[1]! && (string?)span[3] is { } leads)
            {
                Followed?.Invoke((string)span[2]!, leads);
                return true;
            }
        return false;
    }

    void Copying(RichEditBox sender, TextControlCopyingToClipboardEventArgs args) => args.Handled = Copy() is not null;

    void Cutting(RichEditBox sender, TextControlCuttingToClipboardEventArgs args)
    {
        var copied = Copy();
        args.Handled = copied is not null;
        // What is not on the clipboard is not taken out.
        if (copied != true) return;
        var (from, to) = Selection;
        Remember();
        Put(new(from, to, "", from, from));
    }

    /// <summary>Null: nothing of it is selected. False: the clipboard could not be had, which has been said.</summary>
    bool? Copy()
    {
        CatchUp();
        var (from, to) = Selection;
        if (from == to || (string?)Desk.Call("note_picked", new JsonArray(text, from, to)) is not { } words) return null;
        return Pasteboard.Put(words);
    }

    async void Pasted(object sender, TextControlPasteEventArgs e)
    {
        e.Handled = true;
        if (ReadOnly || Pasteboard.Read() is not { } data) return;
        if (!data.Contains(StandardDataFormats.Text))
        {
            FilesPasted?.Invoke(data);
            return;
        }
        try
        {
            var words = (await data.GetTextAsync()).ReplaceLineEndings("\n");
            CatchUp();
            var (from, to) = Selection;
            Remember();
            Put(new(from, to, words, from + words.Length, from + words.Length));
        }
        catch (Exception e2) { Log.Write($"Pasting failed: {e2.Message}"); App.Main.Say("Windows did not hand over what was copied. Copy it again."); }
    }

    // ── What is being typed, offered ────────────────────────────────────────

    void Offer()
    {
        var (from, to) = Selection;
        var found = from == to && !ReadOnly ? Desk.Ask<Completion[]>("note_complete", new JsonArray(text, to, Note)) ?? [] : [];
        if (found.Length == 0) { Complete.IsOpen = false; return; }
        Choices.ItemsSource = found;
        Choices.SelectedIndex = 0;
        var at = Where(to);
        (Complete.HorizontalOffset, Complete.VerticalOffset) = (Math.Max(0, at.X), at.Bottom + 6);
        Complete.IsOpen = true;
    }

    bool ChooseWith(VirtualKey key)
    {
        switch (key)
        {
            case VirtualKey.Escape: Complete.IsOpen = false; return true;
            case VirtualKey.Down: Choices.SelectedIndex = Math.Min(Choices.SelectedIndex + 1, Choices.Items.Count - 1); break;
            case VirtualKey.Up: Choices.SelectedIndex = Math.Max(Choices.SelectedIndex - 1, 0); break;
            case VirtualKey.Enter or VirtualKey.Tab when Choices.SelectedItem is Completion choice: Take(choice); return true;
            default: return false;
        }
        Choices.ScrollIntoView(Choices.SelectedItem);
        return true;
    }

    void Chosen(object sender, ItemClickEventArgs e) => Take((Completion)e.ClickedItem);

    void Take(Completion choice)
    {
        Complete.IsOpen = false;
        Do(new JsonObject { [choice.Kind] = choice.Id });
        Box.Focus(FocusState.Programmatic);
    }

    void Left(object sender, RoutedEventArgs e)
    {
        // A click on a choice takes the focus for a moment.
        if (FocusManager.GetFocusedElement(XamlRoot) is not ListViewItem) Complete.IsOpen = false;
    }
}
