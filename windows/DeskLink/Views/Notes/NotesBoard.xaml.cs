using System.Collections.ObjectModel;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;

namespace DeskLink.Views.Notes;

/// <summary>The notes of one notebook as cards, by view, tag and words; and its to-dos and reminders.</summary>
public sealed partial class NotesBoard : UserControl
{
    readonly ObservableCollection<NoteEntry> cards = [];
    readonly ObservableCollection<TaskEntry> todos = [];
    NoteList? list;
    long mark = -1;
    string view = "all", tasks = "open";
    string? tag;

    public NotesBoard()
    {
        InitializeComponent();
        Cards.ItemsSource = cards;
        Theme.Motion.Settles(Cards, cards);
        Tasks.ItemsSource = todos;
        TestDoor.Verbs["show_notes"] = with => { Draw(System.Text.Json.JsonSerializer.Deserialize(with, Wire.Default.NoteList)!); return null; };
    }

    public event Action<string>? Opened;

    bool reading, again;

    /// <summary>
    /// Reads the notes again when they are not as they were, away from this thread: there can be thousands. What is asked for
    /// meanwhile, a letter more in the search, is read once after it, and only the last answer is drawn.
    /// </summary>
    public async void Look(bool always = false)
    {
        if (Desk.Pretending || (!always && mark == Desk.State.NotesMark)) return;
        mark = Desk.State.NotesMark;
        again = true;
        if (reading) return;
        reading = true;
        try
        {
            while (again)
            {
                again = false;
                var asked = new JsonObject { ["view"] = view, ["query"] = Search.Text, ["tag"] = tag, ["tasks"] = tasks };
                var now = await Task.Run(() => Desk.Ask<NoteList>("notes", asked));
                if (!again) Draw(now!);
            }
        }
        catch (EngineException e)
        {
            if (list is not null) { App.Main.Say(e.Message, InfoBarSeverity.Error); return; }
            foreach (var part in Whole.Children) part.Visibility = Show.If(part == Empty);
            Whole.Opacity = 1;
            Empty.Say("The notes could not be read", e.Message, "Try again", () => Look(true));
        }
        finally { reading = false; }
    }

    void Draw(NoteList now)
    {
        list = now;
        Whole.Opacity = 1;
        (view, tag) = (now.View, now.Tag);
        var isNew = !now.Any && Search.Text.Length == 0;
        cards.Follow(now.Cards, card => card.Id, (key, card) => new(key, card));
        todos.Follow(now.Tasks, task => $"{task.Note} {task.Line}", (key, task) => new(key, task));
        if (Reminders.ItemsSource is not NoteReminder[] shown || !shown.SequenceEqual(now.Reminders)) Reminders.ItemsSource = now.Reminders;
        var none = now.Cards.Length + now.Tasks.Length + now.Reminders.Length == 0;
        Cards.Visibility = Show.If(now.Cards.Length > 0);
        ListCard.Visibility = Show.If(now.Tasks.Length + now.Reminders.Length > 0);
        State.Visibility = Show.If(view == "tasks");

        Head.Visibility = Show.Unless(isNew && !now.Elsewhere);
        Which.Visibility = Search.Visibility = Show.Unless(isNew);
        Which.Content = now.Views.First(one => one.Key == view).Title;
        Fill(Views, now.Views.Select(one => (one.Title, one.Key == view, (Action)(() => { view = one.Key; tag = null; Look(true); }))));
        var book = now.Books.FirstOrDefault(one => one.Id == now.Book);
        BookName.Text = book?.Name ?? "This computer";
        AutomationProperties.SetName(Book, $"Notebook: {BookName.Text}");
        Fill(Books, now.Books.Select(one => ($"{one.Name} · {one.Notes}", one.Id == now.Book, (Action)(() => { NoteDoing.Do("book", one.Id); Look(true); }))));
        if (book is { Paired: false })
        {
            var delete = new MenuFlyoutItem { Text = "Delete this notebook…" };
            delete.Click += (_, _) => DeleteBook(book);
            Books.Items.Add(new MenuFlyoutSeparator());
            Books.Items.Add(delete);
        }
        TagRow.Visibility = Show.If(now.Tags.Length > 0);
        if (Tags.ItemsSource is not List<ToggleButton> pills || !pills.Select(pill => (string)pill.Tag).SequenceEqual(now.Tags)) Tags.ItemsSource = now.Tags.Select(Tag).ToList();
        else foreach (var pill in pills) pill.IsChecked = (string)pill.Tag == tag;

        if (view == "trash" && now.Cards.Length > 0)
            Notice("Notes in the trash are deleted for good after 30 days.", "Empty trash", EmptyTrash);
        else if (view != "trash" && now.Copies.Same > 0)
            Notice($"{now.Copies.Same} {(now.Copies.Same == 1 ? "note is a copy that says" : "notes are copies that say")} exactly what another note says.", "Remove copies", RemoveCopies);
        else Strip.Visibility = Visibility.Collapsed;

        Empty.Visibility = Show.If(none);
        if (isNew)
            Empty.Say("A blank page", "Notes you write here appear on your other devices, and the other way round.", "New note", () => { if (NoteDoing.New() is { } id) Opened?.Invoke(id); });
        else if (Search.Text.Length > 0) Empty.Say(now.None.Title, now.None.Words, "Clear search", () => { Search.Text = ""; Search.Focus(FocusState.Programmatic); });
        else Empty.Say(now.None.Title, now.None.Words);
    }

    static void Fill(MenuFlyout menu, IEnumerable<(string Words, bool On, Action Pick)> choices)
    {
        menu.Items.Clear();
        foreach (var (words, on, pick) in choices)
        {
            // A name of its own per menu: the choices of two menus are not one group.
            var item = new RadioMenuFlyoutItem { Text = words, IsChecked = on, GroupName = menu.GetHashCode().ToString() };
            item.Click += (_, _) => pick();
            menu.Items.Add(item);
        }
    }

    new ToggleButton Tag(string name)
    {
        var pill = new ToggleButton { Content = $"#{name}", Tag = name, IsChecked = name == tag, CornerRadius = new(14), Padding = new(12, 3, 12, 4) };
        pill.Click += (_, _) => { tag = tag == name ? null : name; Look(true); };
        return pill;
    }

    Action? notice;

    void Notice(string words, string button, Action press)
    {
        Strip.Visibility = Visibility.Visible;
        (StripWords.Text, StripButton.Content, notice) = (words, button, press);
        StripButton.Click -= PressNotice;
        StripButton.Click += PressNotice;
    }

    void PressNotice(object sender, RoutedEventArgs e) => notice?.Invoke();

    /// <summary>Asks about the notebook on show. By the answer it may be another device's, and that one was not meant.</summary>
    async Task<bool> Sure(Question question)
    {
        var book = list!.Book;
        if (!await Dialogs.Ask(XamlRoot, question)) return false;
        if (Desk.Ask<NoteList>("notes", new JsonObject { ["view"] = view })!.Book == book) return true;
        App.Main.Say("Another notebook is on show now. Nothing was deleted.");
        Look(true);
        return false;
    }

    async void EmptyTrash()
    {
        if (!await Sure(new("Empty the trash?", "These notes are deleted for good, on your devices too.", "Empty trash"))) return;
        NoteDoing.Do("empty_trash");
        Look(true);
    }

    async void RemoveCopies()
    {
        var (same, different) = (list!.Copies.Same, list.Copies.Different);
        var kept = different == 0 ? "" : $" {different} with different text will be kept.";
        if (!await Sure(new("Remove the copies?", $"{same} with the same text as another note will be deleted, here and on your device.{kept}", "Remove"))) return;
        NoteDoing.Do("remove_copies");
        Look(true);
    }

    async void DeleteBook(Notebook book)
    {
        if (!await Dialogs.Ask(XamlRoot, new($"Delete the notes of {book.Name}?", $"{book.Notes} notes are deleted from this computer for good.", "Delete"))) return;
        NoteDoing.Do("delete_book", book.Id);
        Look(true);
    }

    void FitSearch(object sender, SizeChangedEventArgs e) => Search.Width = Math.Clamp(e.NewSize.Width - Choices.ActualWidth - 8, 100, 280);
    void Searched(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args) => Look(true);

    void PickDone(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        tasks = Math.Max(0, sender.Items.IndexOf(sender.SelectedItem)) switch { 1 => "done", 2 => "all", _ => "open" };
        if (IsLoaded) Look(true);
    }

    void Tick(object sender, RoutedEventArgs e)
    {
        var box = (CheckBox)sender;
        var task = (NoteTask)box.Tag;
        if (NoteDoing.Do("tick", task.Note, task.Line) is null) box.IsChecked = task.Done;
        Look(true);
    }

    void OpenFrom(object sender, RoutedEventArgs e) => Opened?.Invoke((string)((FrameworkElement)sender).Tag);

    async void ChangeReminder(object sender, RoutedEventArgs e)
    {
        if (await ReminderDialog.Ask(XamlRoot, (string)((FrameworkElement)sender).Tag)) Look(true);
    }

    internal void Open(string id) => Opened?.Invoke(id);
    internal IEnumerable<Notebook> Elsewhere => list!.Books.Where(book => book.Id != list.Book && book.Paired);
}
