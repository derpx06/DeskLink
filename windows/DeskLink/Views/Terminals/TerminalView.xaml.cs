using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.Brushes;
using Microsoft.Graphics.Canvas.Geometry;
using Microsoft.Graphics.Canvas.UI;
using Microsoft.Graphics.Canvas.UI.Xaml;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;
using Windows.Foundation;
using Windows.System;
using Windows.UI;

namespace DeskLink.Views.Terminals;

/// <summary>
/// One shared terminal, to type in. The engine keeps the screen and knows what a key means; this draws the cells and
/// hands over what the person does. It is joined while it is on show only: hidden, it must not hold the terminal's size.
/// </summary>
public sealed partial class TerminalView : UserControl
{
    const double Usual = 14;
    /// <summary>Kept while the app runs.</summary>
    static double size = Usual;

    readonly Screen screen = new();
    readonly Dictionary<Color, CanvasSolidColorBrush> brushes = [];
    /// <summary>The room is asked for once it stands still; a terminal redraws itself at each size.</summary>
    readonly DispatcherTimer settle = new() { Interval = TimeSpan.FromMilliseconds(60) };
    TerminalFont? font;
    string id = "";
    (int Rows, int Columns) room;
    /// <summary>Asked to be opened; open, which can take seconds; and could not be, which has been said.</summary>
    bool joined, ready, failed;
    readonly HashSet<string> opening = [];
    /// <summary>What was typed before it is open goes in then, in the same order.</summary>
    readonly List<Action> early = [];
    bool composing, focused;
    // Chosen words, by line (the oldest kept is 0) and column, and as they were: other words there are no longer chosen.
    ((int Line, int Column) From, (int Line, int Column) To)? chosen;
    string chosenWords = "";
    // The press under way: choosing words, a button the program has, or a finger that moves the page.
    (int Line, int Column)? anchor;
    int? held;
    double? finger;
    (int, int) pointed;

    public TerminalView()
    {
        InitializeComponent();
        settle.Tick += (_, _) => { settle.Stop(); Room(); };
        Loaded += (_, _) => { Desk.Happened += Heard; App.Main.AppWindow.Changed += Seen; if (id.Length > 0) settle.Start(); };
        Unloaded += (_, _) => { Desk.Happened -= Heard; App.Main.AppWindow?.Changed -= Seen; Leave(); Paper.RemoveFromVisualTree(); };
        TestDoor.Verbs["terminal_words"] = _ => string.Join("\n", Enumerable.Range(0, screen.Rows.Length).Select(row => screen.Words(row).TrimEnd()));
    }

    /// <summary>It is over and the person wants a new one, or wants to go back to the list.</summary>
    public event Action? Restarted, Closed;

    public void Show(string terminal, string name)
    {
        AutomationProperties.SetName(Keys, $"Terminal {name}. What you type goes to it");
        if (terminal != id) { Leave(); id = terminal; }
        if (IsLoaded) settle.Start();
        Keys.Focus(FocusState.Programmatic);
    }

    /// <summary>With the window closed nobody looks at it here: the phone may have it in its own size.</summary>
    void Seen(Microsoft.UI.Windowing.AppWindow window, Microsoft.UI.Windowing.AppWindowChangedEventArgs now)
    {
        // One that has ended keeps its last words.
        if (!now.DidVisibilityChange || id.Length == 0 || End.Visibility == Visibility.Visible) return;
        if (window.IsVisible) settle.Start();
        else Leave();
    }

    /// <summary>Lets go of the terminal; it lives on.</summary>
    public void Leave()
    {
        settle.Stop();
        // One that is still being opened is closed once it is: Join.
        if (ready) Call("terminal_close", id);
        joined = ready = failed = false;
        early.Clear();
        Choose(null);
        End.Visibility = Visibility.Collapsed;
    }

    /// <summary>Joins it again: it was only this view that had stopped.</summary>
    public void Again()
    {
        Leave();
        settle.Start();
        Keys.Focus(FocusState.Programmatic);
    }

    // The screen.

    void Prepare(CanvasControl sender, CanvasCreateResourcesEventArgs args)
    {
        // The device is a new one after the graphics driver was, and on another screen the pixels are others.
        brushes.Clear();
        font = new((float)size, sender.Dpi / 96);
        Fit(sender, null);
    }

    void Fit(object sender, SizeChangedEventArgs? e) { if (id.Length > 0) { settle.Stop(); settle.Start(); } }

    void Room()
    {
        if (font is null || Paper.ActualWidth < 20 || Paper.ActualHeight < 20) return;
        // The bar's own width is left free at the right.
        var now = (Math.Max(2, (int)(Paper.ActualHeight / font.CellHeight)), Math.Max(10, (int)((Paper.ActualWidth - 8) / font.CellWidth)));
        if (joined && now == room) return;
        room = now;
        if (ready) Call("terminal_size", new JsonArray(id, room.Rows, room.Columns));
        else if (!joined) Join();
    }

    async void Join()
    {
        (joined, failed) = (true, false);
        // Left and come back to while it opens: that one will do.
        if (!opening.Add(id)) return;
        var (asked, first) = (id, room);
        // It can take a moment: the program that keeps the terminals may have to start.
        try { await Task.Run(() => Desk.Call("terminal_open", new JsonArray(asked, first.Rows, first.Columns))); }
        catch (EngineException e)
        {
            if (asked == id) { (joined, failed) = (false, true); early.Clear(); }
            App.Main.Say(e.Message, InfoBarSeverity.Error);
            return;
        }
        finally { opening.Remove(asked); }
        // Left, or another was opened, meanwhile.
        if (!joined || asked != id) { Call("terminal_close", asked); return; }
        ready = true;
        if (room != first) Call("terminal_size", new JsonArray(id, room.Rows, room.Columns));
        Follow(all: true);
        List<Action> typed = [.. early];
        early.Clear();
        foreach (var each in typed) each();
    }

    /// <summary>To the open terminal. One that ended a moment ago takes nothing more; that it ended is said by its own card.</summary>
    static JsonNode? Call(string what, JsonNode with)
    {
        try { return Desk.Call(what, with); }
        catch (EngineException gone) { Log.Write($"{what}: {gone.Message}"); return null; }
    }

    /// <summary>Does it now, or once the terminal is open. For one that could not be opened it is not kept: it would run much later.</summary>
    void Send(Action what)
    {
        if (ready) what();
        else if (!failed) early.Add(what);
    }

    void Heard(string what, JsonNode? value)
    {
        if (what == "terminal" && ready && value!.GetValue<string>() == id) Follow();
    }

    void Follow(bool all = false)
    {
        List<int> changed;
        try { changed = screen.Follow(id, all); }
        // Not joined yet: it is asked for once it is.
        catch (EngineException) { return; }
        if (chosen is not null && changed.Count > 0 && Words(chosen.Value) != chosenWords) Choose(null);
        Bar.Maximum = screen.Above;
        Bar.Value = screen.Above - screen.Back;
        Bar.ViewportSize = Bar.LargeChange = screen.Rows.Length;
        Bar.Visibility = DeskLink.Theme.Show.If(screen.Above > 0);
        if (screen.Ended is { } over)
        {
            (EndedTitle.Text, EndedWords.Text) = over;
            if (End.Visibility == Visibility.Collapsed && focused) { End.Visibility = Visibility.Visible; Restart.Focus(FocusState.Programmatic); }
            End.Visibility = Visibility.Visible;
        }
        Place();
        Paper.Invalidate();
        Speak(changed);
    }

    /// <summary>The first row and column on show. A phone's size can be more than there is room for: the cursor stays in view.</summary>
    (int Row, int Column) Corner()
    {
        var at = screen.Cursor ?? (0, 0, "");
        return (Math.Clamp(at.Row - room.Rows + 1, 0, Math.Max(0, screen.Rows.Length - room.Rows)), Math.Clamp(at.Column - room.Columns + 1, 0, Math.Max(0, screen.Columns - room.Columns)));
    }

    Rect CellAt(int row, int column, int cells = 1)
    {
        var corner = Corner();
        return new((column - corner.Column) * font!.CellWidth, (row - corner.Row) * font.CellHeight, cells * font.CellWidth, font.CellHeight);
    }

    CanvasSolidColorBrush Brush(Color colour)
    {
        if (brushes.Count > 512) brushes.Clear(); // a picture made of letters has thousands
        return brushes.TryGetValue(colour, out var brush) ? brush : brushes[colour] = new(Paper, colour);
    }

    void Draw(CanvasControl sender, CanvasDrawEventArgs args)
    {
        if (font is null) return;
        var to = args.DrawingSession;
        // Cells are whole pixels: their edges need no smoothing, and with it there would be seams.
        to.Antialiasing = CanvasAntialiasing.Aliased;
        for (var row = 0; row < screen.Rows.Length; row++)
            foreach (var run in screen.Rows[row])
                if (run.Ground is { } ground) to.FillRectangle(CellAt(row, run.At, run.Cells), Brush(ground));
        if (chosen is { } words)
            for (var row = 0; row < screen.Rows.Length; row++)
            {
                var line = row + screen.Above - screen.Back;
                if (line < words.From.Line || line > words.To.Line) continue;
                var (from, last) = (line == words.From.Line ? words.From.Column : 0, line == words.To.Line ? words.To.Column : screen.Columns - 1);
                to.FillRectangle(CellAt(row, from, last - from + 1), Brush(Ink.Chosen));
            }
        for (var row = 0; row < screen.Rows.Length; row++)
            foreach (var run in screen.Rows[row])
                Draw(to, row, run, run.Ink ?? Ink.Text);
        if (screen.Cursor is not { } at) return;
        var cell = CellAt(at.Row, at.Column);
        var under = screen.Rows[at.Row].FirstOrDefault(run => run.At <= at.Column && at.Column < run.At + run.Cells);
        if (!focused) { to.DrawRectangle(new(cell.X + .5, cell.Y + .5, cell.Width - 1, cell.Height - 1), Brush(Ink.Cursor)); return; }
        switch (at.Shape)
        {
            case "bar": to.FillRectangle(new(cell.X, cell.Y, 2, cell.Height), Brush(Ink.Cursor)); break;
            case "under": to.FillRectangle(new(cell.X, cell.Y + cell.Height - 2, cell.Width, 2), Brush(Ink.Cursor)); break;
            default:
                if (under.Text is { } text && !under.Even) cell = CellAt(at.Row, under.At, under.Cells);
                to.FillRectangle(cell, Brush(Ink.Cursor));
                if (under.Text is not null)
                    Draw(to, at.Row, under.Even ? under with { At = at.Column, Cells = 1, Text = under.Text[at.Column - under.At].ToString() } : under, Ink.Ground);
                break;
        }
    }

    void Draw(CanvasDrawingSession to, int row, Run run, Color ink)
    {
        var place = CellAt(row, run.At, run.Cells);
        var brush = Brush(ink);
        if (!run.Even || !Lines.Draw(to, run.Text, place, font!.CellWidth, brush) && !font.Draw(to, run.Text, (float)place.X, (float)place.Y, run.Bold, run.Italic, brush))
        {
            // Each on its own cell, whatever it is: nothing after it moves.
            if (!run.Even) font!.DrawShape(to, run.Text, (float)place.X, (float)place.Y, (float)place.Width, run.Bold, run.Italic, brush);
            else for (var at = 0; at < run.Text.Length; at++)
            {
                var one = run with { At = run.At + at, Cells = 1, Text = run.Text[at].ToString() };
                var cell = CellAt(row, one.At);
                if (!Lines.Draw(to, one.Text, cell, font!.CellWidth, brush) && !font.Draw(to, one.Text, (float)cell.X, (float)cell.Y, run.Bold, run.Italic, brush))
                    font.DrawShape(to, one.Text, (float)cell.X, (float)cell.Y, (float)cell.Width, run.Bold, run.Italic, brush);
            }
        }
        if (run.Underline) to.FillRectangle(new(place.X, place.Y + font!.Baseline + 2, place.Width, 1), brush);
    }

    /// <summary>The box that is typed in follows the cursor: there an input method shows its list.</summary>
    void Place()
    {
        if (font is null || screen.Cursor is not { } at) return;
        var cell = CellAt(at.Row, at.Column);
        Canvas.SetLeft(Keys, cell.X);
        Canvas.SetTop(Keys, cell.Y);
        Keys.FontSize = size;
    }

    /// <summary>Reads new output aloud where a screen reader listens.</summary>
    void Speak(List<int> changed)
    {
        if (changed.Count is 0 or > 12 || !AutomationPeer.ListenerExists(AutomationEvents.LiveRegionChanged)) return;
        var words = string.Join('\n', changed.Select(row => screen.Words(row).Replace("\0", "").Trim()).Where(line => line.Length > 0));
        if (words.Length > 0)
            (FrameworkElementAutomationPeer.FromElement(Keys) ?? FrameworkElementAutomationPeer.CreatePeerForElement(Keys))
                .RaiseNotificationEvent(AutomationNotificationKind.Other, AutomationNotificationProcessing.MostRecent, words, "terminal");
    }

    // The keyboard.

    static bool Down(VirtualKey key) => InputKeyboardSource.GetKeyStateForCurrentThread(key).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);

    /// <summary>A key that types nothing, by the engine's name for it (engine/src/terminals/keys.rs).</summary>
    static string? Named(VirtualKey key) => key switch
    {
        VirtualKey.Back => "Backspace",
        VirtualKey.Enter or VirtualKey.Tab or VirtualKey.Escape or VirtualKey.Left or VirtualKey.Up or VirtualKey.Right or VirtualKey.Down
            or VirtualKey.Home or VirtualKey.End or VirtualKey.PageUp or VirtualKey.PageDown or VirtualKey.Insert or VirtualKey.Delete => key.ToString(),
        >= VirtualKey.F1 and <= VirtualKey.F12 => key.ToString(),
        _ => null,
    };

    [LibraryImport("user32.dll")] private static unsafe partial int ToUnicode(uint key, uint scan, byte* state, char* text, int room, uint flags);

    /// <summary>What a key writes on the person's own keyboard, without Ctrl or Alt.</summary>
    static unsafe string? Character(VirtualKey key, bool shift)
    {
        var state = stackalloc byte[256];
        new Span<byte>(state, 256).Clear();
        if (shift) state[(int)VirtualKey.Shift] = 0x80;
        var text = stackalloc char[8];
        // 4: a dead key waiting for its letter goes on waiting.
        return ToUnicode((uint)key, 0, state, text, 8, 4) == 1 ? text[0].ToString() : null;
    }

    void KeyPressed(object sender, KeyRoutedEventArgs e)
    {
        // While an input method composes, its keys are its own.
        if (e.Handled || composing) return;
        var (shift, ctrl, alt) = (Down(VirtualKey.Shift), Down(VirtualKey.Control), Down(VirtualKey.Menu));
        // AltGr is Ctrl+Alt to Windows, and it types.
        if (Down(VirtualKey.RightMenu) && ctrl) ctrl = alt = false;
        if (Ours(e.Key, shift, ctrl, alt)) { e.Handled = true; return; }
        // Windows' own: close the window, its menu.
        if (alt && !ctrl && e.Key is VirtualKey.F4 or VirtualKey.Space && alt) return;
        var key = Named(e.Key) ?? ((ctrl || alt) && e.Key is not (VirtualKey.Control or VirtualKey.Shift or VirtualKey.Menu) ? Character(e.Key, shift) : null);
        // Ctrl+C is the C key on every keyboard: on a Russian or Greek one it writes a letter no program knows.
        if (ctrl && e.Key is >= VirtualKey.A and <= VirtualKey.Z && key is not [< (char)128]) key = ((char)('a' + (e.Key - VirtualKey.A))).ToString();
        if (key is null) return;
        e.Handled = true;
        Choose(null);
        Send(() => Call("terminal_key", new JsonArray(id, new JsonObject { ["key"] = key, ["shift"] = shift, ["alt"] = alt, ["ctrl"] = ctrl })));
    }

    /// <summary>The keys Windows' own terminal keeps for itself.</summary>
    bool Ours(VirtualKey key, bool shift, bool ctrl, bool alt)
    {
        if (alt) return false;
        switch (key)
        {
            // With words chosen it copies them; without, it is the program's: stop.
            case VirtualKey.C when ctrl && (shift || chosen is not null): Copy(); return true;
            case VirtualKey.Insert when ctrl: Copy(); return true;
            case VirtualKey.V when ctrl: case VirtualKey.Insert when shift: Paste(); return true;
            case VirtualKey.A when ctrl && shift: ChooseAll(); return true;
            case VirtualKey.K when ctrl && shift: App.Main.FocusFind(); return true;
            case VirtualKey.Tab when ctrl: FocusManager.TryMoveFocus(shift ? FocusNavigationDirection.Previous : FocusNavigationDirection.Next, new() { SearchRoot = XamlRoot.Content }); return true;
            case VirtualKey.PageUp when shift: Scroll(screen.Rows.Length - 1); return true;
            case VirtualKey.PageDown when shift: Scroll(1 - screen.Rows.Length); return true;
            case VirtualKey.Home when shift && ctrl: Scroll(screen.Above); return true;
            case VirtualKey.End when shift && ctrl: Scroll(-screen.Above); return true;
            case VirtualKey.Add or (VirtualKey)187 when ctrl: Zoom(size + 1); return true;
            case VirtualKey.Subtract or (VirtualKey)189 when ctrl: Zoom(size - 1); return true;
            case VirtualKey.Number0 or VirtualKey.NumberPad0 when ctrl: Zoom(Usual); return true;
            default: return false;
        }
    }

    void Composing(TextBox sender, TextCompositionStartedEventArgs args) => (composing, Keys.Opacity) = (true, 1);

    void Composed(TextBox sender, TextCompositionEndedEventArgs args)
    {
        (composing, Keys.Opacity) = (false, 0);
        Typed(sender, null);
    }

    /// <summary>As the letter lands: TextChanged waits for the box to be drawn, and this one, never seen, may never be.</summary>
    void Typed(TextBox sender, TextBoxTextChangingEventArgs? e)
    {
        if (composing || Keys.Text.Length == 0) return;
        var words = Keys.Text;
        Keys.Text = "";
        Choose(null);
        Send(() => Call("terminal_type", new JsonArray(id, words)));
    }

    /// <summary>
    /// When a click's button comes up, the scroller around the page takes the keyboard for itself, and what is typed next went
    /// nowhere. (A release that is handled stops that too, and with it the double click.)
    /// </summary>
    void Losing(UIElement sender, LosingFocusEventArgs e)
    {
        if (e.NewFocusedElement is ScrollViewer) e.TryCancel();
    }

    void Focused(object sender, RoutedEventArgs e)
    {
        focused = Keys.FocusState != FocusState.Unfocused;
        Paper.Invalidate();
    }

    void Zoom(double to)
    {
        size = Math.Clamp(to, 8, 32);
        font = new((float)size, Paper.Dpi / 96);
        Room();
        Place();
        Paper.Invalidate();
    }

    // Copy and paste.

    string Words(((int Line, int Column) From, (int Line, int Column) To) of) =>
        (string?)Call("terminal_words", new JsonArray(id, new JsonArray(of.From.Line, of.From.Column), new JsonArray(of.To.Line, of.To.Column))) ?? "";

    void Choose(((int Line, int Column), (int Line, int Column))? words)
    {
        if (words is null && chosen is null) return;
        chosen = words;
        chosenWords = words is null || !ready ? "" : Words(chosen!.Value);
        Paper.Invalidate();
    }

    void ChooseAll() => Choose(((0, 0), (screen.Above + screen.Rows.Length - 1, screen.Columns - 1)));

    void Copy()
    {
        if (chosenWords.Length == 0) return;
        if (Pasteboard.Put(chosenWords.ReplaceLineEndings())) Choose(null);
    }

    async void Paste()
    {
        if (Pasteboard.Read() is not { } data) return;
        var to = id;
        try
        {
            var words = data.Contains(StandardDataFormats.Text) ? await data.GetTextAsync()
                : data.Contains(StandardDataFormats.StorageItems) ? Paths(await Model.Files.Items(data)) : "";
            if (words.Length > 0) await Paste(words, to);
        }
        // Another program holds the clipboard.
        catch (COMException e) { App.Main.Say(Pasteboard.InUse); Log.Write(e.Message); }
    }

    /// <summary>Another terminal than <paramref name="to"/> is not where it was meant to go.</summary>
    async Task Paste(string words, string to)
    {
        if (to != id) return;
        if (!ready) { Send(async () => await Paste(words, to)); return; }
        if (Call("terminal_paste", new JsonArray(id, words, false))?.Deserialize(Wire.Default.Question) is { } question)
        {
            if (await Dialogs.Ask(XamlRoot, question) && ready && to == id) Call("terminal_paste", new JsonArray(id, words, true));
        }
        Keys.Focus(FocusState.Programmatic);
    }

    /// <summary>However Windows brings a paste to the box, it is told as one.</summary>
    void Pasted(object sender, TextControlPasteEventArgs e)
    {
        e.Handled = true;
        Paste();
    }

    static string Paths(IReadOnlyList<Windows.Storage.IStorageItem> items) =>
        string.Join(' ', items.Select(item => item.Path.All(each => char.IsLetterOrDigit(each) || ":\\._-".Contains(each)) ? item.Path : $"\"{item.Path}\""));

    void Over(object sender, DragEventArgs e)
    {
        if (!e.DataView.Contains(StandardDataFormats.StorageItems)) return;
        e.AcceptedOperation = DataPackageOperation.Copy;
        e.DragUIOverride.Caption = "Write its path here";
    }

    async void Dropped(object sender, DragEventArgs e)
    {
        var to = id;
        await Paste(Paths(await Model.Files.Items(e)), to);
    }

    // The mouse, the pen and fingers.

    /// <summary>The cell of the screen under the pointer; the nearest when it is outside.</summary>
    (int Row, int Column) Cell(PointerRoutedEventArgs e)
    {
        var at = e.GetCurrentPoint(Paper).Position;
        var corner = Corner();
        return (Math.Clamp((int)(at.Y / font!.CellHeight) + corner.Row, 0, Math.Max(0, screen.Rows.Length - 1)), Math.Clamp((int)(at.X / font.CellWidth) + corner.Column, 0, screen.Columns - 1));
    }

    (int Line, int Column) Line((int Row, int Column) cell) => (cell.Row + screen.Above - screen.Back, cell.Column);

    /// <summary>Tells the program, unless Shift is held: then the mouse is always the window's. True when the program took it.</summary>
    bool Tell(string what, (int Row, int Column) cell, int? button)
    {
        if (!ready || Down(VirtualKey.Shift)) return false;
        return (bool?)Call("terminal_mouse", new JsonArray(id, new JsonObject
        {
            ["what"] = what, ["row"] = cell.Row, ["col"] = cell.Column, ["button"] = button, ["alt"] = Down(VirtualKey.Menu), ["ctrl"] = Down(VirtualKey.Control),
        })) ?? false;
    }

    void Press(object sender, PointerRoutedEventArgs e)
    {
        Keys.Focus(FocusState.Pointer);
        // Unhandled, a press goes on to the window, which takes the focus back.
        e.Handled = true;
        if (font is null || screen.Rows.Length == 0) return;
        var point = e.GetCurrentPoint(Touch);
        Touch.CapturePointer(e.Pointer);
        if (e.Pointer.PointerDeviceType == PointerDeviceType.Touch) { finger = point.Position.Y; return; }
        int button = point.Properties.PointerUpdateKind switch { PointerUpdateKind.MiddleButtonPressed => 1, PointerUpdateKind.RightButtonPressed => 2, _ => 0 };
        var cell = Cell(e);
        if (Tell("press", cell, button)) { (held, pointed) = (button, cell); Choose(null); return; }
        if (button != 0) return;
        Choose(null);
        anchor = Line(cell);
    }

    void Move(object sender, PointerRoutedEventArgs e)
    {
        if (font is null || screen.Rows.Length == 0) return;
        if (finger is { } start)
        {
            var now = e.GetCurrentPoint(Touch).Position.Y;
            var lines = (int)((now - start) / font.CellHeight);
            if (lines == 0) return;
            finger = start + lines * font.CellHeight;
            Scroll(lines);
            return;
        }
        var cell = Cell(e);
        if (anchor is { } from)
        {
            var y = e.GetCurrentPoint(Paper).Position.Y;
            if (y < 0) Scroll(1); else if (y > Paper.ActualHeight) Scroll(-1);
            var to = Line(cell);
            if (to != from || chosen is not null) Choose(to.CompareTo(from) < 0 ? (to, from) : (from, to));
        }
        else if (cell != pointed) { pointed = cell; Tell("move", cell, held); }
    }

    void Release(object sender, PointerRoutedEventArgs e)
    {
        if (held is { } button) Tell("release", Cell(e), button);
        Touch.ReleasePointerCapture(e.Pointer);
        Lost(sender, e);
    }

    void Lost(object sender, PointerRoutedEventArgs e) => (anchor, held, finger) = (null, null, null);

    double turned;

    void Wheel(object sender, PointerRoutedEventArgs e)
    {
        var point = e.GetCurrentPoint(Touch).Properties;
        if (point.IsHorizontalMouseWheel || font is null) return;
        e.Handled = true;
        if (Down(VirtualKey.Control)) { Zoom(size + Math.Sign(point.MouseWheelDelta)); return; }
        // A notch is 120 and three lines; a touchpad sends parts of it.
        turned += point.MouseWheelDelta / 40.0;
        var lines = (int)turned;
        if (lines == 0) return;
        turned -= lines;
        var cell = Cell(e);
        // The program hears notches, as from a wheel.
        for (var notch = 0; notch < Math.Max(1, Math.Abs(lines) / 3); notch++)
            if (!Tell(lines > 0 ? "up" : "down", cell, null)) { Scroll(lines); return; }
    }

    void Scroll(int lines)
    {
        if (!ready || lines == 0) return;
        Call("terminal_scroll", new JsonArray(id, lines));
        Follow();
    }

    void Scrolled(object sender, ScrollEventArgs e) => Scroll((int)Math.Round(screen.Above - e.NewValue) - screen.Back);

    void ChooseWord(object sender, DoubleTappedRoutedEventArgs e)
    {
        if (font is null || screen.Rows.Length == 0) return;
        var at = e.GetPosition(Paper);
        var corner = Corner();
        var row = Math.Clamp((int)(at.Y / font.CellHeight) + corner.Row, 0, screen.Rows.Length - 1);
        var words = screen.Words(row);
        // Paths and addresses are one word.
        bool Part(int column) => column >= 0 && column < words.Length && !char.IsWhiteSpace(words[column]) && !"\"'`()[]{}<>|,;".Contains(words[column]);
        var (from, to) = ((int)(at.X / font.CellWidth) + corner.Column, 0);
        if (!Part(from)) return;
        for (to = from; Part(to + 1); to++) ;
        while (Part(from - 1)) from--;
        Choose((Line((row, from)), Line((row, to))));
    }

    void Menu(UIElement sender, ContextRequestedEventArgs e)
    {
        var menu = new MenuFlyout();
        void Add(string words, string glyph, string keys, bool able, Action act)
        {
            var item = new MenuFlyoutItem { Text = words, Icon = new FontIcon { Glyph = glyph }, KeyboardAcceleratorTextOverride = keys, IsEnabled = able };
            item.Click += (_, _) => { act(); Keys.Focus(FocusState.Programmatic); };
            menu.Items.Add(item);
        }
        Add("Copy", "\uE8C8", "Ctrl+Shift+C", chosenWords.Length > 0, Copy);
        Add("Paste", "\uE77F", "Ctrl+V", true, Paste);
        menu.Items.Add(new MenuFlyoutSeparator());
        Add("Select all", "\uE8B3", "Ctrl+Shift+A", true, ChooseAll);
        e.Handled = true;
        if (e.TryGetPosition(Touch, out var at)) menu.ShowAt(Touch, at); else menu.ShowAt(Touch);
    }

    // The end.

    void PressRestart(object sender, RoutedEventArgs e) => Restarted?.Invoke();
    void PressClose(object sender, RoutedEventArgs e) => Closed?.Invoke();
}
