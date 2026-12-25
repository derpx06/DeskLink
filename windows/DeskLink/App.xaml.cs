using DeskLink.Shell;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace DeskLink;

/// <summary>DeskLink's life: it starts once, stays by the clock when its window is closed, and ends when it is quit.</summary>
public partial class App : Application
{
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
        AppDomain.CurrentDomain.FirstChanceException += (_, e) => Log.Write($"Thrown: {e.Exception}");
#endif
        InitializeComponent();
        DispatcherShutdownMode = DispatcherShutdownMode.OnExplicitShutdown;
        UnhandledException += (_, e) =>
        {
            Log.Write($"Unhandled: {e.Exception}");
            // One thing that went wrong is said to the person and is no reason to end: the links and everything else go on.
            // Before there is a window there is nobody to tell and nothing to keep.
            if (Main is null) return;
            e.Handled = true;
            Main.Say(e.Exception is Engine.EngineException ? e.Exception.Message : "That did not work. Try it again; if it keeps happening, restart DeskLink.");
        };
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        var window = DispatcherQueue.GetForCurrentThread();
        Toasts.Start();
        Theme.Look.Start(window);
        Main = new MainWindow();
        TestDoor.OpenIfAsked();
        tray = new Tray();
        Taskbar.Follow(Main);
        MediaKeys.Follow(Main);
        if (!hidden) Main.Raise();
        // After the window is up: the first look at the paired devices then finds somebody to tell.
        Engine.Desk.Start(window);
        Engine.Desk.Seen(!hidden);
        Toasts.Started(by);
        Asked(by);
    }

    /// <summary>Started once more while it runs: from the Start menu, or by a press on a notification.</summary>
    public static void Again(AppActivationArguments by)
    {
        if (by.Kind == ExtendedActivationKind.AppNotification) Toasts.Started(by);
        else if (!Asked(by)) Main.Raise();
    }

    /// <summary>Files chosen under "Send to" in a right-click menu come as another start: they go, and no window opens.</summary>
    static bool Asked(AppActivationArguments? by) =>
        by is { Kind: ExtendedActivationKind.Launch, Data: Windows.ApplicationModel.Activation.ILaunchActivatedEventArgs { Arguments: { Length: > 0 } line } }
        && ((bool?)Engine.Desk.Call("started_with", line) == true || Taskbar.Chosen(line));

    /// <summary>Puts everything back and ends. The shared terminals live on in their own process.</summary>
    public static void Quit()
    {
        tray?.Dispose();
        MediaKeys.Stop();
        Toasts.Stop();
        Main.AppWindow.Hide();
        Engine.Desk.Stop();
        Current.Exit();
    }
}
