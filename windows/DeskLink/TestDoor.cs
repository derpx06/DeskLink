using System.IO.Pipes;
using System.Text.Json.Nodes;
using Microsoft.UI.Dispatching;

namespace DeskLink;

/// <summary>
/// Lets a test drive the real app: one JSON line in, one out, over a pipe only this user can open. It exists only when
/// the app is started with DESKLINK_TEST=1.
/// </summary>
static class TestDoor
{
    /// <summary>What the app itself answers, by name; anything else goes to the engine.</summary>
    public static readonly Dictionary<string, Func<JsonNode?, JsonNode?>> Verbs = new()
    {
        // A made-up message from the engine, to see a screen in a state that is hard to bring about.
        ["pretend"] = with => { Engine.Desk.Pretend(with!); return null; },
    };

    public static void OpenIfAsked()
    {
        if (Environment.GetEnvironmentVariable("DESKLINK_TEST") != "1") return;
        var window = DispatcherQueue.GetForCurrentThread();
        _ = Task.Run(async () =>
        {
            while (true)
            {
                try { await Serve(window); }
                // The test went away, or the last pipe is still closing.
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { await Task.Delay(100); }
            }
        });
    }

    static async Task Serve(DispatcherQueue window)
    {
        await using var pipe = new NamedPipeServerStream("DeskLink.Test", PipeDirection.InOut, 1,
            PipeTransmissionMode.Byte, PipeOptions.Asynchronous | PipeOptions.CurrentUserOnly);
        await pipe.WaitForConnectionAsync();
        using var reader = new StreamReader(pipe, leaveOpen: true);
        await using var writer = new StreamWriter(pipe, leaveOpen: true) { AutoFlush = true };
        while (await reader.ReadLineAsync() is { } line)
        {
            var done = new TaskCompletionSource<string>();
            window.TryEnqueue(() => done.SetResult(Answer(line)));
            await writer.WriteLineAsync(await done.Task);
        }
    }

    static string Answer(string line)
    {
        try
        {
            var request = JsonNode.Parse(line)!;
            var name = request["call"]!.GetValue<string>();
            var with = request["with"]?.DeepClone();
            var answer = Verbs.TryGetValue(name, out var verb) ? verb(with) : Engine.Desk.Call(name, with);
            return new JsonObject { ["ok"] = answer }.ToJsonString();
        }
        catch (Exception e)
        {
            return new JsonObject { ["error"] = e.Message }.ToJsonString();
        }
    }
}
