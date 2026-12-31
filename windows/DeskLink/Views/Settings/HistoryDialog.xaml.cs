using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views.Settings;

/// <summary>What connected to this computer, and what it did, for 30 days.</summary>
public sealed partial class HistoryDialog : ContentDialog
{
    const int Page = 200;

    readonly List<string?> whose = [null];
    int limit = Page;
    JsonObject? asked;

    HistoryDialog(Device? device)
    {
        InitializeComponent();
        Whose.Items.Add("All devices");
        foreach (var one in Desk.Paired)
        {
            whose.Add(one.Id);
            Whose.Items.Add(one.Name);
        }
        Whose.Visibility = Show.If(whose.Count > 1);
        Whose.SelectedIndex = Math.Max(0, whose.IndexOf(device?.Id));
    }

    public static async Task Open(XamlRoot root, Device? device) => await Dialogs.Show(new HistoryDialog(device) { XamlRoot = root });

    void Pick(object sender, SelectionChangedEventArgs e)
    {
        limit = Page;
        Read();
        Scroll.ChangeView(null, 0, null, true);
    }

    void Older(object sender, RoutedEventArgs e)
    {
        limit += Page;
        Read();
    }

    async void Read()
    {
        var with = new JsonObject { ["device"] = whose[Whose.SelectedIndex], ["limit"] = limit };
        asked = with;
        // It reads a file.
        Past past;
        try { past = await Task.Run(() => Desk.Call("connections", with).Deserialize(Wire.Default.Past)!); }
        catch (EngineException e) { if (with != asked) return; Empty.Say("The history could not be read", e.Message); Empty.Visibility = Visibility.Visible; return; }
        // Another choice was made meanwhile: that one is shown.
        if (with != asked) return;
        Days.ItemsSource = past.Days;
        More.Content = $"Show older ({past.Older})";
        More.Visibility = Show.If(past.Older > 0);
        Empty.Say(past.Empty.Title, past.Empty.Words);
        Empty.Visibility = Show.If(past.Days.Length == 0);
    }

    public static string Picture(string what) => what switch
    {
        "connected" => "\uE71B",
        "disconnected" => "\uE8CD",
        "screen-view-started" or "screen-control-started" or "screen-session-ended" => "\uE7F4",
        "terminal-attached" or "terminal-detached" => "\uE756",
        "sessions-ended" => "\uE71A",
        "route" => "\uE774",
        "settings-changed" => "\uE713",
        "unlocked-by-phone" => "\uE785",
        "paired" or "unpaired" => "\uE8EA",
        _ => "\uE7BA",
    };
}
