using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views.Notes;

/// <summary>What was copied here and on the device, to copy again, and the switch that shares it.</summary>
public sealed partial class ClipsList : UserControl
{
    readonly System.Collections.ObjectModel.ObservableCollection<ClipEntry> rows = [];
    (string?, string?, bool) mark;
    Clips? now;
    bool drawing;

    public ClipsList()
    {
        InitializeComponent();
        Rows.ItemsSource = rows;
        TestDoor.Verbs["show_clips"] = with => { Draw(System.Text.Json.JsonSerializer.Deserialize(with, Wire.Default.Clips)!); return null; };
    }

    /// <summary>The times in the rows ("5 min ago") are made anew with every look that finds something new.</summary>
    public void Look()
    {
        var latest = (Desk.State.ClipsMark, Desk.Current?.Id, Desk.Current?.Blocker("clipboard") is null);
        if (Desk.Pretending || latest == mark) return;
        mark = latest;
        Draw(Desk.Ask<Clips>("clips", Desk.Current?.Id ?? "")!);
    }

    void Draw(Clips clips)
    {
        now = clips;
        drawing = true;
        Shared.IsOn = clips.On;
        drawing = false;
        About.Text = clips.About;
        Trouble.IsOpen = clips.Unchecked is not null || clips.Step is not null;
        (Trouble.Title, Trouble.Message) = clips.Step is { } step ? (step.Title, step.Detail) : ("", clips.Unchecked ?? "");
        Mend.Content = clips.Step?.Button ?? "";
        Mend.Visibility = Show.IfAny(clips.Step?.Button);
        rows.Follow(clips.Items, one => one.Text, (key, one) => new(key, one));
        Card.Visibility = Show.If(clips.Items.Length > 0);
        Empty.Visibility = Show.If(clips.Items.Length == 0);
        Empty.Say(clips.None.Title, clips.None.Words);
    }

    void Switch(object sender, RoutedEventArgs e)
    {
        if (drawing || Desk.Current is not { } device) return;
        Desk.Send("SetPeerPref", device.Id, "Clipboard", Shared.IsOn);
        mark = default;
    }

    void Fix(object sender, RoutedEventArgs e)
    {
        if (now?.Step is { } step) Explain.Fix(step, Desk.Current?.Id);
    }

    void Copy(object sender, RoutedEventArgs e) => NoteDoing.Copy((string)((FrameworkElement)sender).Tag);
    void Keep(object sender, RoutedEventArgs e) => SnippetsList.Add((string)((FrameworkElement)sender).Tag);
}
