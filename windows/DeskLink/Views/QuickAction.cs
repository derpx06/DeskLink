using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using Microsoft.UI.Xaml;

namespace DeskLink.Views;

/// <summary>Something done with a device in one click: what it is called, why it cannot run now (then a click says so), what it does.</summary>
public sealed record QuickAction(string Name, string Glyph, string Hint, Need? Blocker, Action Run)
{
    /// <summary>One that cannot run looks quiet but can still be pressed: that tells why, and mends it.</summary>
    public double Strength => Blocker is null ? 1 : .55;
    /// <summary>For a screen reader, the tooltip's words.</summary>
    public string Said => Blocker is null ? Hint : $"{Hint}. {Blocker.Title}";

    public static IEnumerable<QuickAction> For(Device to) =>
    [
        new("Clipboard", "\uE77F", $"Send this computer's clipboard to {to.Name}", to.Blocker("clipboard"), () => Quick(to, new() { ["SendClipboard"] = to.Id })),
        // A computer has no camera to hold up.
        .. to.DeviceType is "desktop" or "laptop" ? (QuickAction[])[] :
            [new("Photo", "\uE722", $"Take a photo with {to.Name} and paste it here", to.Blocker("photo"), () => Desk.Send("Capture", to.Id, "photo", "clipboard"))],
        new("Ring", "\uEA8F", $"Make {to.Name} ring", to.Blocker("ring"), () => Quick(to, new() { ["SendFindPhone"] = to.Id })),
        new("Lock", "\uE72E", $"Lock {to.Name}", to.Blocker("lock"), () => Quick(to, new() { ["SendLockRequest"] = new JsonArray(to.Id, true) })),
    ];

    /// <summary>Home's own: it locks this computer, so it is not one of the small tiles that are easy to press by mistake.</summary>
    public static QuickAction HandOff(Device to) =>
        new("Hand off", "\uE756", $"Lock this computer and carry on in its terminal on {to.Name}", to.Blocker("hand-off"), () => After.Do("hand_off", to.Id));

    /// <summary>With the two that have a place of their own on Home, for where there is only a row of tiles.</summary>
    public static IEnumerable<QuickAction> All(Device to) =>
    [
        new("Send files", "\uE898", $"Send files to {to.Name}", to.Blocker("files"), () => _ = Files.Choose(to)),
        new("Screen", "\uE8EA", $"Show {to.Name}'s screen here", to.Blocker("screen"), () => ScreenWindow.Open(to.Id)),
        .. For(to),
    ];

    /// <summary>Sends it, and says that it is on its way.</summary>
    static void Quick(Device to, JsonObject command) => After.Do("quick", new JsonArray(to.Id, command));

    /// <summary>Whether two lists look the same: drawn again, a list takes the focus and the pointer from a button in use.</summary>
    public static string Mark(IEnumerable<QuickAction> actions) => string.Join("|", actions.Select(action => action.Said));

    public async Task Press(XamlRoot root, string device)
    {
        if (Blocker is { } why) await Explain.Show(root, why, device);
        else Run();
    }
}
