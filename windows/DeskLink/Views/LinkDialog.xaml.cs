using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views;

/// <summary>Asks for a link and sends it. What counts as one is the engine's.</summary>
public sealed partial class LinkDialog : ContentDialog
{
    readonly Device to;

    LinkDialog(Device to)
    {
        this.to = to;
        InitializeComponent();
        Look();
    }

    public static async Task Open(XamlRoot root, Device to) => await Dialogs.Show(new LinkDialog(to) { XamlRoot = root });

    void Typed(object sender, TextChangedEventArgs e) => Look();

    void Look()
    {
        var words = Desk.Ask<LinkWords>("link_words", new JsonArray(to.Name, Link.Text))!;
        (Title, Words.Text, Link.PlaceholderText, IsPrimaryButtonEnabled) = (words.Title, words.Words, words.Hint, words.Ready);
        AutomationProperties.SetName(Link, words.Hint);
    }

    void SendIt(ContentDialog sender, ContentDialogButtonClickEventArgs args) => After.Do("send_link", new JsonArray(to.Id, Link.Text));
}
