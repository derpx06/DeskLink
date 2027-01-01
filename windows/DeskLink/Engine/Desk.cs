using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Model;
using Microsoft.UI.Dispatching;

namespace DeskLink.Engine;

/// <summary>The engine could not do what was asked; the message is for the person.</summary>
sealed class EngineException(string message) : Exception(message);

/// <summary>The running engine as the screens see it. Everything here is on the window's thread.</summary>
static class Desk
{
    /// <summary>The device a person chose, and the one the window is about without that.</summary>
    static string? chosen, current;
    static bool running;
    static bool stopped;

    /// <summary>For tests: what is shown is made up.</summary>
    public static bool Pretending { get; private set; }
    /// <summary>What there is to show, as last said; replaced whole.</summary>
    public static State State { get; private set; } = State.Empty;
    /// <summary>The state, or the chosen device, is another one now.</summary>
    public static event Action? Changed;
    /// <summary>Something that happened once: its name and what it carries.</summary>
    public static event Action<string, JsonNode?>? Happened;

    public static IEnumerable<Device> Paired => State.Devices.Where(device => device.Trusted);

    /// <summary>The device the window is about.</summary>
    public static Device? Current => Known(chosen) ?? Known(current);

    static Device? Known(string? id) => Paired.FirstOrDefault(device => device.Id == id);

    public static void Choose(string id)
    {
        chosen = id;
        try { File.WriteAllText(Last, id); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { Log.Write($"The chosen device was not written down: {e.Message}"); }
        Tell();
    }

    static readonly HashSet<Action> failing = [];

    /// <summary>One listener that fails keeps no other from the news. It is said once, not at every state, until it works again.</summary>
    static void Tell()
    {
        foreach (var one in Changed?.GetInvocationList() ?? [])
        {
            var listener = (Action)one;
            try { listener(); failing.Remove(listener); }
            catch (Exception e) when (!failing.Add(listener)) { Log.Write($"Again: {e.Message}"); }
            catch (Exception e) { App.Failed(e); }
        }
    }

    static void Tell(string what, JsonNode? value)
    {
        foreach (var one in Happened?.GetInvocationList() ?? [])
        {
            try { ((Action<string, JsonNode?>)one)(what, value); }
            catch (Exception e) { App.Failed(e); }
        }
    }

    /// <summary>Where the last chosen device is kept, as on Linux.</summary>
    static string Last => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "desklink", "last-device");

    /// <summary>Without a choice the window stays with the device it is about for as long as that can be reached: another
    /// that connects meanwhile does not take its place.</summary>
    static void Settle()
    {
        static bool Reached(Device device) => device.Status == "Paired";
        if (Known(current) is { } now && Reached(now)) return;
        current = (Paired.FirstOrDefault(Reached) ?? Known(current) ?? Paired.FirstOrDefault())?.Id ?? current;
    }

    /// <summary>It runs and answers.</summary>
    public static bool Running => running;

    /// <summary>Beside the window: the first time Windows checks every part of it, which can take a minute.</summary>
    public static async Task Start(DispatcherQueue window)
    {
        try { chosen = File.ReadAllText(Last).Trim(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        try
        {
            // It has said why, if it did not start.
            running = await Task.Run(() => Native.Start(bytes => window.TryEnqueue(() => Take(bytes))));
            if (!running) Log.Write("The engine did not start");
        }
        catch (Exception e) when (e is DllNotFoundException or BadImageFormatException or EntryPointNotFoundException or InvalidOperationException)
        {
            Log.Write($"The engine could not be loaded: {e.Message}");
            Tell("error", new JsonObject { ["words"] = "Some of DeskLink's files are missing or damaged. Install DeskLink again to mend it.", ["lasting"] = true });
        }
    }

    /// <summary>What it still says is not shown: the pages, and soon the window, are going.</summary>
    public static void Stop()
    {
        stopped = true;
        try { Native.Stop(); }
        // Never loaded (`Start` has said so): there is nothing to stop, and DeskLink must still end.
        catch (Exception e) when (e is DllNotFoundException or BadImageFormatException or EntryPointNotFoundException) { }
    }

    /// <summary>The window is there to be seen, or it is closed: the engine looks less often then.</summary>
    public static void Seen(bool visible)
    {
        if (running) Call("visible", visible);
    }

    /// <summary>The open window was minimised, or is back. The engine looks less often meanwhile, as when it is closed.</summary>
    public static void Watched(bool watched)
    {
        if (running) Call("watched", watched);
    }

    /// <summary>For tests: from now on only this is shown, not what the engine says.</summary>
    public static void Pretend(JsonNode message)
    {
        Pretending = true;
        Read(JsonSerializer.SerializeToUtf8Bytes(message, Wire.Default.JsonNode));
    }

    static void Take(byte[] bytes)
    {
        if (stopped) return;
        if (!Pretending) Read(bytes);
    }

    static void Read(ReadOnlySpan<byte> bytes)
    {
        if (bytes.StartsWith("{\"state\":"u8))
        {
            try { State = JsonSerializer.Deserialize(bytes[9..^1], Wire.Default.State) ?? State.Empty; }
            catch (JsonException e) { Log.Write($"The state could not be read: {e.Message}"); return; }
            Settle();
            Tell();
        }
        else if (JsonNode.Parse(bytes) is JsonObject message)
        {
            foreach (var (what, value) in message)
            {
                Tell(what, value);
            }
        }
    }

    /// <summary>Asks the engine; throws <see cref="EngineException"/> with its words when it cannot.</summary>
    public static JsonNode? Call(string name, JsonNode? with = null)
    {
        var answer = JsonNode.Parse(Native.Call(new JsonObject { ["call"] = name, ["with"] = with }.ToJsonString()));
        if (answer?["error"]?.GetValue<string>() is { } reason) throw new EngineException(reason);
        return answer?["ok"]?.DeepClone();
    }

    /// <summary>The same for something large that is asked often: read once, not kept.</summary>
    public static T Read<T>(string name, JsonNode? with, Func<JsonElement, T> read)
    {
        using var answer = JsonDocument.Parse(Native.Call(new JsonObject { ["call"] = name, ["with"] = with }.ToJsonString()));
        if (answer.RootElement.TryGetProperty("error", out var reason)) throw new EngineException(reason.GetString() ?? "");
        return read(answer.RootElement.GetProperty("ok"));
    }

    /// <summary>The same, read as <typeparamref name="T"/>.</summary>
    public static T? Ask<T>(string name, JsonNode? with = null) where T : class =>
        Call(name, with)?.Deserialize((System.Text.Json.Serialization.Metadata.JsonTypeInfo<T>)Wire.Default.GetTypeInfo(typeof(T))!);

    /// <summary>One of the engine's commands: <c>Send("SendPing", id)</c>.</summary>
    public static void Send(string command, params JsonNode?[] with) =>
        Call("command", with.Length switch
        {
            0 => JsonValue.Create(command),
            1 => new JsonObject { [command] = with[0] },
            _ => new JsonObject { [command] = new JsonArray(with) },
        });
}
