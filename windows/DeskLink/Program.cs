using DeskLink.Shell;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace DeskLink;

static partial class Program
{
    [System.Runtime.InteropServices.LibraryImport("shell32.dll", StringMarshalling = System.Runtime.InteropServices.StringMarshalling.Utf16)]
    private static partial int SetCurrentProcessExplicitAppUserModelID(string name);

    /// <summary>For the uninstaller: no notification of DeskLink's stays, nor what Windows would start for one.</summary>
    static void Forget()
    {
        const string classes = @"Software\Classes\";
        var starts = Microsoft.Win32.Registry.GetValue($@"HKEY_CURRENT_USER\{classes}AppUserModelId\DeskLink.DeskLink", "CustomActivator", null) as string;
        Microsoft.Windows.AppNotifications.AppNotificationManager.Default.UnregisterAll();
        // UnregisterAll leaves this one. Never without an id: that would be the entry of every program.
        if (Guid.TryParse(starts, out var id)) Microsoft.Win32.Registry.CurrentUser.DeleteSubKeyTree($@"{classes}CLSID\{id:B}", false);
    }

    [STAThread]
    static void Main(string[] args)
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();
        // The taskbar, notifications and the media controls know the app by this name; the Start menu's entry has it too.
        SetCurrentProcessExplicitAppUserModelID("DeskLink.DeskLink");
        // Only the first word counts: after "--open" comes a pressed link, and a web page wrote that.
        if (args is ["--uninstall", ..]) { Forget(); return; }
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
        // Windows tells copies in different folders apart, so the check above lets a second one through. The name lives until this process ends.
        using var only = new Mutex(false, @"Local\DeskLink.Running");
        bool first;
        // A few seconds, as the copy an update replaces may still be closing. "Abandoned" is one that ended without a goodbye.
        try { first = only.WaitOne(TimeSpan.FromSeconds(5)); } catch (AbandonedMutexException) { first = true; }
        if (!first)
        {
            if (args is not ["--background", ..]) App.MessageBox(0, "DeskLink is already open, from another folder. Look for its icon by the clock.\n\nTo keep only one, uninstall the other in Settings, Apps.", "DeskLink", 0x10040);
            return;
        }
        Application.Start(start =>
        {
            var window = DispatcherQueue.GetForCurrentThread();
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(window));
            running.Activated += (_, again) => window.TryEnqueue(() => App.Again(again));
            // Started with Windows, or for files from a right-click menu: only the icon by the clock.
            _ = new App(by, hidden: args is ["--background" or "--send-files", ..]);
        });
    }
}
