using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace DeskLink.Shell;

/// <summary>Says why something cannot be done, with the one button that mends it.</summary>
static class Explain
{
    public static async Task Show(XamlRoot root, Need need, string? device)
    {
        var dialog = new ContentDialog
        {
            XamlRoot = root,
            Title = need.Title,
            Content = new TextBlock { Text = need.Detail, TextWrapping = TextWrapping.Wrap },
            PrimaryButtonText = need.Button ?? "",
            CloseButtonText = need.Button is null ? "OK" : "Not now",
            DefaultButton = need.Button is null ? ContentDialogButton.Close : ContentDialogButton.Primary,
        };
        if (await dialog.ShowAsync() == ContentDialogResult.Primary) Fix(need, device);
    }

    /// <summary>Asks before something that is not easily taken back; Cancel is the easy answer.</summary>
    public static async Task<bool> Ask(XamlRoot root, Question question) => await new ContentDialog
    {
        XamlRoot = root,
        Title = question.Title,
        Content = new TextBlock { Text = question.Words, TextWrapping = TextWrapping.Wrap },
        PrimaryButtonText = question.Yes,
        CloseButtonText = "Cancel",
        DefaultButton = ContentDialogButton.Close,
    }.ShowAsync() == ContentDialogResult.Primary;

    /// <summary>Presses a need's button.</summary>
    public static void Fix(Need need, string? device)
    {
        if (Desk.Call("fix", new JsonArray(device, need.Id)) is not { } done) return;
        if ((string?)done["copy"] is { } words)
        {
            var data = new DataPackage();
            data.SetText(words);
            Clipboard.SetContent(data);
        }
        if (done["show"] is { } place) App.Main.Open(place.GetValueKind() == System.Text.Json.JsonValueKind.String ? "files" : "settings");
        if ((string?)done["say"] is { } said) App.Main.Say(said);
    }
}
