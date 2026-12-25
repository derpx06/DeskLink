using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Theme;
using Microsoft.UI.Xaml;

namespace DeskLink.Model;

/// <summary>The folder that is the same on both devices (docs/ENGINE-API.md). <c>Is</c>: "off", "asked", "waiting" or "on".</summary>
public sealed record Bucket(
    string Is, string Title, string Words, string? Folder, int Items, double Part, string? Size, bool Failed, long Limit, long[]? Limits,
    string[]? NotSynced, BucketProblem? Problem, Conflict[]? Conflicts)
{
    /// <summary>Asks the engine for something; a refusal is said.</summary>
    public static void Do(string device, JsonNode what)
    {
        try { Desk.Call("bucket", new JsonArray(device, what)); Desk.Call("look"); }
        catch (EngineException e) { App.Main.Say(e.Message); }
    }
}

public sealed record BucketProblem(string Title, string Detail, string? Fix, Question? Sure);

/// <summary>What is asked before something that cannot be taken back lightly.</summary>
public sealed record Question(string Title, string Words, string Yes, string? No = null, string? Id = null, Deed? Deed = null, Deed? Refusal = null);

/// <summary>A file changed on both sides: a choice is needed. <c>Device</c> is put in by the card: the choice is for that one, whatever is on show by then.</summary>
public sealed record Conflict(string Path, string Copy, bool ForGood, string Device = "")
{
    public Visibility ForGoodShown => Show.If(ForGood);
}
