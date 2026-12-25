using System.Runtime.InteropServices;
using DeskLink.Engine;

namespace DeskLink.Shell;

/// <summary>DeskLink's button in the taskbar: how far the files are, and what its right-click menu starts.</summary>
static class Taskbar
{
    /// <summary>What the menu's commands begin with; the engine writes the menu (`os/windows/jump_list.rs`).</summary>
    const string Begins = "--open ";

    static IBar? bar;
    static nint window;
    static (ulong Done, ulong Total) drawn;
    static string? waiting;

    public static void Follow(MainWindow main)
    {
        window = WinRT.Interop.WindowNative.GetWindowHandle(main);
        try { bar = (IBar)new Bar(); bar.Begin(); }
        catch (COMException reason) { Log.Write($"No progress in the taskbar: {reason.Message}"); bar = null; }
        Desk.Changed += Draw;
    }

    static void Draw()
    {
        if (waiting is { } asked && Desk.State.Phones == "known") { waiting = null; Open(asked); }
        var moving = Desk.State.Transfers.Where(row => row.Total > 0 && !row.Preparing).ToList();
        var now = ((ulong)moving.Sum(row => Math.Min(row.Done, row.Total)), (ulong)moving.Sum(row => row.Total));
        if (now == drawn || bar is null) return;
        drawn = now;
        bar.SetState(window, now.Item2 == 0 ? 0 : moving.All(row => row.Paused) ? 8 : 2);
        if (now.Item2 > 0) bar.SetValue(window, now.Item1, now.Item2);
    }

    /// <summary>One of the menu's commands was chosen, or a telephone link pressed somewhere (DeskLink.iss). Before the paired devices are read, it waits for them.</summary>
    public static bool Chosen(string line)
    {
        // After the program's own name, which has quotes when there is a space in it.
        var asked = line[(line.StartsWith('"') ? line.IndexOf('"', 1) + 1 : Math.Max(0, line.IndexOf(" --")))..].TrimStart();
        if (!asked.StartsWith(Begins)) return false;
        var what = asked[Begins.Length..].Trim().Trim('"');
        App.Main.Raise();
        if (Desk.State.Phones == "known") Open(what);
        else waiting = what;
        return true;
    }

    static void Open(string what)
    {
        // Without a device the window shows how to pair one, and that is the answer.
        if (Desk.Current is null) return;
        if (what == "note") App.Main.Open("notes", Pages.NotesPage.NewNote);
        else if (what.StartsWith("tel:", StringComparison.OrdinalIgnoreCase)) After.Do("dial_link", what);
        else After.Open(what);
    }

    [ComImport, Guid("56FDF344-FD6D-11d0-958A-006097C9A090")]
    class Bar;

    /// <summary>ITaskbarList3, as far as it is used.</summary>
    [ComImport, Guid("EA1AFB91-9E28-4B86-90E9-9E9F8A5EEFAF"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IBar
    {
        void Begin();
        void AddTab(nint window);
        void DeleteTab(nint window);
        void ActivateTab(nint window);
        void SetActiveAlt(nint window);
        void MarkFullscreen(nint window, [MarshalAs(UnmanagedType.Bool)] bool full);
        void SetValue(nint window, ulong done, ulong total);
        void SetState(nint window, int state);
    }
}
