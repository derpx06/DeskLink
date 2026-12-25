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
            // What the engine could not do is said to the person and is no reason to end.
            if (e.Exception is not Engine.EngineException) return;
            e.Handled = true;
            Main.Say(e.Exception.Message);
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
