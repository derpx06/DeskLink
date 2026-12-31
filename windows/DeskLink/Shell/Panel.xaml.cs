using System.Collections.ObjectModel;
using System.Runtime.InteropServices;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Theme;
using DeskLink.Views;
using Microsoft.UI.Composition.SystemBackdrops;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Windows.Foundation;
using Windows.Graphics;

namespace DeskLink.Shell;

/// <summary>The quick panel over the clock. It goes when the person looks elsewhere.</summary>
public sealed partial class Panel : Window
{
    /// <summary>As wide as Windows' own panels there, and as far from the edges.</summary>
    const double Wide = 372, Gap = 12;

    readonly ObservableCollection<NotificationEntry> latest = [];
    readonly nint handle;
    string tilesMark = "";
    long gone;
    RectInt32 icon;

    public Panel()
    {
        InitializeComponent();
        handle = WinRT.Interop.WindowNative.GetWindowHandle(this);
        Latest.ItemsSource = latest;
        ExtendsContentIntoTitleBar = true;
        AppWindow.IsShownInSwitchers = false;
        var frame = OverlappedPresenter.CreateForContextMenu();
        frame.IsAlwaysOnTop = true;
        AppWindow.SetPresenter(frame);
        // Windows 11 rounds it like its own panels; 10 has square ones and does not know this.
        var round = 2;
        DwmSetWindowAttribute(handle, 33, ref round, sizeof(int));
        if (DesktopAcrylicController.IsSupported()) SystemBackdrop = new DesktopAcrylicBackdrop();
        else Root.Background = (Brush)Application.Current.Resources["DlGroundBrush"];
        Activated += (_, now) => { if (now.WindowActivationState == WindowActivationState.Deactivated) Leave(); };
        // What it shows came, went or grew: the panel is as high as that, from the clock up.
        Body.SizeChanged += (_, _) => { if (AppWindow.IsVisible) Fit(); };
    }

    /// <summary>Opens it over the icon, or closes it. A click on the icon already closed an open one by looking away from it.</summary>
    internal void Toggle(RectInt32 icon)
    {
        if (AppWindow.IsVisible) { Leave(); return; }
        if (Environment.TickCount64 - gone < 250) return;
        this.icon = icon;
        Look.Dress(Root);
        Desk.Changed += Draw;
        Draw();
        Fit();
        Rise();
        Front.Bring(this);
        // On nothing in particular; Tab goes to the first thing.
        Scroll.Focus(FocusState.Programmatic);
        Scroll.ChangeView(null, 0, null, disableAnimation: true);
    }

    void Leave()
    {
        if (!AppWindow.IsVisible) return;
        gone = Environment.TickCount64;
        Desk.Changed -= Draw;
        Dialogs.CloseIn(Root.XamlRoot);
        AppWindow.Hide();
    }

    /// <summary>Puts it beside the taskbar, over the icon, inside the screen that has it.</summary>
    void Fit()
    {
        // Behind the arrow Windows places it off every screen: then by the clock.
        var on = DisplayArea.GetFromPoint(new(icon.X + icon.Width / 2, icon.Y + icon.Height / 2), DisplayAreaFallback.None);
        var area = (on ?? DisplayArea.Primary).WorkArea;
        // Its scale is the one of the screen it is on: go there first.
        if (!AppWindow.IsVisible) AppWindow.Move(new(area.X + area.Width / 2, area.Y + area.Height / 2));
        var scale = GetDpiForWindow(handle) / 96.0;
        Root.Measure(new Size(Wide, double.PositiveInfinity));
        var gap = (int)(Gap * scale);
        var (wide, high) = ((int)(Wide * scale), Math.Min((int)Math.Ceiling(Root.DesiredSize.Height * scale), area.Height - 2 * gap));
        // Over the icon, as far as the edges let it; on the side where the taskbar is.
        var middle = on is not null ? icon.X + icon.Width / 2 : area.X + area.Width;
        var left = Math.Clamp(middle - wide / 2, area.X + gap, Math.Max(area.X + gap, area.X + area.Width - wide - gap));
        var top = on is not null && icon.Y < area.Y ? area.Y + gap : area.Y + area.Height - high - gap;
        AppWindow.MoveAndResize(new(left, top, wide, high));
    }

    /// <summary>A short slide up from the taskbar, unless the person has turned Windows' animations off.</summary>
    void Rise()
    {
        if (!new Windows.UI.ViewManagement.UISettings().AnimationsEnabled) return;
        var move = new DoubleAnimation { From = 28, To = 0, Duration = TimeSpan.FromMilliseconds(220), EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } };
        var show = new DoubleAnimation { From = 0, To = 1, Duration = TimeSpan.FromMilliseconds(120) };
        Storyboard.SetTarget(move, Slide);
        Storyboard.SetTargetProperty(move, "Y");
        Storyboard.SetTarget(show, Root);
        Storyboard.SetTargetProperty(show, "Opacity");
        new Storyboard { Children = { move, show } }.Begin();
    }

    void Draw()
    {
        var now = Desk.Current;
        (UpdateWords.Text, Update.Visibility) = (Desk.State.Update?.Offer ?? "", Show.IfAny(Desk.State.Update?.Offer));
        AutomationProperties.SetName(Update, UpdateWords.Text);
        None.Visibility = Show.If(now is null && Desk.State.Phones == "known");
        Who.Visibility = Show.If(now is not null);
        Away.Visibility = Show.If(now is { Shown.Away: true });
        // The same rows again would take the focus and a press from their buttons.
        if (Asks.ItemsSource is not Ask[] asked || !asked.SequenceEqual(Desk.State.Asks)) Asks.ItemsSource = Desk.State.Asks;
        Session.Visibility = Show.If(now?.Shown.Session is not null);
        Tiles.Visibility = Show.If(now is { Shown.Away: false });
        TransferCard.Follow(Moving, Desk.State.Transfers.Where(row => row.DeviceId == now?.Id).Take(2).ToList());
        List<ListedNotification> newest = now is null or { Shown.Away: true } or { Notices.Here: false } ? [] : NotificationRow.Newest(now);
        latest.Follow(newest, row => row.Item.Id, (key, row) => new(key, row));
        Notices.Visibility = Show.If(newest.Count > 0);
        if (now is null) { Media.Visibility = Visibility.Collapsed; return; }

        Media.Draw(now);
        Art.Kind = now.DeviceType;
        Named.Text = now.Name;
        Dot.Fill = Show.Tone(now.Shown.Tone, Root.ActualTheme);
        Status.Text = now.Shown.Short is { Length: > 0 } detail && now.Shown.Tone == "good" ? $"{now.Shown.Word} \u00B7 {detail}" : now.Shown.Word;
        AutomationProperties.SetName(Who, string.Join(", ", new[] { now.Name, Status.Text, now.Shown.Battery }.Where(words => !string.IsNullOrEmpty(words))));
        AwayWords.Text = now.Shown.Detail;
        SessionWords.Text = now.Shown.Session ?? "";
        More.Visibility = Show.If(Desk.Paired.Skip(1).Any());
        Who.IsHitTestVisible = Who.IsTabStop = Desk.Paired.Skip(1).Any();
        Battery.Visibility = Show.If(now.Shown.Battery is not null && !now.Shown.Away);
        if (now.BatteryStatus is { } battery)
        {
            Charge.Value = battery.CurrentCharge;
            Charge.Foreground = Show.Tone(battery.CurrentCharge < 15 ? "bad" : battery.CurrentCharge < 40 ? "warn" : "good", Root.ActualTheme);
            ChargeWords.Text = battery.CurrentCharge.ToString();
            ToolTipService.SetToolTip(Battery, now.Shown.Battery);
        }
        var tiles = QuickAction.All(now).ToList();
        var mark = now.Id + QuickAction.Mark(tiles);
        if (mark != tilesMark) Tiles.ItemsSource = tiles;
        tilesMark = mark;
    }

    void FillOthers(object sender, object e)
    {
        Others.Items.Clear();
        foreach (var device in Desk.Paired)
        {
            var item = new RadioMenuFlyoutItem { Text = device.Name, GroupName = "device", IsChecked = device.Id == Desk.Current?.Id };
            item.Click += (_, _) => Desk.Choose(device.Id);
            Others.Items.Add(item);
        }
    }

    async void Run(object sender, RoutedEventArgs e)
    {
        var tile = (QuickAction)((Button)sender).Tag;
        var device = Desk.Current!.Id;
        await tile.Press(Root.XamlRoot, device);
        // Why it cannot be done stays to be read; what was done is done.
        if (tile.Blocker is null) Leave();
    }

    void Answer(object sender, bool allow)
    {
        var ask = (Ask)((Button)sender).Tag;
        After.Do("answer_ask", new JsonArray(ask.Device, ask.Key, allow));
    }

    void Allow(object sender, RoutedEventArgs e) => Answer(sender, true);
    void Refuse(object sender, RoutedEventArgs e) => Answer(sender, false);
    void EndSession(object sender, RoutedEventArgs e) => Desk.Send("EndPhoneSessions", Desk.Current!.Id);
    void Reconnect(object sender, RoutedEventArgs e) => Desk.Send("Reconnect", Desk.Current!.Id);
    void OpenMain(object sender, RoutedEventArgs e) { Leave(); App.Main.Raise(); }
    void OpenSettings(object sender, RoutedEventArgs e) { Leave(); App.Main.Open("settings"); App.Main.Raise(); }
    void OpenUpdate(object sender, RoutedEventArgs e) { Leave(); App.Main.ShowUpdate(); }
    void Quit(object sender, RoutedEventArgs e) => App.Quit();
    void Escape(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs e) { e.Handled = true; Leave(); }

    [LibraryImport("dwmapi.dll")]
    private static partial int DwmSetWindowAttribute(nint window, uint what, ref int value, int size);
    [LibraryImport("user32.dll")]
    private static partial uint GetDpiForWindow(nint window);
}
