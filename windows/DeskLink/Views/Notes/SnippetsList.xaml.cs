using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace DeskLink.Views.Notes;

/// <summary>Text kept to paste again, the same on every device.</summary>
public sealed partial class SnippetsList : UserControl
{
    readonly System.Collections.ObjectModel.ObservableCollection<SnippetEntry> rows = [];
    long mark = -1;

    public SnippetsList()
    {
        InitializeComponent();
        Rows.ItemsSource = rows;
        TestDoor.Verbs["show_snippets"] = with => { Draw(System.Text.Json.JsonSerializer.Deserialize(with, Wire.Default.SnippetArray)!); return null; };
    }

    public void Look()
    {
        if (Desk.Pretending || mark == Desk.State.NotesMark) return;
        mark = Desk.State.NotesMark;
        Draw(Desk.Ask<Snippet[]>("snippets")!);
    }

    void Draw(Snippet[] snippets)
    {
        rows.Follow(snippets, one => one.Id, (key, one) => new(key, one));
        Card.Visibility = Show.If(snippets.Length > 0);
        Empty.Visibility = Show.If(snippets.Length == 0);
        Empty.Say("Keep the text you paste often", "An address, a sign-off, a meeting link. Add it above, or pin it from the clipboard history, and it is here and on your other devices.");
    }

    /// <summary>Keeps a text; why not, when it cannot be.</summary>
    public static bool Add(string text)
    {
        try { Desk.Call("add_snippet", text); Desk.Call("look"); }
        catch (EngineException e) { App.Main.Say(e.Message); return false; }
        App.Main.Say("Kept in Snippets");
        return true;
    }

    void Typed(object sender, TextChangedEventArgs e) => AddIt.IsEnabled = New.Text.Trim().Length > 0;

    void AddNew(object sender, RoutedEventArgs e)
    {
        if (New.Text.Trim().Length > 0 && Add(New.Text)) New.Text = "";
    }

    void Pressed(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == Windows.System.VirtualKey.Enter) AddNew(sender, e);
    }

    void Copy(object sender, RoutedEventArgs e) => NoteDoing.Copy((string)((FrameworkElement)sender).Tag);

    void Remove(object sender, RoutedEventArgs e)
    {
        Desk.Call("remove_snippet", (string)((FrameworkElement)sender).Tag);
        Desk.Call("look");
    }
}
