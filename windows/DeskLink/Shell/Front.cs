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
        SendInput(1, ref nothing, Unsafe.SizeOf<Input>());
        window.Activate();
        SetForegroundWindow(WinRT.Interop.WindowNative.GetWindowHandle(window));
    }

    /// <summary>INPUT with its MOUSEINPUT.</summary>
    [StructLayout(LayoutKind.Sequential)]
    struct Input { public uint Type; public int X, Y; public uint Data, Flags, Time; public nint Extra; }

    [LibraryImport("user32.dll")]
    private static partial uint SendInput(uint count, ref Input input, int size);
    [LibraryImport("user32.dll")]
    private static partial int SetForegroundWindow(nint window);
}
