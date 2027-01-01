using DeskLink.Shell;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Windows.AppLifecycle;

namespace DeskLink;

/// <summary>DeskLink's life: it starts once, stays by the clock when its window is closed, and ends when it is quit.</summary>
public partial class App : Application
{
    [System.Runtime.InteropServices.LibraryImport("user32.dll", EntryPoint = "MessageBoxW", StringMarshalling = System.Runtime.InteropServices.StringMarshalling.Utf16)]
    internal static partial int MessageBox(nint window, string words, string title, uint kind);

    readonly AppActivationArguments? by;
    readonly bool hidden;
    static Tray? tray;

    /// <summary>The one main window.</summary>
    public static MainWindow Main { get; private set; } = null!;

    public App(AppActivationArguments? by, bool hidden)
    {
        (this.by, this.hidden) = (by, hidden);
#if DEBUG
        // An exception inside a XAML callback ends the process without ever being "unhandled": it is seen here only.
        AppDomain.CurrentDomain.FirstChanceException += (_, e) => Log.Write($"Thrown: {e.Exception} {string.Join(" | ", e.Exception.Data.Values.Cast<object>())}");
        // "XAML parsing failed" alone does not say which name is missing.
        DebugSettings.IsXamlResourceReferenceTracingEnabled = true;
        DebugSettings.XamlResourceReferenceFailed += (_, e) => Log.Write(e.Message);
#endif
        InitializeComponent();
        DispatcherShutdownMode = DispatcherShutdownMode.OnExplicitShutdown;
        UnhandledException += (_, e) =>
        {
            // One thing that went wrong is said to the person and is no reason to end: the links and everything else go on.
            // Before there is a window there is nothing to keep, but a program that only vanishes explains nothing.
            if (Main is null)
            {
                Log.Write($"Unhandled: {e.Exception}");
                MessageBox(0, $"DeskLink could not start. Install it again; your devices, notes and settings stay.\n\n{e.Exception.Message}", "DeskLink", 0x10010);
                Environment.Exit(1);
            }
            e.Handled = true;
            Failed(e.Exception);
        };
    }

    /// <summary>Something went wrong that nobody expected: it is written down and said.</summary>
    internal static void Failed(Exception problem)
    {
        Log.Write($"Unhandled: {problem}");
        // What goes wrong in here comes here again, without end: as DeskLink ends there is no window to say it in.
        try { Main.Say(problem is Engine.EngineException ? problem.Message : "That did not work. Try it again; if it keeps happening, restart DeskLink.", InfoBarSeverity.Error); }
        catch (Exception also) { Log.Write($"Not said: {also.Message}"); }
    }

    /// <summary>Ends when the engine answers, or when it has said why it does not.</summary>
    static Task begun = Task.CompletedTask;

    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        var window = DispatcherQueue.GetForCurrentThread();
        Toasts.Start();
        Theme.Look.Start(window);
        Main = new MainWindow();
        TestDoor.OpenIfAsked();
        // Windows may refuse these while it is still signing in: DeskLink connects without them.
        Try(() => tray = new Tray());
        Try(() => Taskbar.Follow(Main));
        Try(() => MediaKeys.Follow(Main));
        if (!hidden) Main.Raise();
        // After the window is up: the first look at the paired devices then finds somebody to tell.
        await (begun = Engine.Desk.Start(window));
        Main.Begin();
        // It has said why, to stay: whatever is asked of it now would only put other words over that.
        if (!Engine.Desk.Running) return;
        Engine.Desk.Seen(Main.AppWindow.IsVisible);
        Toasts.Started(by);
        Asked(by);
        _ = Task.Run(ClearOldFiles);
        _ = Task.Run(Model.Files.ClearHanded);
    }

    static void Try(Action part)
    {
        try { part(); }
        catch (Exception problem) { Log.Write($"Left out at the start: {problem}"); }
    }

    /// <summary>What an update could only rename, because an open terminal still ran from it (DeskLink.iss, Discard).</summary>
    static void ClearOldFiles()
    {
        foreach (var old in Directory.EnumerateFiles(AppContext.BaseDirectory, "*.old"))
        {
            // Still in use: at another start.
            try { File.Delete(old); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
    }

    /// <summary>Started once more while it runs: from the Start menu, or by a press on a notification.</summary>
    public static async void Again(AppActivationArguments by)
    {
        await begun;
        if (!Engine.Desk.Running) Main.Raise();
        else if (by.Kind == ExtendedActivationKind.AppNotification) Toasts.Started(by);
        else if (!Asked(by)) Main.Raise();
    }

    /// <summary>Files chosen under "Send to" in a right-click menu come as another start: they go, and no window opens.</summary>
    static bool Asked(AppActivationArguments? by) =>
        by is { Kind: ExtendedActivationKind.Launch, Data: Windows.ApplicationModel.Activation.ILaunchActivatedEventArgs { Arguments: { Length: > 0 } line } }
        && ((bool?)Engine.Desk.Call("started_with", line) == true || Taskbar.Chosen(line));

    /// <summary>Puts everything back and ends. The shared terminals live on in their own process.</summary>
    /// <remarks>An open note that cannot be saved keeps it running, unless it <paramref name="must"/> end.</remarks>
    public static void Quit(bool must = false)
    {
        if (must) KeepNote();
        else if (Main.Shown is Pages.NotesPage notes && !notes.Save())
        {
            Main.Raise();
            Main.Say($"DeskLink did not quit, so the open note is not lost. {Model.NoteDoing.Problem.TrimEnd('.')}. Go to another page and its text is copied.", InfoBarSeverity.Warning, stays: true);
            return;
        }
        // A start from here on is a new DeskLink: this one would swallow it while it closes.
        AppInstance.GetCurrent().UnregisterKey();
        tray?.Dispose();
        MediaKeys.Stop();
        Toasts.Stop();
        // What was copied here can still be pasted.
        Pasteboard.Keep();
        Main.KeepPlace();
        Main.AppWindow.Hide();
        Engine.Desk.Stop();
        Current.Exit();
    }

    /// <summary>There is no time left to ask: an open note is saved, or else its words go to the clipboard.</summary>
    public static void KeepNote()
    {
        if (Main.Shown is Pages.NotesPage notes && !notes.Save()) notes.Rescue();
    }
}
