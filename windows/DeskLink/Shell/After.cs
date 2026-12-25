using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using Windows.ApplicationModel.DataTransfer;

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

    /// <summary>Asks the engine for something and does what is left.</summary>
    public static void Do(string call, JsonNode? with)
    {
        try { Do(Desk.Call(call, with)); }
        catch (Exception reason) when (reason is EngineException or DllNotFoundException) { App.Main.Say(reason.Message); }
    }

    public static void Copy(string words)
    {
        var data = new DataPackage();
        data.SetText(words);
        Clipboard.SetContent(data);
    }

    static void Do(JsonNode? left)
    {
        if (left is not JsonObject done) return;
        if ((string?)done["device"] is { } device) Desk.Choose(device);
        if ((string?)done["copy"] is { } words) Copy(words);
        if (done["ask"] is { } ask) Dialogs.Bring(ask.Deserialize(Wire.Default.Question)!);
        // A section of the settings, by its number, or the files.
        var section = done["show"] is JsonObject place ? place["Settings"]?.ToString() : null;
        var page = (string?)done["page"] ?? (section is not null ? "settings" : done["show"] is not null ? "files" : null);
        if (page is not null) App.Main.Open(page, section ?? (string?)done["thing"]);
        if (page is not null || done["window"] is not null) App.Main.Raise();
        if ((string?)done["open"] is { } file) Files.Open(file);
        if ((string?)done["reveal"] is { } shown) Files.ShowInFolder(shown);
        if (done["tell"] is { } tell) Toasts.Take(tell);
        if ((string?)done["say"] is { } said) App.Main.Say(said);
    }
}
