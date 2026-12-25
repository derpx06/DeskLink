using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Pages;
using DeskLink.Theme;
using Microsoft.UI.Composition.SystemBackdrops;
using Microsoft.UI.Xaml;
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
    };

    readonly PairQuestion question;
    readonly DispatcherTimer quiet = new() { Interval = TimeSpan.FromSeconds(5) };

    public MainWindow()
    {
        InitializeComponent();
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(Bar);
        AppWindow.TitleBar.PreferredHeightOption = Microsoft.UI.Windowing.TitleBarHeightOption.Tall;
        AppWindow.SetIcon("Assets/DeskLink.ico");
        // Mica shows the wallpaper's tint through the window's edge. Windows 10 has none: a plain ground then.
        if (MicaController.IsSupported()) SystemBackdrop = new MicaBackdrop();
        else Root.Background = (Brush)Application.Current.Resources["DlGroundBrush"];
        question = new(() => Root.XamlRoot);
        Desk.Changed += Draw;
        Desk.Changed += question.Look;
        Desk.Happened += Tell;
        quiet.Tick += (_, _) => { quiet.Stop(); Said.IsOpen = false; };
        TestDoor.Verbs["go"] = with => { Open(with!.GetValue<string>()); return null; };
        TestDoor.Verbs["pair"] = with => { (First.Visibility == Visibility.Visible ? First : Page).Navigate(typeof(PairPage)); return null; };
        TestDoor.Verbs["screen"] = with => { ScreenWindow.Open(with!.GetValue<string>()); return null; };
        TestDoor.Verbs["size"] = with => { Place((double)with![0]!, (double)with[1]!); return null; };
        TestDoor.Verbs["theme"] = with => { Wear(Enum.Parse<ElementTheme>(with!.GetValue<string>(), true)); return null; };
        Place(1200, 800);
        Open("home");
        Draw();
    }

    [System.Runtime.InteropServices.LibraryImport("user32.dll")]
    private static partial uint GetDpiForWindow(nint window);

    /// <summary>Light, dark, or as Windows is; the window's own buttons go with it.</summary>
    void Wear(ElementTheme theme)
    {
        Root.RequestedTheme = theme;
        AppWindow.TitleBar.PreferredTheme = theme switch
        {
            ElementTheme.Light => Microsoft.UI.Windowing.TitleBarTheme.Light,
            ElementTheme.Dark => Microsoft.UI.Windowing.TitleBarTheme.Dark,
            _ => Microsoft.UI.Windowing.TitleBarTheme.UseDefaultAppMode,
        };
    }

    /// <summary>Puts the window in the middle of its screen, this big in the screen's own scale and never bigger than it.</summary>
    void Place(double wide, double high)
    {
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        var area = Microsoft.UI.Windowing.DisplayArea.GetFromWindowId(AppWindow.Id, Microsoft.UI.Windowing.DisplayAreaFallback.Nearest).WorkArea;
        var (w, h) = ((int)Math.Min(wide * scale, area.Width), (int)Math.Min(high * scale, area.Height));
        AppWindow.MoveAndResize(new(area.X + (area.Width - w) / 2, area.Y + (area.Height - h) / 2, w, h));
    }

    /// <summary>Goes to a page by its name, and there to <paramref name="thing"/>, such as a note's id.</summary>
    public void Open(string name, string? thing = null)
    {
        var item = Nav.MenuItems.OfType<NavigationViewItem>().First(item => (string)item.Tag == name);
        this.thing = thing;
        if (!ReferenceEquals(Nav.SelectedItem, item)) Nav.SelectedItem = item;
        else if (thing is not null && Page.Content is ITakesOne page) page.Take(thing);
    }

    string? thing;

    void Go(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (args.SelectedItem is NavigationViewItem { Tag: string name } && Pages.TryGetValue(name, out var page))
            Page.Navigate(page, thing, args.RecommendedNavigationTransitionInfo);
        thing = null;
    }

    void Draw()
    {
        // Until the paired devices are read nothing is claimed about them.
        var first = Desk.State.Phones == "known" && Desk.Current is null;
        Nav.Visibility = Show.Unless(first);
        First.Visibility = Show.If(first);
        Bar.IsPaneToggleButtonVisible = !first;
        Find.Visibility = Show.Unless(first);
        if (first && First.Content is null) First.Navigate(typeof(WelcomePage));
        if (!first) First.Content = null;
        DeviceCard.Opacity = Desk.Current is null ? 0 : 1;
        if (Desk.Current is not { } device) return;
        CardArt.Kind = device.DeviceType;
        CardName.Text = device.Name;
        CardState.Text = device.Shown.Short is { Length: > 0 } detail && device.Shown.Tone == "good"
            ? $"{device.Shown.Word} · {detail}" : device.Shown.Word;
        CardDot.Fill = Show.Tone(device.Shown.Tone, Root.ActualTheme);
        Badge(NotificationsBadge, device.Notices is { Here: false } ? 0 : device.Notifications.Length);
        Badge(FilesBadge, Desk.State.Transfers.Count(row => row.DeviceId == device.Id));
        SendFiles.Opacity = device.Blocker("files") is null ? 1 : .55;
    }

    static void Badge(InfoBadge badge, int count)
    {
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
        pair.Click += (_, _) => Page.Navigate(typeof(PairPage));
        DeviceMenu.Items.Add(pair);
    }

    void Tell(string what, JsonNode? value)
    {
        if (what == "say") Say(value!.GetValue<string>());
        if (what == "error") Say(value!["words"]!.GetValue<string>(), InfoBarSeverity.Error, (bool?)value["lasting"] == true);
    }

    /// <summary>One line at the bottom that goes by itself, unless it <paramref name="stays"/> until it is closed.</summary>
    public void Say(string words, InfoBarSeverity severity = InfoBarSeverity.Informational, bool stays = false)
    {
        Said.Message = words;
        Said.Severity = severity;
        Said.IsOpen = true;
        quiet.Stop();
        if (!stays) quiet.Start();
    }

    async void PickAndSend(object sender, RoutedEventArgs e)
    {
        if (Desk.Current is { } device) await Files.Choose(Root.XamlRoot, device);
    }

    /// <summary>Beside the name, the menu button, Windows' own three and a bit to drag the window by.</summary>
    void FitFind(object sender, SizeChangedEventArgs e) => Find.Width = Math.Clamp(e.NewSize.Width - 320, 120, 380);

    void TogglePane(TitleBar sender, object args) => Nav.IsPaneOpen = !Nav.IsPaneOpen;

    void FocusFind(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) =>
        args.Handled = Find.Focus(FocusState.Keyboard);
}

/// <summary>A page that can be sent to one of its things. It gets the same as its navigation parameter when it is not yet there.</summary>
interface ITakesOne
{
    void Take(string thing);
}
