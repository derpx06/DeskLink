using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Pages;
using DeskLink.Theme;
using DeskLink.Views;
using Microsoft.UI.Composition.SystemBackdrops;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace DeskLink.Shell;

/// <summary>The window: title bar, the pages' list with the device card, and the page.</summary>
public sealed partial class MainWindow : Window
{
    static readonly Dictionary<string, Type> Pages = new()
    {
        ["home"] = typeof(HomePage),
        ["files"] = typeof(FilesPage),
        ["notes"] = typeof(NotesPage),
        ["notifications"] = typeof(NotificationsPage),
        ["terminals"] = typeof(TerminalsPage),
        ["contacts"] = typeof(ContactsPage),
        ["settings"] = typeof(SettingsPage),
    };

    readonly PairQuestion question;
    readonly DispatcherTimer quiet = new() { Interval = TimeSpan.FromSeconds(5) };
    /// <summary>What stays at the bottom until a person closes it. Another line covers it only for its own few seconds.</summary>
    (string Words, InfoBarSeverity Severity)? kept;

    public MainWindow()
    {
        InitializeComponent();
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(Bar);
        AppWindow.TitleBar.PreferredHeightOption = Microsoft.UI.Windowing.TitleBarHeightOption.Tall;
        AppWindow.SetIcon("Assets/DeskLink.ico");
        question = new(() => Root.XamlRoot);
        Desk.Changed += Draw;
        Starting.Loaded += async (_, _) => { await Task.Delay(700); StartingWords.Opacity = 1; };
        Root.ActualThemeChanged += (_, _) => Draw();
        Desk.Changed += question.Look;
        // One that came before the window was ever shown had no place to be asked in.
        Root.Loaded += (_, _) => question.Look();
        // Taken to a screen of another scale, the smallest size counts in that one's pixels.
        Root.Loaded += (_, _) => Root.XamlRoot.Changed += (root, _) => { if (root.RasterizationScale != scaled) { scaled = root.RasterizationScale; KeepSize(); } };
        // The list makes its row for the settings only once it is on show, and they may be open by then.
        Nav.RegisterPropertyChangedCallback(NavigationView.SettingsItemProperty, (_, _) => DispatcherQueue.TryEnqueue(() =>
        {
            if (Page.CurrentSourcePageType == typeof(SettingsPage)) Nav.SelectedItem = Nav.SettingsItem;
        }));
        // The list marks the page on show, and none while that is one it does not have.
        Page.Navigated += (_, e) =>
        {
            var name = Pages.FirstOrDefault(page => page.Value == e.SourcePageType).Key;
            Nav.SelectedItem = name is null ? null : Row(name);
        };
        Desk.Happened += Tell;
        // Ctrl+comma, as in other apps; XAML has no name for that key.
        var comma = new KeyboardAccelerator { Key = (Windows.System.VirtualKey)188, Modifiers = Windows.System.VirtualKeyModifiers.Control };
        comma.Invoked += OpenSettings;
        Root.KeyboardAccelerators.Add(comma);
        AddKeys();
        Finder.Attach(Find);
        quiet.Tick += (_, _) => { quiet.Stop(); Said.IsOpen = false; };
        Said.Closed += (_, _) =>
        {
            if (kept is not { } back) return;
            if (Said.Message == back.Words) kept = null;
            else Say(back.Words, back.Severity, stays: true);
        };
        TestDoor.Verbs["go"] = with => { Open(with!.GetValue<string>()); return null; };
        TestDoor.Verbs["pair"] = with => { OpenPairing(); return null; };
        TestDoor.Verbs["screen"] = with => { ScreenWindow.Open(with!.GetValue<string>()); return null; };
        TestDoor.Verbs["wear"] = with => { Look.Set((string)with![0]!, with[1]!.DeepClone()); return null; };
        TestDoor.Verbs["size"] = with => { Place((double)with![0]!, (double)with[1]!); return null; };
        Activated += (_, now) => InFront = now.WindowActivationState != WindowActivationState.Deactivated;
        AppWindow.Closing += (_, closing) => { closing.Cancel = true; Leave(); };
        Look.Changed += Wear;
        Wear();
        AppWindow.Changed += Moved;
        PutBack();
        Open("home");
        Draw();
    }

    /// <summary>It is the window the person is in: what is said in it is seen.</summary>
    public bool InFront { get; private set; }

    /// <summary>The page that is shown.</summary>
    public object Shown => Page.Content;

    /// <summary>The person is on the way to their first device, or to another.</summary>
    public bool Pairing => First.Visibility == Visibility.Visible || Page.Content is PairPage;

    /// <summary>Shows the window, over the others, wherever it was.</summary>
    public void Raise()
    {
        var frame = AppWindow.Presenter as OverlappedPresenter;
        if (frame?.State == OverlappedPresenterState.Minimized) frame.Restore();
        // The screen it was on may be gone.
        if (Microsoft.UI.Windowing.DisplayArea.GetFromWindowId(AppWindow.Id, Microsoft.UI.Windowing.DisplayAreaFallback.None) is null)
        {
            if (frame?.State == OverlappedPresenterState.Maximized) frame.Restore();
            PutBack();
        }
        Front.Bring(this);
        // Not before: it would show a window that is to stay by the clock.
        if (grow) { grow = false; frame?.Maximize(); }
        Desk.Seen(true);
    }

    /// <summary>The person asked for the newer DeskLink there is: over the window, whatever is open in it.</summary>
    public void ShowUpdate()
    {
        Raise();
        Desk.Call("show_update");
    }

    /// <summary>What dialogs are shown in; just after the window is made, once it is there.</summary>
    public async Task<XamlRoot> Ready()
    {
        while (Content.XamlRoot is null) await Task.Delay(50);
        return Content.XamlRoot;
    }

    /// <summary>Closing the window leaves DeskLink connected, by the clock.</summary>
    void Leave()
    {
        KeepPlace();
        InFront = false;
        AppWindow.Hide();
        Desk.Seen(false);
        // Said the first time only: closing did not end it.
        if (Desk.Running) Desk.Call("closed");
    }

    [System.Runtime.InteropServices.LibraryImport("user32.dll")]
    private static partial uint GetDpiForWindow(nint window);

    /// <summary>The look the person chose; the window's own buttons go with it.</summary>
    void Wear()
    {
        Look.Dress(Root);
        // Mica shows the wallpaper's tint through the window's edge. Windows 10 has none, and a theme with a colour of
        // its own has it there too: a plain ground then.
        var mica = MicaController.IsSupported() && !Look.OwnGround;
        Ground.Visibility = Show.Unless(mica);
        if (!mica) SystemBackdrop = null;
        else SystemBackdrop ??= new MicaBackdrop();
        AppWindow.TitleBar.PreferredTheme = Look.Style switch
        {
            ElementTheme.Light => Microsoft.UI.Windowing.TitleBarTheme.Light,
            ElementTheme.Dark => Microsoft.UI.Windowing.TitleBarTheme.Dark,
            _ => Microsoft.UI.Windowing.TitleBarTheme.UseDefaultAppMode,
        };
    }

    static readonly string PlaceFile = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "DeskLink", "window");
    /// <summary>Where it is when it fills no screen.</summary>
    Windows.Graphics.RectInt32 place;
    /// <summary><c>grow</c>: it is to fill its screen once it is shown.</summary>
    bool full, grow, minimised;

    /// <summary>It is open and not minimised.</summary>
    public bool OnShow => AppWindow.IsVisible && !minimised;

    void Moved(Microsoft.UI.Windowing.AppWindow window, Microsoft.UI.Windowing.AppWindowChangedEventArgs now)
    {
        if (window.Presenter is not OverlappedPresenter { State: var state }) return;
        if (state != OverlappedPresenterState.Minimized) full = state == OverlappedPresenterState.Maximized;
        if (state == OverlappedPresenterState.Restored) place = new(window.Position.X, window.Position.Y, window.Size.Width, window.Size.Height);
        if ((state == OverlappedPresenterState.Minimized) == minimised) return;
        minimised = !minimised;
        Desk.Watched(!minimised);
    }

    /// <summary>Writes down where the window is: the corner in real pixels, the size in the screen's own scale, whether it is full.</summary>
    public void KeepPlace()
    {
        if (place.Width <= 0) return;
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(PlaceFile)!);
            File.WriteAllText(PlaceFile, FormattableString.Invariant($"{place.X} {place.Y} {Math.Round(place.Width / scale)} {Math.Round(place.Height / scale)} {(full || grow ? 1 : 0)}"));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { Log.Write($"The window's place was not written down: {e.Message}"); }
    }

    /// <summary>Puts the window where it was; in the middle when that is not known.</summary>
    void PutBack()
    {
        int[] was = [];
        try { was = [.. File.ReadAllText(PlaceFile).Split(' ').Select(one => int.Parse(one, System.Globalization.CultureInfo.InvariantCulture))]; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or FormatException or OverflowException) { }
        if (was is [var x, var y, >= 200 and var wide, >= 200 and var high, var filled]) { Place(wide, high, new(x, y)); grow = filled == 1; }
        else Place(1200, 800);
    }

    /// <summary>
    /// Puts the window at <paramref name="corner"/>, or in the middle of its screen, this big in the screen's own scale. It is
    /// always whole on a screen that is there.
    /// </summary>
    void Place(double wide, double high, Windows.Graphics.PointInt32? corner = null)
    {
        // First to its screen: the scale is that one's.
        if (corner is { } first) AppWindow.Move(first);
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        var area = Microsoft.UI.Windowing.DisplayArea.GetFromWindowId(AppWindow.Id, Microsoft.UI.Windowing.DisplayAreaFallback.Nearest).WorkArea;
        var (w, h) = ((int)Math.Min(wide * scale, area.Width), (int)Math.Min(high * scale, area.Height));
        KeepSize();
        var (x, y) = corner is { } at
            ? (Math.Clamp(at.X, area.X, area.X + area.Width - w), Math.Clamp(at.Y, area.Y, area.Y + area.Height - h))
            : (area.X + (area.Width - w) / 2, area.Y + (area.Height - h) / 2);
        AppWindow.MoveAndResize(new(x, y, w, h));
    }

    double scaled;

    /// <summary>Every page still fits in this; smaller, the buttons lie over each other. Said again on a screen of another scale.</summary>
    void KeepSize()
    {
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        var area = Microsoft.UI.Windowing.DisplayArea.GetFromWindowId(AppWindow.Id, Microsoft.UI.Windowing.DisplayAreaFallback.Nearest).WorkArea;
        if (AppWindow.Presenter is Microsoft.UI.Windowing.OverlappedPresenter window)
            (window.PreferredMinimumWidth, window.PreferredMinimumHeight) = ((int)Math.Min(496 * scale, area.Width), (int)Math.Min(400 * scale, area.Height));
    }

    /// <summary>Goes to a page by its name, and there to <paramref name="thing"/>, such as a note's id.</summary>
    public void Open(string name, string? thing = null)
    {
        if (First.Visibility == Visibility.Visible)
        {
            // Without a device only this computer's own settings can be opened.
            if (name != "settings") Say("Pair a device first. This opens once there is one.");
            else if (First.CurrentSourcePageType != typeof(SettingsPage)) First.Navigate(typeof(SettingsPage), SettingsPage.Alone);
            return;
        }
        var item = Row(name);
        this.thing = thing;
        if (item is not null && !ReferenceEquals(Nav.SelectedItem, item)) Nav.SelectedItem = item;
        // Over the page of that name may be one that is not in the list, such as the code to pair with.
        else if (Page.CurrentSourcePageType != Pages[name]) { Page.Navigate(Pages[name], thing); this.thing = null; }
        else if (thing is not null && Page.Content is ITakesOne page) page.Take(thing);
    }

    /// <summary>The row of a page in the list.</summary>
    object? Row(string name) => name == "settings" ? Nav.SettingsItem : Nav.MenuItems.OfType<NavigationViewItem>().First(item => (string)item.Tag == name);

    /// <summary>The code to pair another device with.</summary>
    public void OpenPairing()
    {
        var frame = First.Visibility == Visibility.Visible ? First : Page;
        // Open already: a second one would end the code of the first, or its own.
        if (frame.Content is not PairPage) frame.Navigate(typeof(PairPage));
    }

    /// <summary>Ctrl with 1 to 6 for the pages, H for the past connections, F1 or Ctrl+? for all the keys.</summary>
    void AddKeys()
    {
        void On(Windows.System.VirtualKey key, Windows.System.VirtualKeyModifiers held, Action does)
        {
            var one = new KeyboardAccelerator { Key = key, Modifiers = held };
            one.Invoked += (_, e) => { e.Handled = true; if (Nav.Visibility == Visibility.Visible) does(); };
            Root.KeyboardAccelerators.Add(one);
        }
        const Windows.System.VirtualKeyModifiers ctrl = Windows.System.VirtualKeyModifiers.Control;
        foreach (var (item, at) in Nav.MenuItems.OfType<NavigationViewItem>().Select((item, at) => (item, at)))
            On(Windows.System.VirtualKey.Number1 + at, ctrl, () => Open((string)item.Tag));
        On(Windows.System.VirtualKey.H, ctrl, () => After.Open("history"));
        On(Windows.System.VirtualKey.F1, Windows.System.VirtualKeyModifiers.None, () => After.Open("shortcuts"));
        // The key with the question mark on it.
        On((Windows.System.VirtualKey)191, ctrl | Windows.System.VirtualKeyModifiers.Shift, () => After.Open("shortcuts"));
    }

    string? thing;

    void Go(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if ((args.IsSettingsSelected ? "settings" : (args.SelectedItem as NavigationViewItem)?.Tag as string) is { } name && Pages.TryGetValue(name, out var page) && Page.CurrentSourcePageType != page)
            Page.Navigate(page, thing, args.RecommendedNavigationTransitionInfo);
        thing = null;
    }

    /// <summary>The one row that is not a page: DeskLink on GitHub, in the browser.</summary>
    void Invoked(NavigationView sender, NavigationViewItemInvokedEventArgs args)
    {
        if (args.InvokedItemContainer == StarRow) Visit(about => about.Repo);
    }

    /// <summary>Opens one of DeskLink's own pages in the browser.</summary>
    public async void Visit(Func<AboutWords, string> where)
    {
        try
        {
            if (Desk.Ask<AboutWords>("about") is { } about && await Windows.System.Launcher.LaunchUriAsync(new(where(about)))) return;
        }
        catch (Exception reason) { Log.Write(reason.Message); }
        Say("Could not open a browser. DeskLink is at github.com/derpx06/DeskLink", InfoBarSeverity.Error);
    }

    /// <summary>The engine has started, or it has said why not: that is not left behind "Starting".</summary>
    public void Begin()
    {
        if (Desk.Running) return;
        Starting.Visibility = Visibility.Collapsed;
        Draw();
    }

    void Draw()
    {
        // Until the paired devices are read nothing is claimed about them.
        var first = Desk.State.Phones == "known" && Desk.Current is null;
        if (Desk.State != State.Empty) Starting.Visibility = Visibility.Collapsed;
        Nav.Visibility = Show.Unless(first || Starting.Visibility == Visibility.Visible);
        First.Visibility = Show.If(first);
        Bar.IsPaneToggleButtonVisible = Nav.Visibility == Visibility.Visible;
        FindRoom.Visibility = Nav.Visibility;
        if (first && First.Content is null) First.Navigate(typeof(WelcomePage));
        // Left loaded behind it, it would do once more whatever is pressed in the settings opened from there.
        if (first && Page.Content is SettingsPage) Page.Navigate(typeof(HomePage));
        if (!first) First.Content = null;
        CallBar.Draw(first ? null : Desk.State.Call);
        var unsaved = Desk.State.Unsaved?.FirstOrDefault();
        NotSaved.IsOpen = unsaved is not null;
        (NotSaved.Title, NotSaved.Message) = (unsaved?.Title ?? "", unsaved?.Words ?? "");
        DeviceCard.Opacity = Desk.Current is null ? 0 : 1;
        if (Desk.Current is not { } device) return;
        CardArt.Kind = device.DeviceType;
        CardName.Text = device.Name;
        // "Connected" goes first when there is more to say than how: the dot says it too.
        CardState.Text = device.Shown.Short is { Length: > 0 } detail && device.Shown.Tone == "good"
            ? detail.Contains('\u00B7') ? detail : $"{device.Shown.Word} \u00B7 {detail}" : device.Shown.Word;
        AutomationProperties.SetName(DeviceCard, $"{CardName.Text}, {CardState.Text}");
        CardDot.Fill = Show.Tone(device.Shown.Tone, Root.ActualTheme);
        Badge(NotificationsBadge, device.Notices is { Here: false } ? 0 : device.Notifications.Length);
        Badge(FilesBadge, Desk.State.Transfers.Count(row => row.DeviceId == device.Id));
        SendFiles.Opacity = device.Blocker("files") is null ? 1 : .55;
    }

    static void Badge(InfoBadge badge, int count)
    {
        if (badge.Value > 0 && count > 0 && badge.Value != count) Motion.Beat(badge);
        badge.Value = count;
        badge.Visibility = Show.If(count > 0);
    }

    void FillDevices(object sender, object e)
    {
        DeviceMenu.Items.Clear();
        foreach (var device in Desk.Paired)
        {
            var item = new RadioMenuFlyoutItem { Text = device.Name, GroupName = "device", IsChecked = device.Id == Desk.Current?.Id };
            item.Click += (_, _) => Desk.Choose(device.Id);
            DeviceMenu.Items.Add(item);
        }
        DeviceMenu.Items.Add(new MenuFlyoutSeparator());
        var pair = new MenuFlyoutItem { Text = "Pair another device", Icon = new FontIcon { Glyph = "\uE710" } };
        pair.Click += (_, _) => OpenPairing();
        DeviceMenu.Items.Add(pair);
    }

    void Tell(string what, JsonNode? value)
    {
        switch (what)
        {
            case "say": Say(value!.GetValue<string>()); break;
            case "error": Say(value!["words"]!.GetValue<string>(), InfoBarSeverity.Error, stays: (bool?)value["lasting"] == true); break;
            case "tell": Toasts.Take(value!); break;
            case "question": Dialogs.Bring(value.Deserialize(Wire.Default.Question)!); break;
            case "screen": ScreenWindow.Open(value!.GetValue<string>()); break;
            case "update": UpdateDialog.Bring(value.Deserialize(Wire.Default.Offer)!); break;
            // The scan is done: on to the device it paired.
            case "paired": Desk.Choose(value!.GetValue<string>()); Open("home"); break;
            case "ring": Toasts.Take(value!, ring: true); break;
            // Also of use to a person who is not looking; in the window it is on the page, or a line at the bottom.
            case "aside" when !InFront: Toasts.Take(value!); break;
            case "aside" when value!["say"] is { } said && Page.Content is not NotificationsPage: Say(string.Join(" \u2014 ", new[] { $"{said["title"]}", $"{said["body"]}" }.Where(part => part != ""))); break;
        }
    }

    (string Words, long At) last;

    /// <summary>
    /// One line at the bottom that goes by itself, unless it <paramref name="stays"/> until it is closed. Windows shows it too
    /// when this window is not the one looked at; a failure that stays is only in the window: it is no news each time.
    /// </summary>
    public void Say(string words, InfoBarSeverity severity = InfoBarSeverity.Informational, bool stays = false)
    {
        // The same words again within a moment, seen in the window or up as a notification still, pop up no second time.
        var news = words != last.Words || Environment.TickCount64 - last.At > 5000;
        last = (words, Environment.TickCount64);
        if (news && !InFront && !(stays && severity == InfoBarSeverity.Error))
            Toasts.Show(new(severity == InfoBarSeverity.Error ? "desklink-error" : "desklink-said", "DeskLink", words, "normal", "desk_link", [], new("show-window", []), null));
        // It is read when it opens; what takes its place is not, by itself.
        if (Said.IsOpen)
            (FrameworkElementAutomationPeer.FromElement(Said) ?? FrameworkElementAutomationPeer.CreatePeerForElement(Said))
                ?.RaiseNotificationEvent(AutomationNotificationKind.Other, AutomationNotificationProcessing.ImportantMostRecent, words, "said");
        Said.Message = words;
        Said.Severity = severity;
        Said.IsOpen = true;
        quiet.Stop();
        // What went wrong takes longer to read, and matters more.
        quiet.Interval = TimeSpan.FromSeconds(severity == InfoBarSeverity.Error ? 12 : 5);
        if (stays) kept = (words, severity);
        else quiet.Start();
    }

    void ReadAgain(object sender, RoutedEventArgs e)
    {
        if (Desk.State.Unsaved?.FirstOrDefault() is { } unsaved) Mend(unsaved, false);
    }

    async void StartFresh(object sender, RoutedEventArgs e)
    {
        if (Desk.State.Unsaved?.FirstOrDefault() is { Fresh: var fresh } unsaved && await Dialogs.Ask(Root.XamlRoot, new(fresh.Title, fresh.Words, fresh.Yes))) Mend(unsaved, true);
    }

    static void Mend(Unsaved unsaved, bool fresh) => After.Do("mend_unsaved", new JsonArray(unsaved.Key, fresh));

    /// <summary>A key nothing on the page took may be for the call, unless the person is typing.</summary>
    void KeyLeft(object sender, KeyRoutedEventArgs e)
    {
        var typing = FocusManager.GetFocusedElement(Root.XamlRoot) is TextBox or RichEditBox or PasswordBox or Views.Terminals.TerminalView;
        var held = new[] { Windows.System.VirtualKey.Control, Windows.System.VirtualKey.Menu, Windows.System.VirtualKey.LeftWindows }
            .Any(key => Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(key).HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down));
        if (!typing && !held && CallBar.Take(e.Key)) e.Handled = true;
    }

    void OpenDialPad(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        if (Desk.Current is not null) Open("contacts", ContactsPage.DialPad);
    }

    async void PickAndSend(object sender, RoutedEventArgs e)
    {
        if (Desk.Current is { } device) await Files.Choose(device);
    }

    /// <summary>Beside the name, the menu button, Windows' own three and a bit to drag the window by.</summary>
    void FitFind(object sender, SizeChangedEventArgs e)
    {
        FindRoom.Width = Math.Clamp(e.NewSize.Width - 320, 120, 380);
        LookAtFind(sender, e);
    }

    void TogglePane(TitleBar sender, object args) => Nav.IsPaneOpen = !Nav.IsPaneOpen;

    void FocusFind(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) => args.Handled = FocusFind();

    /// <summary>The keys that lead to the box are of no use in it.</summary>
    void LookAtFind(object sender, RoutedEventArgs e) => FindKeys.Visibility = Show.If(Find.FocusState == FocusState.Unfocused && FindRoom.Width > 220);

    void OpenSettings(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        if (Nav.Visibility == Visibility.Visible) Open("settings");
    }

    public bool FocusFind()
    {
        if (Nav.Visibility == Visibility.Visible) Finder.Toggle();
        return true;
    }

    /// <summary>Gives the keys to the page that is shown.</summary>
    public void FocusPage() => (FocusManager.FindFirstFocusableElement(Page) as Control)?.Focus(FocusState.Programmatic);
}

/// <summary>A page that can be sent to one of its things. It gets the same as its navigation parameter when it is not yet there.</summary>
interface ITakesOne
{
    void Take(string thing);
}
