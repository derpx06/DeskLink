using DeskLink.Shell;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace DeskLink;

static partial class Program
{
    [System.Runtime.InteropServices.LibraryImport("shell32.dll", StringMarshalling = System.Runtime.InteropServices.StringMarshalling.Utf16)]
    private static partial int SetCurrentProcessExplicitAppUserModelID(string name);

    [STAThread]
    static void Main(string[] args)
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();
        // The taskbar, notifications and the media controls know the app by this name; the Start menu's entry has it too.
        SetCurrentProcessExplicitAppUserModelID("DeskLink.DeskLink");
        if (args.Contains("--uninstall")) { Microsoft.Windows.AppNotifications.AppNotificationManager.Default.UnregisterAll(); return; }
        // Started from a menu in a folder, it would hold on to that folder: nobody could delete it or eject its disk.
        Environment.CurrentDirectory = AppContext.BaseDirectory;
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
            // Started with Windows, or for files from a right-click menu: only the icon by the clock.
            _ = new App(by, hidden: args.Contains("--background") || args.Contains("--send-files"));
        });
    }
}
