using System.Runtime.InteropServices;
using DeskLink.Engine;
using Microsoft.Win32;
using Windows.Graphics;

namespace DeskLink.Shell;

/// <summary>The icon by the clock: how the link is, the quick panel on a click, a short menu on a right click.</summary>
sealed partial class Tray : IDisposable
{
    const uint Called = 0x8001, Select = 0x400, KeySelect = 0x401, ContextMenu = 0x7B, QueryEnd = 0x11, End = 0x16, SettingChange = 0x1A, DpiChange = 0x2E0;
    const uint Add = 0, Modify = 1, Delete = 2, SetVersion = 4;

    readonly Panel panel = new();
    readonly WindowProcedure listener;
    readonly nint window;
    /// <summary>What the taskbar says to every window when it has started again: icons have to be put there anew.</summary>
    readonly uint taskbarBack = RegisterWindowMessageW("TaskbarCreated");
    nint icon;
    string drawn = "", words = "DeskLink";

    public unsafe Tray()
    {
        listener = Heard;
        fixed (char* name = "DeskLink.Tray")
        {
            var kind = new WindowClass { Size = (uint)sizeof(WindowClass), Procedure = Marshal.GetFunctionPointerForDelegate(listener), Instance = GetModuleHandleW(null), Name = name };
            RegisterClassExW(&kind);
        }
        // An ordinary window that is never shown: one for messages only is not told that the taskbar or Windows ends.
        window = CreateWindowExW(0x80, "DeskLink.Tray", "DeskLink", 0x80000000, 0, 0, 0, 0, 0, 0, GetModuleHandleW(null), 0);
        DarkMenus();
        Desk.Changed += Draw;
        Put(Add);
        Draw();
        TestDoor.Verbs["panel"] = _ => { panel.Toggle(Place()); return null; };
    }

    void Draw()
    {
        var mark = Desk.State.Tray.Mark;
        // The taskbar's own colour, which can differ from the apps'.
        var bar = Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "SystemUsesLightTheme", 0) is 1 ? "light" : "dark";
        var size = GetSystemMetricsForDpi(49, GetDpiForWindow(window));
        var now = $"{mark}-{bar}-{size}";
        if (now == drawn && Desk.State.Tray.Words == words) return;
        words = Desk.State.Tray.Words;
        if (now != drawn)
        {
            var old = icon;
            icon = LoadImageW(0, Path.Combine(AppContext.BaseDirectory, "Assets", "Tray", $"{mark}-{bar}.ico"), 1, size, size, 0x10);
            drawn = now;
            Put(Modify);
            if (old != 0) DestroyIcon(old);
        }
        else Put(Modify);
    }

    unsafe void Put(uint what)
    {
        var data = Data();
        data.Flags = 0x1 | 0x2 | 0x4 | 0x80;
        data.Message = Called;
        data.Icon = icon;
        words.AsSpan(0, Math.Min(words.Length, 127)).CopyTo(new Span<char>(data.Tip, 128));
        // It is gone when the taskbar was not ready at sign-in: put it there then.
        if (!Shell_NotifyIconW(what, &data) && what == Modify) Shell_NotifyIconW(what = Add, &data);
        if (what != Add) return;
        data.Version = 4;
        Shell_NotifyIconW(SetVersion, &data);
    }

    unsafe IconData Data() => new() { Size = (uint)sizeof(IconData), Window = window, Id = 1 };

    /// <summary>Where the icon is on the screen; off every screen when Windows does not say.</summary>
    unsafe RectInt32 Place()
    {
        var which = new IconPlace { Size = (uint)sizeof(IconPlace), Window = window, Id = 1 };
        Rect at;
        return Shell_NotifyIconGetRect(&which, &at) == 0 ? new(at.Left, at.Top, at.Right - at.Left, at.Bottom - at.Top) : new(-32000, -32000, 0, 0);
    }

    nint Heard(nint from, uint what, nint more, nint about)
    {
        try
        {
            if (what == Called)
            {
                switch ((uint)about & 0xFFFF)
                {
                    case Select or KeySelect: panel.Toggle(Place()); break;
                    case ContextMenu: Menu((short)more, (short)(more >> 16)); break;
                }
                return 0;
            }
            if (what == taskbarBack) Put(Add);
            else if (what is SettingChange or DpiChange) Draw();
            else if (what == QueryEnd) return 1;
            // The installer needs the files, or DeskLink is uninstalled.
            else if (what == End && more != 0 && (about & 1) != 0) App.Main.DispatcherQueue.TryEnqueue(() => App.Quit(must: true));
            // Windows ends or the person signs out: there is little time, and what DeskLink changed is to be put back.
            else if (what == End && more != 0)
            {
                try { App.KeepNote(); }
                finally { Desk.Stop(); }
            }
        }
        catch (Exception e) { Log.Write($"The icon by the clock: {e}"); }
        return DefWindowProcW(from, what, more, about);
    }

    void Menu(int x, int y)
    {
        var menu = CreatePopupMenu();
        AppendMenuW(menu, 0, 1, "Open DeskLink");
        SetMenuDefaultItem(menu, 1, 0);
        if (Desk.Current is { FeatureTransportReady: true } device) AppendMenuW(menu, 0, 2, $"Send files to {device.Name}\u2026".Replace("&", "&&"));
        if (Desk.State.Update?.Offer is { } newer) AppendMenuW(menu, 0, 5, newer);
        AppendMenuW(menu, 0x800, 0, null);
        AppendMenuW(menu, 0, 3, "Settings");
        AppendMenuW(menu, 0, 4, "Quit DeskLink");
        // Without it the menu stays open when the person clicks elsewhere.
        SetForegroundWindow(window);
        var chosen = TrackPopupMenuEx(menu, 0x100 | 0x2, x, y, window, 0);
        DestroyMenu(menu);
        switch (chosen)
        {
            case 1: App.Main.Raise(); break;
            case 2 when Desk.Current is { } to: _ = Model.Files.Choose(to); break;
            case 3: App.Main.Open("settings"); App.Main.Raise(); break;
            case 4: App.Quit(); break;
            case 5: App.Main.ShowUpdate(); break;
        }
    }

    /// <summary>The right-click menu in the taskbar's colours. Windows has no documented way; without it the menu is light.</summary>
    static void DarkMenus()
    {
        try { SetPreferredAppMode(1); }
        catch (EntryPointNotFoundException) { }
    }

    public unsafe void Dispose()
    {
        Desk.Changed -= Draw;
        var data = Data();
        Shell_NotifyIconW(Delete, &data);
        DestroyWindow(window);
        if (icon != 0) DestroyIcon(icon);
        panel.Close();
    }

    delegate nint WindowProcedure(nint window, uint what, nint more, nint about);

    [StructLayout(LayoutKind.Sequential)]
    unsafe struct WindowClass
    {
        public uint Size, Style;
        public nint Procedure;
        public int ClassExtra, WindowExtra;
        public nint Instance, Icon, Cursor, Background;
        public char* Menu, Name;
        public nint SmallIcon;
    }

    [StructLayout(LayoutKind.Sequential)]
    unsafe struct IconData
    {
        public uint Size;
        public nint Window;
        public uint Id, Flags, Message;
        public nint Icon;
        public fixed char Tip[128];
        public uint State, StateMask;
        public fixed char Info[256];
        public uint Version;
        public fixed char InfoTitle[64];
        public uint InfoFlags;
        public Guid Guid;
        public nint BalloonIcon;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct IconPlace { public uint Size; public nint Window; public uint Id; public Guid Guid; }

    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int Left, Top, Right, Bottom; }

    [LibraryImport("shell32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static unsafe partial bool Shell_NotifyIconW(uint what, IconData* data);
    [LibraryImport("shell32.dll")]
    private static unsafe partial int Shell_NotifyIconGetRect(IconPlace* which, Rect* at);
    [LibraryImport("user32.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial uint RegisterWindowMessageW(string name);
    [LibraryImport("user32.dll")]
    private static unsafe partial ushort RegisterClassExW(WindowClass* kind);
    [LibraryImport("user32.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint CreateWindowExW(uint extra, string kind, string title, uint style, int x, int y, int wide, int high, nint parent, nint menu, nint instance, nint more);
    [LibraryImport("user32.dll")]
    private static partial nint DefWindowProcW(nint window, uint what, nint more, nint about);
    [LibraryImport("user32.dll")]
    private static partial int DestroyWindow(nint window);
    [LibraryImport("user32.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint LoadImageW(nint instance, string name, uint kind, int wide, int high, uint how);
    [LibraryImport("user32.dll")]
    private static partial int DestroyIcon(nint icon);
    [LibraryImport("user32.dll")]
    private static partial uint GetDpiForWindow(nint window);
    [LibraryImport("user32.dll")]
    private static partial int GetSystemMetricsForDpi(int which, uint dpi);
    [LibraryImport("user32.dll")]
    private static partial nint CreatePopupMenu();
    [LibraryImport("user32.dll")]
    private static partial int DestroyMenu(nint menu);
    [LibraryImport("user32.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial int AppendMenuW(nint menu, uint how, nint id, string? words);
    [LibraryImport("user32.dll")]
    private static partial int SetMenuDefaultItem(nint menu, uint id, uint byPlace);
    [LibraryImport("user32.dll")]
    private static partial int TrackPopupMenuEx(nint menu, uint how, int x, int y, nint window, nint more);
    [LibraryImport("user32.dll")]
    private static partial int SetForegroundWindow(nint window);
    [LibraryImport("kernel32.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint GetModuleHandleW(string? name);
    [LibraryImport("uxtheme.dll", EntryPoint = "#135")]
    private static partial int SetPreferredAppMode(int mode);
}
