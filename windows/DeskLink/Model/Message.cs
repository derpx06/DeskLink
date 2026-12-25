using System.Text.Json.Nodes;

namespace DeskLink.Model;

/// <summary>Something DeskLink says outside its window (the engine's <c>present::messages</c>).</summary>
public sealed record Message(
    string Id, string Title, string Body, string Weight, JsonNode Icon, MessageButton[] Buttons, Deed? Click, Deed? Answer)
{
    /// <summary>The icon of an app on the device, by its hash.</summary>
    public string? AppIcon => (Icon as JsonObject)?["app"]?.GetValue<string>();
    public bool IsCall => Icon is JsonValue icon && icon.GetValue<string>() == "call";
}

/// <summary>What a press does: a name the engine knows, and what it is about.</summary>
public sealed record Deed(string Action, JsonNode[] Args);

public sealed record MessageButton(string Label, string Action, JsonNode[] Args)
{
    public Deed Deed => new(Action, Args);
}
