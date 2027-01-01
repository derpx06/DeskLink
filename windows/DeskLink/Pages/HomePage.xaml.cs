using System.Collections.ObjectModel;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using DeskLink.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;

namespace DeskLink.Pages;

/// <summary>The device at a glance, and the things done most.</summary>
public sealed partial class HomePage : Page
{
    readonly ObservableCollection<NotificationEntry> notices = [];
    Device? device;
    string quicksMark = "";

    public HomePage()
    {
        InitializeComponent();
        Notifications.ItemsSource = notices;
        Motion.Settles(Notifications, notices);
        Loaded += (_, _) => { Desk.Changed += Draw; Draw(); };
        Unloaded += (_, _) => Desk.Changed -= Draw;
        ActualThemeChanged += (_, _) => Draw();
    }

    void Draw()
    {
        // Nothing is drawn before there is something to say.
        Body.Visibility = Show.If(Desk.Current is not null);
        if (Desk.Current is not { } now) return;
        var other = device?.Id != now.Id;
        var before = device;
        device = now;
        var shown = now.Shown;
        (NameLead.Text, NameAccent.Text) = (shown.Title, shown.TitleAccent);
        Dot.Fill = Show.Tone(shown.Tone, ActualTheme);
        Status.Text = shown.Word;
        Below.Text = string.Join(" · ", new[] { shown.Away ? "" : shown.Detail, shown.Away ? "" : shown.Subtitle }.Where(words => words.Length > 0));
        DrawBattery(now);
        Session.Visibility = Show.If(shown.Session is not null);
        SessionWords.Text = shown.Session ?? "";
        // Whichever device asks: it waits, and its words name it. The same rows again would take the focus and a press from
        // their buttons.
        if (Asks.ItemsSource is not Ask[] asked || !asked.SequenceEqual(Desk.State.Asks)) Asks.ItemsSource = Desk.State.Asks;
        Asks.Visibility = Show.If(Desk.State.Asks.Length > 0); // empty it would still take a gap
        // The firewall has its own card; two at a time are enough to read.
        var needs = Desk.State.Needs.Where(need => need.Id != "firewall").Take(2).ToList();
        if (Needs.ItemsSource is not List<Need> needed || !needed.SequenceEqual(needs)) Needs.ItemsSource = needs;
        Needs.Visibility = Show.If(needs.Count > 0);

        Away.Visibility = Show.If(shown.Away);
        Live.Visibility = Show.Unless(shown.Away);
        AwayArt.Kind = now.DeviceType;
        AwayTitle.Text = $"{shown.Word} {(shown.Word == "Can't reach" ? now.Name : "")}".Trim();
        AwayWords.Text = shown.Detail;
        // What was typed for one device says nothing about another, or about this one once it answered.
        if (other || !shown.Away)
        {
            (Address.Text, AddressRow.Visibility, AddressNote.Visibility) = ("", Visibility.Collapsed, Visibility.Collapsed);
        }
        (Skew.Text, Skew.Visibility) = (shown.Skew ?? "", Show.If(shown.Skew is not null && !shown.Away));

        Screen.Say($"{shown.Kind} screen", now.DeviceType, now.Blocker("screen")?.Title);
        var quicks = QuickAction.For(now).Append(QuickAction.HandOff(now)).ToList();
        var mark = QuickAction.Mark(quicks);
        if (other || mark != quicksMark) Chips.ItemsSource = quicks;
        // Four make two and two, not three and a lone one under them.
        ChipsLayout.MaximumRowsOrColumns = quicks.Count == 4 ? 2 : 3;
        quicksMark = mark;
        Media.Draw(now);

        List<ListedNotification> latest = now.Notices is { Here: false } ? [] : NotificationRow.Newest(now);
        notices.Follow(latest, row => row.Item.Id, (key, row) => new(key, row));
        NoNotifications.Visibility = Show.If(latest.Count == 0);
        NoNotifications.Text = $"{now.Name}'s notifications show up here.";
        SeeAll.Visibility = Show.If(now.Notifications.Length > 0);
        DrawNotes();
    }

    long notesMark = -1;

    void EndSession(object sender, RoutedEventArgs e) => Desk.Send("EndPhoneSessions", device!.Id);

    async void DrawNotes()
    {
        NoteDoing.Follow();
        if (Desk.Pretending || notesMark == Desk.State.NotesMark) return;
        var mark = notesMark = Desk.State.NotesMark;
        NoteCard[] latest;
        try { latest = (await Task.Run(() => Desk.Ask<NoteList>("notes", new JsonObject { ["view"] = "all", ["limit"] = 3 })))!.Cards; }
        catch (EngineException e) { App.Main.Say(e.Message, InfoBarSeverity.Error); return; }
        // They have changed meanwhile: the newer ones are on their way.
        if (mark != notesMark) return;
        LatestNotes.ItemsSource = latest;
        NoNotes.Visibility = Show.If(latest.Length == 0);
        AllNotes.Visibility = Show.If(latest.Length > 0);
    }

    void DrawBattery(Device now)
    {
        Battery.Visibility = Show.If(now.Shown.Battery is not null && !now.Shown.Away);
        if (now.BatteryStatus is not { } battery) return;
        BatteryWords.Text = $"{battery.CurrentCharge}%";
        // Segoe's battery drawings go in steps of ten: E850 empty to E859, full E83F; charging E85A to E862, full EA93.
        var step = Math.Clamp((int)battery.CurrentCharge / 10, 0, 10);
        BatteryIcon.Glyph = (battery.IsCharging, step) switch
        {
            (true, 10) => "\uEA93",
            (false, 10) => "\uE83F",
            (true, _) => ((char)(0xE85A + Math.Min(step, 8))).ToString(),
            _ => ((char)(0xE850 + step)).ToString(),
        };
        BatteryIcon.Foreground = Show.Tone(battery.CurrentCharge < 15 ? "bad" : battery.CurrentCharge < 40 ? "warn" : "good", ActualTheme);
        ToolTipService.SetToolTip(Battery, now.Shown.Battery);
    }

    async void RunQuick(object sender, RoutedEventArgs e)
    {
        await ((QuickAction)((Button)sender).Tag).Press(XamlRoot, device!.Id);
    }

    async void OpenScreen(object sender, RoutedEventArgs e)
    {
        if (device!.Blocker("screen") is { } why) await Explain.Show(XamlRoot, why, device.Id);
        else ScreenWindow.Open(device.Id);
    }

    void Answer(object sender, bool allow)
    {
        var ask = (Ask)((Button)sender).Tag;
        After.Do("answer_ask", new JsonArray(ask.Device, ask.Key, allow));
    }

    void Allow(object sender, RoutedEventArgs e) => Answer(sender, true);
    void Refuse(object sender, RoutedEventArgs e) => Answer(sender, false);

    /// <summary>This computer's own needs are about no device.</summary>
    void Mend(object sender, RoutedEventArgs e)
    {
        Explain.Fix((Need)((Button)sender).Tag, null);
        Desk.Call("look");
    }

    void Ping(object sender, RoutedEventArgs e) => Desk.Send("SendPing", device!.Id);
    void Reconnect(object sender, RoutedEventArgs e) => Desk.Send("Reconnect", device!.Id);

    void ShowAddress(object sender, RoutedEventArgs e)
    {
        AddressRow.Visibility = Show.If(AddressRow.Visibility == Visibility.Collapsed);
        if (AddressRow.Visibility == Visibility.Visible) Address.Focus(FocusState.Programmatic);
    }

    void AddressKey(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != Windows.System.VirtualKey.Enter) return;
        e.Handled = true;
        DialAddress(sender, e);
    }

    void DialAddress(object sender, RoutedEventArgs e)
    {
        var typed = Address.Text.Trim();
        try
        {
            Desk.Send("DialAddress", device!.Id, typed);
            AddressNote.Text = $"Trying {typed}. This page changes by itself when the device answers.";
        }
        catch (EngineException problem)
        {
            AddressNote.Text = problem.Message;
            Address.Focus(FocusState.Programmatic);
        }
        AddressNote.Visibility = Visibility.Visible;
    }
    void SeeNotes(object sender, RoutedEventArgs e) => App.Main.Open("notes");
    void OpenNote(object sender, RoutedEventArgs e) => App.Main.Open("notes", (string)((Button)sender).Tag);
    void StartNote(object sender, RoutedEventArgs e) => App.Main.Open("notes", NotesPage.NewNote);
    void SeeNotifications(object sender, RoutedEventArgs e) => App.Main.Open("notifications");

    async void Unpair(object sender, RoutedEventArgs e)
    {
        var id = device!.Id;
        var sure = new Question($"Unpair {device.Name}?", "The two devices forget each other. You can pair them again at any time.", "Unpair");
        if (await Dialogs.Ask(XamlRoot, sure)) Desk.Send("Unpair", id);
    }

    async void Pick(object sender, RoutedEventArgs e) => await Files.Choose(device!);

    void DropOver(object sender, DragEventArgs e)
    {
        Files.Over(e, device!);
        if (e.AcceptedOperation != DataPackageOperation.None) DropWords.Text = "Let go to send";
    }

    void DropLeft(object sender, DragEventArgs e) => DropWords.Text = "Drop files here to send";

    async void Dropped(object sender, DragEventArgs e)
    {
        DropLeft(sender, e);
        await Files.Dropped(e, XamlRoot, device!);
    }
}
