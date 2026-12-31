using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Shell;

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
        catch (EngineException e) { App.Main.Say(Problem = e.Message); return null; }
    }

    /// <summary>Why the last thing that could not be done could not.</summary>
    public static string Problem { get; private set; } = "";

    /// <summary>The device whose notebook was last put on show by itself.</summary>
    static string followed = "";

    /// <summary>Shows the notebook of the device the window is about, when that is another one now. One chosen by hand stays until then.</summary>
    public static void Follow()
    {
        if (Desk.Pretending || Desk.Current is not { } device || device.Id == followed) return;
        followed = device.Id;
        Do("book", followed);
    }

    public static string? New(string title = "", string body = "") =>
        (string?)Do("new", new JsonObject { ["title"] = title, ["body"] = body });

    public static void Copy(string words)
    {
        if (Pasteboard.Put(words)) App.Main.Say("Copied");
    }
}
