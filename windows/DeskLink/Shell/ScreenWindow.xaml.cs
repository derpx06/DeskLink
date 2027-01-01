using System.Diagnostics;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Theme;
using Microsoft.UI.Input;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;
using Windows.Foundation;
using Windows.System;

namespace DeskLink.Shell;

/// <summary>
/// The window on one device's screen. What to say and when to ask is the engine's (`viewer_look`); this shows it, and
/// turns the pointer and the keys into the phone's own pixels and keys.
/// </summary>
public sealed partial class ScreenWindow : Window
{
    static readonly Dictionary<string, ScreenWindow> open = [];
    /// <summary>A press that moves less is a tap; one held longer, still, is a long press.</summary>
    const double Slop = 8;
    static readonly TimeSpan Hold = TimeSpan.FromMilliseconds(500);

    readonly string device;
    static readonly TimeSpan Often = TimeSpan.FromMilliseconds(200), Rarely = TimeSpan.FromSeconds(1);
    readonly DispatcherTimer look = new() { Interval = Often };
    (int Wide, int High)? screen;
    bool? wasWide;
    bool shaped, showing, computer;
    JsonNode? action;
    // The press under way.
    Point? from;
    string? last;
    long since;
    bool swiping;
    bool composing;

    /// <summary>Shows <paramref name="device"/>'s screen: the window it already has, or a new one.</summary>
    public static ScreenWindow Open(string device)
    {
        if (!open.TryGetValue(device, out var window)) window = open[device] = new(device);
        if (window.AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } small) small.Restore();
        window.Activate();
        return window;
    }

    ScreenWindow(string device)
    {
        this.device = device;
        InitializeComponent();
        TestDoor.Verbs["focus"] = _ => (FocusManager.GetFocusedElement(Root.XamlRoot) as FrameworkElement)?.Name ?? "nothing";
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(Head);
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.TitleBar.PreferredTheme = TitleBarTheme.Dark;
        AppWindow.SetIcon("Assets/DeskLink.ico");
        // Until the picture says its own shape: a phone stands, a computer and a tablet lie.
        var lies = Desk.State.Devices.FirstOrDefault(d => d.Id == device)?.DeviceType is "laptop" or "desktop" or "tablet";
        Fit(lies ? 16 : 9, lies ? 10 : 20);
        Desk.Changed += Known;
        Desk.Happened += Heard;
        look.Tick += (_, _) =>
        {
            Look();
            Fade();
            // Nobody sees a minimised one: only its sessions are kept.
            var every = AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } ? Rarely : Often;
            if (look.Interval != every) look.Interval = every;
        };
        Root.PreviewKeyDown += WindowKey;
        // Clicked back into, it types at once.
        Activated += (_, e) => { if (e.WindowActivationState != WindowActivationState.Deactivated) Keys.Focus(FocusState.Programmatic); };
        Keys.Loaded += (_, _) => Keys.Focus(FocusState.Programmatic);
        Closed += (_, _) => End();
        DrawHead();
        Desk.Call("viewer_open", device);
        look.Start();
        Look();
    }

    void End()
    {
        look.Stop();
        LetGo();
        Desk.Changed -= Known;
        Desk.Happened -= Heard;
        Picture.Show(null);
        Desk.Call("viewer_close", device);
        open.Remove(device);
    }

    void Heard(string what, JsonNode? value)
    {
        if (what == "picture" && value!.GetValue<string>() == device) Look();
    }

    /// <summary>No longer paired: nothing will ever show here again.</summary>
    void Known()
    {
        if (Desk.Paired.Any(d => d.Id == device)) DrawHead();
        else Close();
    }

    void DrawHead()
    {
        if (Desk.State.Devices.FirstOrDefault(d => d.Id == device) is not { } now) return;
        Title = $"{now.Name} – DeskLink";
        Name.Text = now.Name;
        Art.Kind = now.DeviceType;
        Dot.Fill = Show.Tone(now.Shown.Tone, ElementTheme.Dark);
        // Some phones leave the status bar out of any shared picture, so its two facts are here.
        About.Text = now.BatteryStatus is { } battery ? $"{now.Shown.Short} · {battery.CurrentCharge}%" : now.Shown.Short;
    }

    void Look()
    {
        var now = Desk.Call("viewer_look", device)!;
        var picture = (bool)now["picture"]!;
        Picture.Show(picture ? device : null);
        showing = picture;
        screen = now["screen"] is JsonArray size ? ((int)size[0]!, (int)size[1]!) : null;
        var over = (bool)now["over"]!;
        Waiting.Visibility = Show.Unless(picture);
        Ring.IsActive = !picture && !over;
        Ring.Visibility = Show.Unless(over);
        Art.Visibility = Show.If(over);
        Heading.Text = (string)now["heading"]!;
        Words.Text = (string)now["words"]!;
        Again.Visibility = Show.If((bool)now["ask_again"]!);
        Again.Content = over ? "Ask again" : "Show it again there";

        var notice = picture ? now["notice"] : null;
        Strip.Visibility = Show.If(notice is not null);
        StripWords.Text = (string?)notice?["words"] ?? "";
        action = notice?["button"]?["action"];
        StripButton.Visibility = Show.If(action is not null);
        StripButton.Content = (string?)notice?["button"]?["label"];
        computer = !(bool)now["phone_keys"]!;
        PhoneKeys.Visibility = Show.If(picture && !computer && AppWindow.Presenter.Kind != AppWindowPresenterKind.FullScreen);
        foreach (var key in ((StackPanel)PhoneKeys.Child).Children.OfType<Button>()) key.IsEnabled = (bool)now["control"]!;
        if (picture && screen is { } s && wasWide != s.Wide > s.High && AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Restored })
        {
            wasWide = s.Wide > s.High;
            Fit(s.Wide, s.High);
        }
        var hearing = (bool)now["hearing"]!;
        Sound.IsChecked = hearing;
        SoundIcon.Glyph = hearing ? "\uE767" : "\uE74F";
        ToolTipService.SetToolTip(Sound, hearing ? "Its sound plays here" : "Its sound is off here");
    }

    [System.Runtime.InteropServices.LibraryImport("user32.dll")]
    private static partial uint GetDpiForWindow(nint window);

    /// <summary>Gives the window the screen's shape, so there are no bars beside the picture.</summary>
    void Fit(double wide, double high)
    {
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Nearest).WorkArea;
        // Of the window itself: the page has none before it is shown.
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        // Around the picture: the title bar, the edges, and the phone's keys where there are any.
        var (frame, edge) = (48 + 8 + (PhoneKeys.Visibility == Visibility.Visible ? 56 : 0), 16);
        var most = (wide > high ? 1060 : 820) * scale;
        var fit = Math.Min(most / Math.Max(wide, high), Math.Min((area.Width * .94 - edge * scale) / wide, (area.Height * .94 - frame * scale) / high));
        var (w, h) = ((int)(wide * fit + edge * scale), (int)(high * fit + frame * scale));
        // It keeps its middle, on the screen it is on.
        var (x, y) = (AppWindow.Position.X + (AppWindow.Size.Width - w) / 2, AppWindow.Position.Y + (AppWindow.Size.Height - h) / 2);
        if (!shaped) (x, y) = (area.X + (area.Width - w) / 2, area.Y + (area.Height - h) / 2);
        shaped = true;
        AppWindow.MoveAndResize(new(Math.Clamp(x, area.X, area.X + area.Width - w), Math.Clamp(y, area.Y, area.Y + area.Height - h), w, h));
    }

    // The pointer.

    /// <summary>Where a point is on the phone; nothing beside the picture.</summary>
    JsonObject? At(Point point)
    {
        if (screen is not { } s || Touch.ActualWidth < 1) return null;
        var scale = Math.Min(Touch.ActualWidth / s.Wide, Touch.ActualHeight / s.High);
        var x = (point.X - (Touch.ActualWidth - s.Wide * scale) / 2) / scale;
        var y = (point.Y - (Touch.ActualHeight - s.High * scale) / 2) / scale;
        if (x < 0 || y < 0 || x > s.Wide || y > s.High) return null;
        return new() { ["x"] = Math.Clamp((int)Math.Round(x), 0, s.Wide - 1), ["y"] = Math.Clamp((int)Math.Round(y), 0, s.High - 1) };
    }

    void Point(JsonObject? where, string? what = null)
    {
        if (where is null) return;
        if (what is not null) where[what] = true;
        Desk.Call("viewer_point", new JsonArray(device, where));
    }

    void Press(object sender, PointerRoutedEventArgs e)
    {
        Keys.Focus(FocusState.Pointer);
        // Unhandled, a press goes on to the window, which takes the focus back.
        e.Handled = true;
        var point = e.GetCurrentPoint(Touch);
        switch (point.Properties.PointerUpdateKind)
        {
            // A phone has Back and Home there; a computer has the buttons themselves, where they were pressed.
            case PointerUpdateKind.RightButtonPressed: Point(computer ? At(point.Position) : [], computer ? "rightclick" : "backclick"); return;
            case PointerUpdateKind.MiddleButtonPressed: Point(computer ? At(point.Position) : [], "middleclick"); return;
            case PointerUpdateKind.LeftButtonPressed:
                (from, since, swiping) = (point.Position, Stopwatch.GetTimestamp(), false);
                Touch.CapturePointer(e.Pointer);
                return;
        }
    }

    void Move(object sender, PointerRoutedEventArgs e)
    {
        var now = e.GetCurrentPoint(Touch).Position;
        if (now.Y < 80) Light();
        if (from is not { } start) return;
        if (!swiping)
        {
            if (Math.Sqrt(Math.Pow(now.X - start.X, 2) + Math.Pow(now.Y - start.Y, 2)) < Slop || At(start) is not { } began) return;
            swiping = true;
            Point(began, "singlehold");
        }
        // A quick mouse tells of many moves within one pixel of the phone.
        if (At(now) is not { } where || where.ToJsonString() is var at && at == last) return;
        last = where.ToJsonString();
        Point(where);
    }

    void Release(object sender, PointerRoutedEventArgs e)
    {
        e.Handled = true;
        if (from is not { } start) return;
        if (swiping) Point(At(e.GetCurrentPoint(Touch).Position));
        // A long press is told once it has ended; the phone holds it for its own time.
        else Point(At(start), Stopwatch.GetElapsedTime(since) >= Hold ? "rightclick" : "singleclick");
        LetGo();
        Touch.ReleasePointerCapture(e.Pointer);
    }

    void Lost(object sender, PointerRoutedEventArgs e) => LetGo();

    /// <summary>Whatever ends a swipe, the finger comes up on the phone.</summary>
    void LetGo()
    {
        if (swiping) Point([], "singlerelease");
        (from, swiping, last) = (null, false, null);
    }

    void Wheel(object sender, PointerRoutedEventArgs e)
    {
        var point = e.GetCurrentPoint(Touch);
        if (At(point.Position) is not { } where) return;
        // One notch, 120, is three of the phone's units: a line or so. A touchpad sends parts of it.
        var units = point.Properties.MouseWheelDelta / 120.0 * 3;
        var sideways = point.Properties.IsHorizontalMouseWheel;
        (where["dx"], where["dy"]) = (sideways ? -units : 0, sideways ? 0 : units);
        Point(where, "scroll");
        e.Handled = true;
    }

    // The keyboard.

    /// <summary>Keys that type nothing, by the number the wire gives them (special_keys.rs).</summary>
    static int Special(VirtualKey key) => key switch
    {
        VirtualKey.Back => 1, VirtualKey.Tab => 2, VirtualKey.Left => 4, VirtualKey.Up => 5, VirtualKey.Right => 6, VirtualKey.Down => 7,
        VirtualKey.PageUp => 8, VirtualKey.PageDown => 9, VirtualKey.Home => 10, VirtualKey.End => 11, VirtualKey.Enter => 12,
        VirtualKey.Delete => 13, VirtualKey.Escape => 14,
        >= VirtualKey.F1 and <= VirtualKey.F12 => 21 + (key - VirtualKey.F1),
        _ => 0,
    };

    static bool Down(VirtualKey key) => InputKeyboardSource.GetKeyStateForCurrentThread(key).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);

    /// <summary>This window's own keys: F11, and Escape out of full screen.</summary>
    void WindowKey(object sender, KeyRoutedEventArgs e)
    {
        var full = AppWindow.Presenter.Kind == AppWindowPresenterKind.FullScreen;
        if (e.Key != VirtualKey.F11 && !(full && e.Key == VirtualKey.Escape)) return;
        e.Handled = true;
        FullScreen(sender, e);
    }

    void KeyPressed(object sender, KeyRoutedEventArgs e)
    {
        // While an input method composes, its keys are its own.
        if (e.Handled || composing) return;
        // Without a picture there is nothing to type to: Tab goes on to the buttons.
        if (!showing) return;
        var (ctrl, alt) = (Down(VirtualKey.Control), Down(VirtualKey.Menu));
        // Windows' own: close the window.
        if (alt && !ctrl && e.Key == VirtualKey.F4) return;
        // Tab alone is the device's; with Ctrl it leaves the picture, as it does a terminal.
        if (ctrl && !alt && e.Key == VirtualKey.Tab)
        {
            e.Handled = true;
            FocusManager.TryMoveFocus(Down(VirtualKey.Shift) ? FocusNavigationDirection.Previous : FocusNavigationDirection.Next, new() { SearchRoot = Root });
            return;
        }
        var body = new JsonObject { ["shift"] = Down(VirtualKey.Shift), ["ctrl"] = ctrl, ["alt"] = alt, ["super"] = false };
        if (Special(e.Key) is > 0 and var number) body["specialKey"] = number;
        // Ctrl+V pastes into the text box, and from there it is typed on the phone. AltGr is Ctrl+Alt and types.
        else if (ctrl && !alt && e.Key is >= VirtualKey.A and <= VirtualKey.Z and not VirtualKey.V) body["key"] = ((char)('a' + (e.Key - VirtualKey.A))).ToString();
        else return;
        e.Handled = true;
        Desk.Call("viewer_type", new JsonArray(device, body));
    }

    void Composing(TextBox sender, TextCompositionStartedEventArgs args) => (composing, Keys.Opacity) = (true, 1);

    void Composed(TextBox sender, TextCompositionEndedEventArgs args)
    {
        (composing, Keys.Opacity) = (false, 0);
        Typed(sender, null);
    }

    /// <summary>As the letter lands: TextChanged waits for the box to be drawn, and this one, never seen, may never be.</summary>
    void Typed(TextBox sender, TextBoxTextChangingEventArgs? e)
    {
        if (composing || Keys.Text.Length == 0) return;
        var words = Keys.Text;
        Keys.Text = "";
        Type(words);
    }

    void Type(string words)
    {
        if (showing && words.Length > 0) Desk.Call("viewer_type", new JsonArray(device, new JsonObject { ["key"] = words }));
    }

    /// <summary>All of it: the box itself keeps the first line only.</summary>
    async void Pasted(object sender, TextControlPasteEventArgs e)
    {
        e.Handled = true;
        if (Pasteboard.Read() is not { } data || !data.Contains(StandardDataFormats.Text)) return;
        try { Type((await data.GetTextAsync()).ReplaceLineEndings("\n")); }
        catch (Exception problem) { Log.Write($"Pasting failed: {problem.Message}"); App.Main.Say("Windows did not hand over what was copied. Copy it again."); }
    }

    // The buttons.

    void PhoneKey(object sender, RoutedEventArgs e)
    {
        Point([], (string)((Button)sender).Tag);
        Keys.Focus(FocusState.Programmatic);
    }

    void PressStrip(object sender, RoutedEventArgs e) => Desk.Call("viewer_press", new JsonArray(device, action?.DeepClone()));
    void AskAgain(object sender, RoutedEventArgs e) => Desk.Call("viewer_ask_again", device);

    void SwitchSound(object sender, RoutedEventArgs e) => Desk.Send("Sound", device, "phone-sound", Sound.IsChecked == true);

    void FullScreen(object sender, RoutedEventArgs e)
    {
        var full = AppWindow.Presenter.Kind == AppWindowPresenterKind.FullScreen;
        AppWindow.SetPresenter(full ? AppWindowPresenterKind.Overlapped : AppWindowPresenterKind.FullScreen);
        Head.Visibility = Show.If(full);
        Smaller.Visibility = Show.Unless(full);
        Light();
        Stage.Margin = full ? new(8, 0, 8, 8) : new(0);
        Keys.Focus(FocusState.Programmatic);
    }

    // The button out of full screen: a finger has no Escape.

    long lit;

    void Light()
    {
        lit = Stopwatch.GetTimestamp();
        Smaller.Opacity = 1;
    }

    void Reached(object sender, RoutedEventArgs e) => Light();

    /// <summary>After a moment it hardly hides the picture, and still shows where it is.</summary>
    void Fade()
    {
        if (Smaller.IsPointerOver || Smaller.FocusState != FocusState.Unfocused) Light();
        else if (Stopwatch.GetElapsedTime(lit) > TimeSpan.FromSeconds(3)) Smaller.Opacity = .35;
    }
}
