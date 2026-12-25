using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Pages;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views;

/// <summary>
/// Tells of a newer DeskLink and how to get it; it gets nothing itself. Closed in any way but Skip, it comes back
/// tomorrow. A needed one has no Skip and no later, and is there again the next time the window opens.
/// </summary>
public sealed partial class UpdateDialog : ContentDialog
{
    readonly Offer offer;
    bool skipped, guiding;

    UpdateDialog(Offer offer)
    {
        this.offer = offer;
        InitializeComponent();
        Title = offer.Title;
        Number.Text = offer.Version;
        (Body.Text, Body.Visibility) = (offer.Body ?? "", Show.IfAny(offer.Body));
        (From.Text, To.Text, Step.Visibility) = (offer.From, offer.To, Show.Unless(offer.Required));
        AutomationProperties.SetName(Step, offer.Spoken);
        (News.ItemsSource, News.Visibility) = (offer.Notes, Show.If(offer.Notes.Length > 0 && !offer.Required));
        Installed.Text = offer.InstalledWith;
        PrimaryButtonText = offer.How;
        if (!offer.Required) (SecondaryButtonText, CloseButtonText) = (offer.Skip, offer.Later);

        (Run.Text, Run.Visibility) = (offer.Run ?? "", Show.IfAny(offer.Run));
        (Command.Text, CommandBox.Visibility) = (offer.Command ?? "", Show.IfAny(offer.Command));
        (CommandNote.Text, CommandNote.Visibility) = (offer.CommandNote ?? "", Show.IfAny(offer.CommandNote));
        (Words.Text, Words.Visibility) = (offer.Text ?? "", Show.IfAny(offer.Text));
        (Lag.Text, Lag.Visibility) = (offer.Lag ?? "", Show.IfAny(offer.Lag));
        (Promise.Text, CopyIt.Content) = (offer.Promise, offer.Copy);
    }

    /// <summary>Shows it. One that nobody asked for is left out while the person is in the middle of something else.</summary>
    public static async void Bring(Offer offer)
    {
        if (!offer.Asked && (Dialogs.Busy || App.Main.Shown is WelcomePage or PairPage)) return;
        var dialog = new UpdateDialog(offer) { XamlRoot = await App.Main.Ready() };
        await Dialogs.Show(dialog);
        if (!offer.Required) Desk.Call("update", new JsonArray(dialog.skipped ? "skip" : "later", offer.Version));
    }

    /// <summary>First how to update, then out.</summary>
    void Primary(ContentDialog sender, ContentDialogButtonClickEventArgs press)
    {
        if (guiding) return;
        press.Cancel = guiding = true;
        Banner.Visibility = News.Visibility = Visibility.Collapsed;
        Guide.Visibility = Visibility.Visible;
        (PrimaryButtonText, SecondaryButtonText, CloseButtonText) = (offer.Done, offer.PageButton, "");
        if (offer.Command is not null) CopyIt.Focus(FocusState.Programmatic);
    }

    /// <summary>Skips this one; once it says how to update, opens the page to download it from.</summary>
    async void Second(ContentDialog sender, ContentDialogButtonClickEventArgs press)
    {
        if (!guiding) { skipped = true; return; }
        press.Cancel = true;
        if (!await Windows.System.Launcher.LaunchUriAsync(new(offer.Page))) (Lag.Text, Lag.Visibility) = ($"Could not open the page. It is {offer.Page}", Visibility.Visible);
    }

    void Copy(object sender, RoutedEventArgs e)
    {
        After.Copy(Command.Text);
        CopyIt.Content = offer.Copied;
    }
}
