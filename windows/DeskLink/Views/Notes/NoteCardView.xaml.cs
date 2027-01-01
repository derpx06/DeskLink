using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace DeskLink.Views.Notes;

/// <summary>A note as a card on the board, with everything that can be done to it in its menu.</summary>
public sealed partial class NoteCardView : UserControl
{
    NoteCard card = new("", "", "", "", "", false, false, false, false, "", null, null);

    public NoteCardView()
    {
        InitializeComponent();
        ActualThemeChanged += (_, _) => Paint();
    }

    public NoteCard Card
    {
        get => card;
        set
        {
            card = value ?? card;
            Bindings.Update();
            Paint();
            ShowPhoto();
            AutomationProperties.SetName(Face, string.Join(", ", new[] { card.Title, card.Pinned ? "pinned" : "", card.Reminder?.Words ?? "", card.When }.Where(words => words.Length > 0)));
        }
    }

    /// <summary>A ticked box is a sign here, not a coloured emoji.</summary>
    public string Preview => card.Preview.Replace("\u2611", "\U0001F5F9");

    string? shown;

    async void ShowPhoto()
    {
        if (shown == card.Picture) return;
        shown = card.Picture;
        Photo.Visibility = Visibility.Collapsed;
        if (shown is not { } hash) return;
        try
        {
            var picture = await Photos.OfNote(hash);
            // The card may be another note's by now.
            if (picture is null || shown != hash) return;
            Photo.Background = new ImageBrush { ImageSource = picture, Stretch = Stretch.UniformToFill };
            Photo.Visibility = Visibility.Visible;
        }
        catch (Exception e) { Log.Write($"A card's picture could not be shown: {e.Message}"); }
    }

    void Paint()
    {
        if (card.Cover.Length > 0) Cover.Background = Covers.Of(card.Cover, ActualTheme);
        Chip.Visibility = Show.If(card.Reminder is not null);
        ChipWords.Text = card.Reminder?.Words ?? "";
        Chip.Background = Show.Brush(card.Reminder is { Late: true } ? "DlBadSoftBrush" : "DlAccentSoftBrush", ActualTheme);
    }

    /// <summary>The board this card is on: the menu's doings change it.</summary>
    NotesBoard Board
    {
        get
        {
            DependencyObject up = this;
            while (up is not NotesBoard) up = VisualTreeHelper.GetParent(up);
            return (NotesBoard)up;
        }
    }

    void OpenIt(object sender, RoutedEventArgs e) => Board.Open(card.Id);

    void Pressed(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != Windows.System.VirtualKey.Delete || card.Trashed) return;
        e.Handled = true;
        Do("trash", card.Id);
    }

    /// <summary>False: it could not be done, and that has been said.</summary>
    bool Do(string what, params System.Text.Json.Nodes.JsonNode?[] with)
    {
        var done = NoteDoing.Do(what, with) is not null;
        Board.Look(true);
        return done;
    }

    void FillMenu(object sender, object e)
    {
        Menu.Items.Clear();
        // The note the menu is of: this card may be used for another before something is chosen.
        var card = this.card;
        if (card.Trashed)
        {
            Add("Restore", "\uE7A7", () => Do("restore", card.Id));
            Add("Delete for good…", "\uE74D", () => DeleteForGood(card.Id));
            return;
        }
        Add("Open", "\uE8A7", () => Board.Open(card.Id));
        Add(card.Pinned ? "Unpin" : "Pin", card.Pinned ? "\uE77A" : "\uE718", () => Do("pin", card.Id, !card.Pinned));
        Add(card.Reminder is null ? "Remind me…" : "Change the reminder…", "\uEA8F", () => Remind(card.Id));
        Add("Copy text", "\uE8C8", () =>
        {
            if (Desk.Ask<Note>("note", card.Id) is { } note) NoteDoing.Copy((string)Desk.Call("note_words", new System.Text.Json.Nodes.JsonArray(note.Title, note.Body))!);
        });
        Add("Duplicate", "\uF413", () => Do("duplicate", card.Id));
        var elsewhere = Board.Elsewhere.ToList();
        if (elsewhere.Count > 0)
        {
            var move = new MenuFlyoutSubItem { Text = "Move to", Icon = new FontIcon { Glyph = "\uE8DE" } };
            foreach (var book in elsewhere)
            {
                var item = new MenuFlyoutItem { Text = book.Name };
                item.Click += (_, _) => Do("move", card.Id, book.Id);
                move.Items.Add(item);
            }
            Menu.Items.Add(move);
        }
        Menu.Items.Add(new MenuFlyoutSeparator());
        Add(card.Archived ? "Take out of the archive" : "Archive", "\uE7B8", () => Do("archive", card.Id, !card.Archived));
        Add("Delete", "\uE74D", () => { if (Do("trash", card.Id)) App.Main.Say("Moved to the trash"); });
    }

    void Add(string words, string glyph, Action act)
    {
        var item = new MenuFlyoutItem { Text = words, Icon = new FontIcon { Glyph = glyph } };
        item.Click += (_, _) => act();
        Menu.Items.Add(item);
    }

    async void Remind(string id)
    {
        var board = Board;
        if (await ReminderDialog.Ask(XamlRoot, id)) board.Look(true);
    }

    async void DeleteForGood(string id)
    {
        var board = Board;
        if (!await Dialogs.Ask(XamlRoot, new("Delete this note for good?", "It is deleted on your devices too, and cannot be brought back.", "Delete"))) return;
        NoteDoing.Do("delete_forever", id);
        board.Look(true);
    }
}

/// <summary>The colours a page can have at its top.</summary>
static class Covers
{
    public static readonly string[] Names = ["red", "orange", "yellow", "green", "blue", "purple", "grey"];

    public static Brush? Of(string name, ElementTheme theme) =>
        Names.Contains(name) ? Show.Brush($"DlInk{char.ToUpper(name[0])}{name[1..]}Brush", theme) : null;
}
