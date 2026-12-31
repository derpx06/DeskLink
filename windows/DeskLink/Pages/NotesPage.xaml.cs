using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Pages;

/// <summary>Notes, what was copied, and snippets; an open note takes the whole page.</summary>
public sealed partial class NotesPage : Page, ITakesOne
{
    /// <summary>What to go to, for "a new note".</summary>
    public const string NewNote = "new";

    public NotesPage()
    {
        InitializeComponent();
        Board.Opened += Edit;
        Editor.Closed += Shut;
        Editor.Led += Edit;
        Loaded += (_, _) => { TestDoor.Verbs["tab"] = with => { Tabs.SelectedItem = Tabs.Items[(int)with!]; return null; }; TestDoor.Verbs["open_note"] = with => { Edit(with!.GetValue<string>()); return null; }; Desk.Changed += Draw; Draw(); if (asked is { } thing) Take(thing); asked = null; };
        Unloaded += (_, _) => { Desk.Changed -= Draw; if (!Editor.Save()) Editor.Rescue(); };
    }

    void Draw()
    {
        // Not under an open note: it is in the notebook on show. Closing it catches up.
        if (Editor.Visibility == Visibility.Collapsed) NoteDoing.Follow();
        Board.Look();
        Copied.Look();
        Kept.Look();
        Editor.Look();
    }

    void Turn(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        var tab = sender.Items.IndexOf(sender.SelectedItem);
        Board.Visibility = New.Visibility = Show.If(tab == 0);
        Copied.Visibility = Show.If(tab == 1);
        Kept.Visibility = Show.If(tab == 2);
    }

    void StartNote(object sender, RoutedEventArgs e)
    {
        if (NoteDoing.New() is { } id) Edit(id);
    }

    void NewKey(Microsoft.UI.Xaml.Input.KeyboardAccelerator sender, Microsoft.UI.Xaml.Input.KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        Take(NewNote);
    }

    string? asked;

    protected override void OnNavigatedTo(Microsoft.UI.Xaml.Navigation.NavigationEventArgs e) =>
        // Come back to, it does not start one more.
        asked = e.NavigationMode == Microsoft.UI.Xaml.Navigation.NavigationMode.Back && e.Parameter as string == NewNote ? null : e.Parameter as string;

    /// <summary>Leaves the open note first; one that cannot be saved stays.</summary>
    public void Take(string thing)
    {
        Tabs.SelectedItem = Tabs.Items[0];
        if (!Editor.Save()) return;
        // The other two shelves, by name.
        if (thing is "clipboard" or "snippets") { Editor.Leave(); Tabs.SelectedItem = Tabs.Items[thing == "clipboard" ? 1 : 2]; }
        // Closed first: the new one goes to the notebook of the device the window is about now.
        else if (thing == NewNote) { Editor.Leave(); StartNote(this, new()); }
        else Edit(thing);
    }

    void Edit(string id)
    {
        if (!Editor.Open(id)) return;
        Shelf.Visibility = Visibility.Collapsed;
        Editor.Visibility = Visibility.Visible;
        Editor.Begin();
    }

    void Shut()
    {
        Editor.Visibility = Visibility.Collapsed;
        Shelf.Visibility = Visibility.Visible;
        NoteDoing.Follow();
        Board.Look(always: true);
    }

    /// <summary>Saves the open note; false: it could not, and has said why.</summary>
    internal bool Save() => Editor.Save();

    /// <summary>Its words go to the clipboard.</summary>
    internal void Rescue() => Editor.Rescue();
}
