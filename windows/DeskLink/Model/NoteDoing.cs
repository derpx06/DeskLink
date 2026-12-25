using System.Text.Json.Nodes;
using DeskLink.Engine;

namespace DeskLink.Model;

/// <summary>What is done with notes; what cannot be done is said, never silent.</summary>
static class NoteDoing
{
    /// <summary><c>Do("pin", id, true)</c>. The answer, or null when it could not be done.</summary>
    public static JsonNode? Do(string what, params JsonNode?[] with)
    {
        JsonNode? call = with.Length switch
        {
            0 => JsonValue.Create(what),
            1 => new JsonObject { [what] = with[0] },
            _ => new JsonObject { [what] = new JsonArray(with) },
        };
        try { return Desk.Call("note_do", call) ?? true; }
        catch (EngineException e) { App.Main.Say(e.Message); return null; }
    }

    /// <summary>The device whose notebook was last put on show by itself.</summary>
    static string followed = "";

    /// <summary>The window is about another device than the notebook on show. One chosen by hand stays until then.</summary>
    public static bool Strayed => !Desk.Pretending && Desk.Current is { } device && device.Id != followed;

    public static void Follow()
    {
        if (!Strayed) return;
        followed = Desk.Current!.Id;
        Do("book", followed);
    }

    public static string? New(string title = "", string body = "") =>
        (string?)Do("new", new JsonObject { ["title"] = title, ["body"] = body });

    public static void Copy(string words)
    {
        var data = new Windows.ApplicationModel.DataTransfer.DataPackage();
        data.SetText(words);
        Windows.ApplicationModel.DataTransfer.Clipboard.SetContent(data);
        App.Main.Say("Copied");
    }
}
