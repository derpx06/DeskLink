using DeskLink.Engine;
using DeskLink.Model;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace DeskLink.Shell;

/// <summary>Every dialog of the app goes through here: Windows allows one at a time in a window and throws at a second.</summary>
static class Dialogs
{
    /// <summary>One for each window: a dialog left open in the closed main window must not hold up the panel by the clock.</summary>
    static readonly Dictionary<XamlRoot, SemaphoreSlim> locks = [];
    static readonly HashSet<string> asked = [];

    /// <summary>One is open now.</summary>
    public static bool Busy => locks.Values.Any(one => one.CurrentCount == 0);

    /// <summary>Shows it when the ones before are answered; not at all if by then <paramref name="still"/> says it is over.</summary>
    public static async Task<ContentDialogResult> Show(ContentDialog dialog, Func<bool>? still = null)
    {
        if (!locks.TryGetValue(dialog.XamlRoot, out var one)) locks[dialog.XamlRoot] = one = new(1);
        await one.WaitAsync();
        try
        {
            // It is over the window, not in it: it does not go with the window's look by itself.
            if (dialog.XamlRoot.Content is FrameworkElement under) dialog.RequestedTheme = under.ActualTheme;
            return still?.Invoke() == false ? ContentDialogResult.None : await dialog.ShowAsync();
        }
        finally { one.Release(); }
    }

    /// <summary>Asks before something that is not easily taken back; no is the easy answer.</summary>
    public static async Task<bool> Ask(XamlRoot root, Question question) => await Show(new ContentDialog
    {
        XamlRoot = root,
        Title = question.Title,
        Content = new TextBlock { Text = question.Words, TextWrapping = TextWrapping.Wrap },
        PrimaryButtonText = question.Yes,
        CloseButtonText = question.No ?? "Cancel",
        DefaultButton = ContentDialogButton.Close,
    }) == ContentDialogResult.Primary;

    /// <summary>A question a device brought. It waits for an answer, so the window comes up for it.</summary>
    public static async void Bring(Question question)
    {
        if (!asked.Add(question.Id!)) return;
        App.Main.Raise();
        var yes = await Ask(await App.Main.Ready(), question);
        asked.Remove(question.Id!);
        if ((yes ? question.Deed : question.Refusal) is { } deed) After.Press(deed);
    }

    /// <summary>Closes one that is open in a window that goes away: behind it nobody could answer.</summary>
    public static void CloseIn(XamlRoot root)
    {
        foreach (var popup in VisualTreeHelper.GetOpenPopupsForXamlRoot(root))
            if (popup.Child is ContentDialog dialog) dialog.Hide();
    }
}
