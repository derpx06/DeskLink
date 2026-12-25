using System.Text.Json.Nodes;
using DeskLink.Model;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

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
        if (await Dialogs.Show(dialog) == ContentDialogResult.Primary) Fix(need, device);
    }

    /// <summary>Presses a need's button.</summary>
    public static void Fix(Need need, string? device) => After.Do("fix", new JsonArray(device, need.Id));
}
