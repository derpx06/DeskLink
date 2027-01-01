using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.Windows.Storage.Pickers;
using Windows.ApplicationModel.DataTransfer;
using Windows.Storage;
using Windows.System;
using Windows.UI.Core;

namespace DeskLink.Views.Notes;

/// <summary>One note, open. It saves itself a moment after the last key, and when it is left.</summary>
public sealed partial class NoteEditor : UserControl
{
    readonly DispatcherTimer soon = new() { Interval = TimeSpan.FromMilliseconds(400) };
    Note? note;
    /// <summary>The version of the note the words here were typed over.</summary>
    long held;
    bool unsaved, drawing;

    public NoteEditor()
    {
        InitializeComponent();
        soon.Tick += (_, _) => Save();
        Text.Changed += () => { Typing(); DrawTools(); };
        Text.Moved += DrawTools;
        Text.Followed += Follow;
        Text.FilesPasted += Paste;
        Text.Hint = "Write, or type / for a list, a heading, a to-do…";
        foreach (var colour in Covers.Names.Prepend("")) Swatches.Children.Add(Swatch(colour, name => { Field("cover", name); DrawPage(); }));
        // The text has the same colours but grey.
        foreach (var colour in Covers.Names.SkipLast(1).Prepend("")) Inks.Children.Add(Swatch(colour, name => { Text.Do(new JsonObject { ["colour"] = name }); InkFlyout.Hide(); }));
        Loaded += (_, _) => FillBlocks();
        ActualThemeChanged += (_, _) => { if (note is not null) DrawPage(); };
        var find = new KeyboardAccelerator { Key = VirtualKey.F, Modifiers = VirtualKeyModifiers.Control };
        find.Invoked += (_, e) => { e.Handled = true; OpenFind(); };
        KeyboardAccelerators.Add(find);
        KeyboardAcceleratorPlacementMode = KeyboardAcceleratorPlacementMode.Hidden;
    }

    public event Action? Closed;
    /// <summary>A link leads to another note.</summary>
    public event Action<string>? Led;

    /// <summary>Opens a note; false: it could not leave the one that is open, or there is none by this id.</summary>
    public bool Open(string id)
    {
        if (!Save()) return false;
        var found = Desk.Ask<Note>("note", id);
        if (found is null)
        {
            // It may be in another device's notebook: a reminder comes from all of them.
            NoteDoing.Do("show", id);
            found = Desk.Ask<Note>("note", id);
        }
        if (found is null) { App.Main.Say("That note is no longer here."); return false; }
        note = found;
        held = found.Modified;
        CloseFind(this, new());
        drawing = true;
        Called.Text = found.Title;
        drawing = false;
        Text.Note = id;
        Text.ReadOnly = false;
        Text.Load(found.Body);
        Draw();
        Scroll.ChangeView(null, 0, null, true);
        return true;
    }

    /// <summary>It is on show: a new note is for writing its title at once, any other for reading or writing on.</summary>
    public void Begin()
    {
        // Only what is laid out can take the keyboard.
        UpdateLayout();
        if (Called.Text.Length + Text.Text.Length == 0) Called.Focus(FocusState.Programmatic);
        else Text.Focus(FocusState.Programmatic);
    }

    /// <summary>The note may have been changed on another device.</summary>
    public void Look()
    {
        if (note is null || Desk.Pretending) return;
        if (Desk.Ask<Note>("note", note.Id) is not { } now)
        {
            const string gone = "This note was deleted on another device.";
            // Nothing typed here is thrown away because it was deleted there: until it is copied the note stays open.
            if (!unsaved) App.Main.Say(gone);
            else if (!Rescue(gone)) return;
            unsaved = false;
            Leave();
            return;
        }
        if (now.Same(note) || unsaved) return;
        var other = now.Modified != held;
        note = now;
        if (other)
        {
            held = now.Modified;
            drawing = true;
            if (Called.Text != now.Title) Called.Text = now.Title;
            if (Text.Text != now.Body) Text.Refresh(now.Body);
            drawing = false;
        }
        Draw();
    }

    /// <summary>Saves what was typed; false: it could not, and has said why.</summary>
    public bool Save()
    {
        soon.Stop();
        if (!unsaved || note is null) return true;
        var words = new JsonObject { ["id"] = note.Id, ["held"] = held, ["title"] = Called.Text, ["body"] = Text.Text };
        if (NoteDoing.Do("save", words) is not JsonObject saved) { SavedLine.Text = "Not saved"; Live.Say(SavedLine); return false; }
        unsaved = false;
        held = (long)saved["modified"]!;
        SavedLine.Text = (string)saved["saved"]!;
        return true;
    }

    /// <summary>The words that could not be saved go to the clipboard, so they are not lost, and stay there when DeskLink ends. False: they could not.</summary>
    public bool Rescue(string why = "This note could not be saved.")
    {
        var copied = Pasteboard.Put($"{Called.Text}\n\n{Text.Text}");
        if (copied) Pasteboard.Keep();
        App.Main.Say(copied ? $"{why} Its text was copied: paste it somewhere safe." : $"{why} Its text could not be copied: the clipboard is in use by another program.",
            InfoBarSeverity.Warning, stays: true);
        return copied;
    }

    void Typing()
    {
        if (drawing) return;
        unsaved = true;
        SavedLine.Text = "Saving…";
        soon.Stop();
        soon.Start();
    }

    /// <summary>Lets go of the note, which is saved by now.</summary>
    public void Leave()
    {
        note = null;
        Closed?.Invoke();
    }

    void Back(object sender, RoutedEventArgs e)
    {
        if (Save()) Leave();
    }

    // ── Drawing ─────────────────────────────────────────────────────────────

    void Draw()
    {
        var now = note!;
        SavedLine.Text = now.Saved;
        Trashed.Visibility = Show.IfAny(now.Trash);
        TrashedWords.Text = now.Trash ?? "";
        Text.ReadOnly = Called.IsReadOnly = now.Trash is not null;
        Tools.Visibility = Pinned.Visibility = Bell.Visibility = Show.If(now.Trash is null);
        Pinned.IsChecked = now.Pinned;
        BellWords.Text = now.Reminder?.Words ?? "";
        BellWords.Visibility = Show.If(now.Reminder is not null && !narrow);
        ToolTipService.SetToolTip(Bell, now.Reminder?.Words ?? "Remind me");
        FilesTrouble.Visibility = Show.IfAny(now.FilesLine);
        FilesWords.Text = now.FilesLine ?? "";
        FilesAgain.Visibility = Show.If(now.FilesFailed);
        Text.Files = now.Files;
        DrawPage();
        DrawTools();
    }

    void DrawPage()
    {
        if (note is not { } now) return;
        drawing = true;
        Cover.Visibility = Show.IfAny(now.Cover);
        Cover.Background = Covers.Of(now.Cover, ActualTheme);
        IconBig.Text = now.Icon;
        IconBig.Visibility = Show.IfAny(now.Icon);
        if (Icon.Text != now.Icon) Icon.Text = now.Icon;
        Fonts.SelectedIndex = now.Font switch { "serif" => 1, "mono" => 2, _ => 0 };
        (Wide.IsOn, Small.IsOn) = (now.Wide, now.Small);
        Sheet.MaxWidth = now.Wide ? 1160 : 820;
        Text.Dress(now.Font, now.Small);
        foreach (var swatch in Swatches.Children.OfType<ToggleButton>()) swatch.IsChecked = (string)swatch.Tag == now.Cover;
        drawing = false;
    }

    void DrawTools()
    {
        Count.Text = Text.Count;
        var line = Text.Line;
        Heading.Content = line is { Kind: "heading" } ? $"Heading {line.Detail}" : "Text";
        foreach (var (button, style) in new[] { (Bold, "bold"), (Italic, "italic"), (Underline, "underline"), (Strike, "strike"), (Highlight, "highlight") })
            button.IsChecked = Text.Within(style);
        (Bullet.IsChecked, Todo.IsChecked, Quote.IsChecked) = (line?.Kind == "bullet", line?.Kind == "task", line?.Kind == "quote");
    }

    ToggleButton Swatch(string colour, Action<string> pick)
    {
        var name = colour.Length == 0 ? "None" : char.ToUpper(colour[0]) + colour[1..];
        var swatch = new ToggleButton { Tag = colour, Width = 28, Height = 28, MinWidth = 0, Padding = new(0), CornerRadius = new(14) };
        if (colour.Length == 0) swatch.Content = new FontIcon { Glyph = "\uE711", FontSize = 10 };
        else swatch.Content = new Microsoft.UI.Xaml.Shapes.Ellipse { Width = 18, Height = 18 };
        void Paint() { if (swatch.Content is Microsoft.UI.Xaml.Shapes.Ellipse dot) dot.Fill = Covers.Of(colour, swatch.ActualTheme); }
        swatch.Loaded += (_, _) => Paint();
        swatch.ActualThemeChanged += (_, _) => Paint();
        swatch.Click += (_, _) => { swatch.IsChecked = false; pick(colour); };
        AutomationProperties.SetName(swatch, name);
        ToolTipService.SetToolTip(swatch, name);
        return swatch;
    }

    // ── The page ────────────────────────────────────────────────────────────

    /// <summary>Changes one of the page's own settings; the words typed are saved first, so both are one version.</summary>
    void Field(string name, JsonNode value)
    {
        if (note is null || !Save() || NoteDoing.Do("field", note.Id, name, value) is null) return;
        // Not taken for what is in the box: a device's edit may have come in just before, and is shown then.
        Look();
    }

    void PickIcon(object sender, TextChangedEventArgs e)
    {
        if (drawing || note is null || Icon.Text == note.Icon) return;
        Field("icon", Icon.Text);
        if (note is null) return;
        IconBig.Text = note.Icon;
        IconBig.Visibility = Show.IfAny(note.Icon);
    }

    void PickFont(object sender, SelectionChangedEventArgs e)
    {
        if (drawing || Fonts.SelectedItem is not RadioButton { Tag: string font }) return;
        Field("font", font);
        DrawPage();
    }

    void PickWide(object sender, RoutedEventArgs e)
    {
        if (drawing) return;
        Field("width", Wide.IsOn ? "wide" : "");
        DrawPage();
    }

    void PickSmall(object sender, RoutedEventArgs e)
    {
        if (drawing) return;
        Field("small", Small.IsOn);
        DrawPage();
    }

    void Pin(object sender, RoutedEventArgs e) => Do("pin", note!.Id, Pinned.IsChecked == true);

    void PinKey(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        if (note is { Trash: null }) Do("pin", note.Id, !note.Pinned);
    }

    async void Remind(object sender, RoutedEventArgs e)
    {
        if (await ReminderDialog.Ask(XamlRoot, note!.Id)) Again();
    }

    void Restore(object sender, RoutedEventArgs e) => Do("restore", note!.Id);
    void RetryFiles(object sender, RoutedEventArgs e) => Do("retry_files");

    void Do(string what, params JsonNode?[] with)
    {
        if (!Save()) return;
        NoteDoing.Do(what, with);
        Again();
    }

    void Again()
    {
        Look();
        Desk.Call("look");
    }

    void FillMenu(object sender, object e)
    {
        Menu.Items.Clear();
        if (this.note is not { } note) return;
        if (Text.Outline.Length > 0)
        {
            var outline = new MenuFlyoutSubItem { Text = "Go to", Icon = new FontIcon { Glyph = "\uE8FD" } };
            foreach (var heading in Text.Outline)
            {
                var item = new MenuFlyoutItem { Text = new string(' ', (heading.Level - 1) * 4) + heading.Words };
                // Once the menu has gone: closing after its submenu, it takes the keyboard back.
                item.Click += (_, _) => DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () => Text.GoTo(heading.Line));
                outline.Items.Add(item);
            }
            Menu.Items.Add(outline);
        }
        Add("Find in this note", "\uE721", OpenFind, "Ctrl+F");
        Add("Copy text", "\uE8C8", () => NoteDoing.Copy((string)Desk.Call("note_words", new JsonArray(Called.Text, Text.Text))!));
        if (note.Trash is not null) return;
        Add("Duplicate", "\uF413", () => { if (Save() && (string?)NoteDoing.Do("duplicate", note.Id) is { } id) Led?.Invoke(id); });
        Menu.Items.Add(new MenuFlyoutSeparator());
        Add(note.Archived ? "Take out of the archive" : "Archive", "\uE7B8", () => Do("archive", note.Id, !note.Archived));
        Add("Delete", "\uE74D", () =>
        {
            if (!Save() || NoteDoing.Do("trash", note.Id) is null) return;
            Leave();
            App.Main.Say("Moved to the trash");
        });

        void Add(string words, string glyph, Action act, string? key = null)
        {
            var item = new MenuFlyoutItem { Text = words, Icon = new FontIcon { Glyph = glyph }, KeyboardAcceleratorTextOverride = key ?? "" };
            item.Click += (_, _) => act();
            Menu.Items.Add(item);
        }
    }

    // ── The text ────────────────────────────────────────────────────────────

    void TitleTyped(object sender, TextChangedEventArgs e) => Typing();

    void TitleKey(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key is not (VirtualKey.Enter or VirtualKey.Down) || (e.Key == VirtualKey.Down && Called.SelectionStart < Called.Text.Length)) return;
        e.Handled = true;
        Text.Select(0, 0);
        Text.Focus(FocusState.Programmatic);
    }

    void Press(object sender, RoutedEventArgs e) => Change((string)((FrameworkElement)sender).Tag);
    void PressLink(object sender, RoutedEventArgs e) => Text.AskLink();
    void PickHeading(object sender, RoutedEventArgs e) => Change(new JsonObject { ["heading"] = int.Parse((string)((FrameworkElement)sender).Tag) });

    /// <summary>Does it to the text and gives the caret back to it.</summary>
    void Change(JsonNode change)
    {
        Text.Do(change);
        DrawTools();
        Text.Focus(FocusState.Programmatic);
    }

    void FillBlocks()
    {
        if (Blocks.Items.Count > 0) return;
        foreach (var block in (JsonArray)Desk.Call("note_blocks")!)
        {
            var item = new MenuFlyoutItem { Text = (string)block!["words"]! };
            item.Click += (_, _) => Change(new JsonObject { ["insert"] = (string)block["id"]! });
            Blocks.Items.Add(item);
        }
    }

    void Follow(string kind, string leads)
    {
        if (kind == "wiki")
        {
            if ((string?)Desk.Call("note_called", leads) is { } id) Led?.Invoke(id);
            else App.Main.Say($"There is no note called \u201C{leads}\u201D here.");
            return;
        }
        // Only a page or an address: a note from another device must not start a program here.
        if (Uri.TryCreate(leads.Contains(':') ? leads : $"https://{leads}", UriKind.Absolute, out var link) && link.Scheme is "http" or "https" or "mailto" or "tel")
            Model.Files.Open(link.AbsoluteUri);
        else App.Main.Say("DeskLink opens only web and mail links from a note.");
    }

    /// <summary>In a narrow window every tool stays in reach and the words around them go.</summary>
    void Fit(object sender, SizeChangedEventArgs e)
    {
        narrow = e.NewSize.Width < 700;
        Count.Visibility = Show.Unless(narrow);
        ToolRow.Spacing = narrow ? 0 : 2;
        foreach (var tool in ToolRow.Children.OfType<Microsoft.UI.Xaml.Controls.Primitives.ButtonBase>().Where(tool => tool != Heading)) tool.Width = narrow ? 32 : 36;
        if (note is not null) BellWords.Visibility = Show.If(note.Reminder is not null && !narrow);
    }

    bool narrow;

    // ── Files ───────────────────────────────────────────────────────────────

    async void PickFiles(object sender, RoutedEventArgs e)
    {
        if (note?.Id is not { } to) return;
        var picker = new FileOpenPicker(App.Main.AppWindow.Id) { CommitButtonText = "Add", SuggestedStartLocation = PickerLocationId.DocumentsLibrary };
        await Attach(to, (await picker.PickMultipleFilesAsync()).Select(file => file.Path).ToList());
    }

    void Over(object sender, DragEventArgs e)
    {
        e.Handled = true;
        if (note is not { Trash: null } || !Model.Files.Holds(e)) return;
        e.AcceptedOperation = DataPackageOperation.Copy;
        e.DragUIOverride.Caption = "Add to this note";
    }

    async void Dropped(object sender, DragEventArgs e)
    {
        e.Handled = true;
        if (note is not { Trash: null, Id: var to } || !Model.Files.Holds(e)) return;
        Text.Land(e);
        await Attach(to, Only(await Model.Files.Items(e)));
    }

    /// <summary>A title takes words; a file or a picture goes with the note.</summary>
    void TitlePasted(object sender, TextControlPasteEventArgs e)
    {
        if (Called.IsReadOnly || Pasteboard.Read() is not { } data || data.Contains(StandardDataFormats.Text)) return;
        e.Handled = true;
        Paste(data);
    }

    /// <summary>A click on the empty paper goes on writing at the end.</summary>
    void Beside(object sender, TappedRoutedEventArgs e)
    {
        if (e.OriginalSource != sender) return;
        Text.Select(Text.Text.Length, Text.Text.Length);
        Text.Focus(FocusState.Pointer);
    }

    async void Paste(DataPackageView data)
    {
        if (note?.Id is not { } to) return;
        try
        {
            if (data.Contains(StandardDataFormats.StorageItems)) await Attach(to, Only(await Model.Files.Items(data)));
            else if (data.Contains(StandardDataFormats.Bitmap)) await Attach(to, [await Photos.FromClipboard(data)], temporary: true);
        }
        catch (Exception e) { Log.Write($"Pasting failed: {e.Message}"); App.Main.Say("Windows did not hand over what was copied. Copy it again."); }
    }

    /// <summary>The files among them; a note takes no folders, which is said.</summary>
    static List<string> Only(IReadOnlyList<IStorageItem> items)
    {
        if (items.FirstOrDefault(item => item is StorageFolder) is { } folder)
            App.Main.Say($"\u201C{folder.Name}\u201D is a folder. Compress it to a ZIP file and add that.");
        return [.. items.OfType<StorageFile>().Select(file => file.Path)];
    }

    /// <summary>A virus scanner may hold it for a moment: it is left in the temporary folder then, and the rest goes on.</summary>
    static void Forget(string path)
    {
        try { File.Delete(path); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { Log.Write($"A temporary file stays: {e.Message}"); }
    }

    /// <summary>Puts files with the note they were chosen for, which may be closed by now.</summary>
    async Task Attach(string id, List<string> paths, bool temporary = false)
    {
        if (paths.Count == 0 || (note?.Id == id && !Save())) return;
        var (lines, full) = (new JsonArray(), false);
        if (note?.Id == id) SavedLine.Text = "Adding…";
        foreach (var path in paths)
        {
            var ready = await Photos.Lighter(path);
            try
            {
                var name = ready == path ? Path.GetFileName(path) : Path.ChangeExtension(Path.GetFileName(path), Path.GetExtension(ready));
                var added = await Task.Run(() => Desk.Call("note_do", new JsonObject { ["attach"] = new JsonArray(id, ready, name) }));
                lines.Add(added!["line"]!.DeepClone());
                full |= (bool)added["filling_up"]!;
            }
            catch (EngineException problem) { App.Main.Say($"{Path.GetFileName(path)}: {problem.Message}"); }
            finally
            {
                if (ready != path) Forget(ready);
                if (temporary) Forget(path);
            }
        }
        // Another note may be open by now; the files are with the first one, which shows them at its end.
        if (note?.Id != id) return;
        if (lines.Count > 0) Text.Do(new JsonObject { ["files"] = lines });
        Save();
        Again();
        if (full) App.Main.Say("The space for files in notes is filling up. Remove some you no longer need.");
    }

    // ── Find ────────────────────────────────────────────────────────────────

    void OpenFind()
    {
        FindBar.Visibility = Visibility.Visible;
        Find.Focus(FocusState.Programmatic);
        Find.SelectAll();
    }

    void CloseFind(object sender, RoutedEventArgs e)
    {
        if (FindBar.Visibility == Visibility.Collapsed) return;
        FindBar.Visibility = Visibility.Collapsed;
        Text.Focus(FocusState.Programmatic);
    }

    void FindTyped(object sender, TextChangedEventArgs e) => Seek(0, true);
    void FindNext(object sender, RoutedEventArgs e) => Seek(Text.Selection.To, true);
    void FindBefore(object sender, RoutedEventArgs e) => Seek(Text.Selection.From, false);

    void FindKey(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Escape) CloseFind(sender, e);
        else if (e.Key == VirtualKey.Enter)
        {
            if (InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Shift).HasFlag(CoreVirtualKeyStates.Down)) FindBefore(sender, e);
            else FindNext(sender, e);
        }
        else return;
        e.Handled = true;
    }

    /// <summary>Selects the next place the words are at, round the end if need be.</summary>
    void Seek(int from, bool forward)
    {
        var places = new List<int>();
        if (Find.Text.Length > 0)
            for (var at = Text.Text.IndexOf(Find.Text, StringComparison.CurrentCultureIgnoreCase); at >= 0; at = Text.Text.IndexOf(Find.Text, at + 1, StringComparison.CurrentCultureIgnoreCase)) places.Add(at);
        if (places.Count == 0) { Found.Text = Find.Text.Length > 0 ? "None" : ""; return; }
        var pick = forward ? places.FindIndex(at => at >= from) : places.FindLastIndex(at => at < from);
        if (pick < 0) pick = forward ? 0 : places.Count - 1;
        Found.Text = $"{pick + 1} of {places.Count}";
        Text.Select(places[pick], places[pick] + Find.Text.Length);
    }
}
