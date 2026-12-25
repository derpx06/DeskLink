using DeskLink.Shell;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace DeskLink;

static class Program
{
    [STAThread]
    static void Main(string[] args)
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();
        // Asked why it was started, Windows ends a program that a press on a notification woke and that takes none yet.
        if (Toasts.Woke(args)) Toasts.Start();
        var by = AppInstance.GetCurrent().GetActivatedEventArgs();
        // One DeskLink per person: another start shows the window of the one that runs. Two would share one identity.
        var running = AppInstance.FindOrRegisterForKey("DeskLink");
        if (!running.IsCurrent)
        {
            // Not on this thread: it is not one that may wait.
            Task.Run(async () => await running.RedirectActivationToAsync(by)).Wait(TimeSpan.FromSeconds(10));
            return;
        }
        Application.Start(start =>
        {
            var window = DispatcherQueue.GetForCurrentThread();
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(window));
            running.Activated += (_, again) => window.TryEnqueue(() => App.Again(again));
            // Started with Windows: only the icon by the clock.
            _ = new App(by, hidden: args.Contains("--background"));
        });
    }
}
