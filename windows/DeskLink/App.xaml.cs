using DeskLink.Shell;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;

namespace DeskLink;

public partial class App : Application
{
    /// <summary>The one main window.</summary>
    public static MainWindow Main { get; private set; } = null!;

    public App()
    {
#if DEBUG
        // An exception inside a XAML callback ends the process without ever being "unhandled": it is seen here only.
        AppDomain.CurrentDomain.FirstChanceException += (_, e) => Log.Write($"Thrown: {e.Exception}");
#endif
        InitializeComponent();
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
        Main = new MainWindow();
        TestDoor.OpenIfAsked();
        Main.Closed += (_, _) => Engine.Desk.Stop();
        Main.Activate();
        // After the window is up: the first look at the paired devices then finds somebody to tell.
        Engine.Desk.Start(DispatcherQueue.GetForCurrentThread());
    }
}
