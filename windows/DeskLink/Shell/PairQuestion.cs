using DeskLink.Engine;
using DeskLink.Model;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Shell;

/// <summary>"Is this the code on the other device?", whenever a pairing needs the person's yes.</summary>
sealed class PairQuestion(Func<XamlRoot?> root)
{
    ContentDialog? open;
    string? asked;

    /// <summary>Call on every change: it opens, updates and closes by what the engine says.</summary>
    public void Look()
    {
        var device = Desk.State.Devices.FirstOrDefault(d => !d.Trusted && d.Status is "PairRequestedByPeer" or "PairRequested" && d.Shown.Code is not null);
        var step = device is null ? null : device.Id + device.Status + device.PairConfirmed;
        if (device is null)
        {
            asked = null;
            open?.Hide();
            return;
        }
        // One question per request; answered with Cancel or Escape it does not come back by itself.
        if (asked == step) return;
        // About another request, which is over: it goes, and `Ask` looks again.
        if (open is not null) { asked = null; open.Hide(); return; }
        if (root() is not { } xaml) return;
        asked = step;
        Ask(xaml, device);
    }

    async void Ask(XamlRoot xaml, Device device)
    {
        var mine = asked;
        var theirs = device.Status == "PairRequestedByPeer";
        // Both sides say the codes match; then this one waits for the other.
        var waiting = device.PairConfirmed;
        open = new ContentDialog
        {
            XamlRoot = xaml,
            Title = $"Pair with {device.Name}?",
            Content = new StackPanel
            {
                Spacing = 16,
                Children =
                {
                    new TextBlock { Text = waiting ? $"Waiting for {device.Name}. Accept the request there." : "Check that this code is also on the device.", TextWrapping = TextWrapping.Wrap },
                    new TextBlock
                    {
                        Text = device.Shown.Code, FontSize = 44, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
                        CharacterSpacing = 60, HorizontalAlignment = HorizontalAlignment.Center, FlowDirection = FlowDirection.LeftToRight,
                    },
                    new TextBlock { Text = "Only pair devices you own.", Style = (Style)Application.Current.Resources["DlSmall"] },
                },
            },
            PrimaryButtonText = waiting ? "" : "Pair",
            CloseButtonText = "Cancel",
            DefaultButton = waiting ? ContentDialogButton.Close : ContentDialogButton.Primary,
        };
        // Read before the button that has the focus: nobody should have to press Pair to hear the code.
        AutomationProperties.SetName(open, $"Pair with {device.Name}? The code is {string.Join(' ', device.Shown.Code!.Where(char.IsLetterOrDigit))}.");
        var answer = await Dialogs.Show(open, still: () => asked == mine);
        open = null;
        // Closed because it is over, not by the person.
        if (asked != mine) { Tell(device, theirs); Look(); return; }
        if (answer == ContentDialogResult.Primary) Desk.Send("AcceptPair", device.Id, device.VerificationKey);
        else Desk.Send("RejectPair", device.Id);
    }

    /// <summary>It ended without a pairing: the other device said no, or nobody answered in time.</summary>
    static void Tell(Device before, bool theirs)
    {
        var now = Desk.State.Devices.FirstOrDefault(d => d.Id == before.Id);
        if (now is { Trusted: true } or { Status: "PairRequested" or "PairRequestedByPeer" }) return;
        App.Main.Say(now?.Shown.Error ?? (theirs ? $"{before.Name} withdrew its request to pair" : $"Not accepted on {before.Name}"));
    }
}
