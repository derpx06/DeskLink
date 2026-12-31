using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;

namespace DeskLink.Shell;

static partial class Front
{
    /// <summary>Shows a window over the others and gives it the keyboard. Only after something the person pressed.</summary>
    public static void Bring(Window window)
    {
        // Windows lets only the program that was last used come to the front, else it blinks in the taskbar: a mouse move
        // by nothing counts as use.
        var nothing = new Input();
        if (SendInput(1, ref nothing, Unsafe.SizeOf<Input>()) == 0) Log.Write($"Coming to the front was not prepared: error {Marshal.GetLastPInvokeError()}");
        window.Activate();
        // Windows 11 24H2, until an update repaired it, refuses this to every program after a press on a notification. On top
        // of the others it can still be, without the keyboard.
        if (SetForegroundWindow(WinRT.Interop.WindowNative.GetWindowHandle(window)) == 0
            && window.AppWindow.Presenter is Microsoft.UI.Windowing.OverlappedPresenter { IsAlwaysOnTop: false } place)
        {
            place.IsAlwaysOnTop = true;
            place.IsAlwaysOnTop = false;
        }
    }

    /// <summary>INPUT. Its MOUSEINPUT is a structure of its own: the pointer in it says where it starts.</summary>
    [StructLayout(LayoutKind.Sequential)]
    struct Input { public uint Type; public Mouse Move; }
    [StructLayout(LayoutKind.Sequential)]
    struct Mouse { public int X, Y; public uint Data, Flags, Time; public nint Extra; }

    [LibraryImport("user32.dll", SetLastError = true)]
    private static partial uint SendInput(uint count, ref Input input, int size);
    [LibraryImport("user32.dll")]
    private static partial int SetForegroundWindow(nint window);
}
