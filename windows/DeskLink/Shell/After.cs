using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Views;
using DeskLink.Views.Settings;

namespace DeskLink.Shell;

/// <summary>What the engine leaves for the window after something was pressed: a page to show, a file to open, words to say.</summary>
static class After
{
    /// <summary>Presses a message's button, or the message itself, and does what is left. A reason it cannot be done is said.</summary>
    public static void Press(Deed deed, string? typed = null)
    {
        var pressed = JsonSerializer.SerializeToNode(deed, Wire.Default.Deed)!;
        pressed["typed"] = typed;
        Do("press", pressed);
    }

    /// <summary>Asks the engine for something and does what is left. False: it could not, and that has been said.</summary>
    public static bool Do(string call, JsonNode? with)
    {
        try { Do(Desk.Call(call, with)); return true; }
        catch (Exception reason) when (reason is EngineException or DllNotFoundException) { App.Main.Say(reason.Message); return false; }
    }

    /// <summary>False: it could not, and that has been said.</summary>
    public static bool Copy(string words) => Pasteboard.Put(words);

    static void Do(JsonNode? left)
    {
        if (left is not JsonObject done) return;
        // First: a page, the settings too, opens about the device the window is about. An empty one is none.
        if ((string?)done["device"] is { Length: > 0 } device) Desk.Choose(device);
        var copied = (string?)done["copy"] is not { } words || Copy(words);
        if (done["ask"] is { } ask) Dialogs.Bring(ask.Deserialize(Wire.Default.Question)!);
        // A section of the settings, by its number, or the files.
        var section = done["show"] is JsonObject place ? place["Settings"]?.ToString() : null;
        var page = (string?)done["page"] ?? (section is not null ? "settings" : done["show"] is not null ? "files" : null);
        if (page is not null) App.Main.Open(page, section ?? (string?)done["thing"]);
        if (page is not null || done["window"] is not null) App.Main.Raise();
        if ((string?)done["open"] is { } file) Files.Open(file);
        if ((string?)done["reveal"] is { } shown) Files.ShowInFolder(shown);
        if (done["tell"] is { } tell) Toasts.Take(tell);
        if (copied && (string?)done["say"] is { } said) App.Main.Say(said);
        if (done["need"] is { } need) Say(need.Deserialize(Wire.Default.Need)!);
        if ((string?)done["screen"] is { } screen) ScreenWindow.Open(screen);
        if ((string?)done["dialog"] is { } dialog) Open(dialog);
    }

    static async void Say(Need need)
    {
        var device = Desk.Current?.Id;
        await Explain.Show(await App.Main.Ready(), need, device);
    }

    /// <summary>One of the app's dialogs by its name, about the device the window is about.</summary>
    public static async void Open(string dialog)
    {
        var about = Desk.Current;
        var root = await App.Main.Ready();
        switch (dialog)
        {
            case "pair": App.Main.OpenPairing(); break;
            case "history": await HistoryDialog.Open(root, about); break;
            case "guide": await GuideDialog.Open(root); break;
            case "about": await AboutDialog.Open(root); break;
            case "shortcuts": await ShortcutsDialog.Open(root); break;
            case "screen" when about is { } device: ScreenWindow.Open(device.Id); break;
            case "files" when about is { } device: await Files.Choose(device); break;
            case "link" when about is { } device: await LinkDialog.Open(root, device); break;
        }
    }
}
