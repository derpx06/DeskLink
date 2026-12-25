using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Theme;
using DeskLink.Views;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;

namespace DeskLink.Pages;

/// <summary>What moves now, what failed, and what came and went.</summary>
public sealed partial class FilesPage : Page
{
    /// <summary>Kept while the app runs, so the page is as it was left.</summary>
    static bool asList;

    /// <summary>Four looks a second while something moves; the state comes about once.</summary>
    readonly DispatcherTimer follow = new() { Interval = TimeSpan.FromMilliseconds(250) };
    /// <summary>"5 min ago" becomes "6 min ago".</summary>
    readonly DispatcherTimer minute = new() { Interval = TimeSpan.FromMinutes(1) };
    Device? device;
    string filter = "all", listed = "", drawn = "";

    public FilesPage()
    {
        InitializeComponent();
        follow.Tick += (_, _) => Follow();
        minute.Tick += (_, _) => { listed = ""; Draw(); };
        Loaded += (_, _) => { Desk.Changed += Draw; minute.Start(); ShowView(); Draw(); };
        Unloaded += (_, _) => { Desk.Changed -= Draw; minute.Stop(); follow.Stop(); };
    }

    void Draw()
    {
        if (Desk.Current is not { } now) return;
        device = now;
        DrawMoving(Desk.State.Transfers);
        Bucket.Draw(now);
        var failed = (Desk.State.Failures ?? []).Where(failure => failure.DeviceId == now.Id).ToList();
        if (Failed.ItemsSource is not List<Failure> before || !before.SequenceEqual(failed)) Failed.ItemsSource = failed;
        Failed.Visibility = Show.If(failed.Count > 0);
        var mark = $"{now.Id} {filter} {Desk.State.FilesMark}";
        if (mark != listed) { listed = mark; List(now); }
    }

    void Follow()
    {
        try { DrawMoving(Desk.Call("transfers").Deserialize(Wire.Default.TransferArray) ?? []); }
        catch (EngineException e) { Log.Write(e.Message); }
    }

    void DrawMoving(Transfer[] all)
    {
        var rows = all.Where(row => row.DeviceId == device!.Id || row.DeviceId.Length == 0).ToList();
        foreach (var gone in Moving.Children.Cast<TransferCard>().Where(card => rows.All(row => row.Id != card.Id)).ToList())
            Moving.Children.Remove(gone);
        foreach (var row in rows)
        {
            var card = Moving.Children.Cast<TransferCard>().FirstOrDefault(card => card.Id == row.Id);
            if (card is null) Moving.Children.Add(card = new TransferCard());
            card.Draw(row);
        }
        Moving.Visibility = Show.If(rows.Count > 0);
        if (rows.Count > 0 && !Desk.Pretending) follow.Start(); else follow.Stop();
    }

    /// <summary>Reads the history away from this thread: a file on a network drive that sleeps can take seconds to look at.</summary>
    async void List(Device of)
    {
        var mark = listed;
        History history;
        try
        {
            var asked = new JsonArray(of.Id, of.Name, filter);
            history = (await Task.Run(() => Desk.Call("files", asked))).Deserialize(Wire.Default.History)!;
        }
        catch (EngineException e) { App.Main.Say(e.Message); return; }
        if (mark != listed) return; // another device or filter was chosen meanwhile
        if (Filters.Items.Count == 0)
            foreach (var chip in history.Filters)
                Filters.Items.Add(new SelectorBarItem { Text = chip.Label, Tag = chip.Id, IsSelected = chip.Id == filter });
        Controls.Visibility = Show.If(history.Any);
        // The same list again would take the focus and the pointer from a file in use.
        var now = JsonSerializer.Serialize(history, Wire.Default.History);
        if (now == drawn) return;
        drawn = now;
        Cards.ItemsSource = Rows.ItemsSource = history.Files;
        (EmptyTitle.Text, EmptyWords.Text) = (history.Empty.Title, history.Empty.Words);
        Empty.Visibility = Show.If(history.Files.Length == 0);
        ShowView();
    }

    void Filter(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        if (sender.SelectedItem?.Tag is not string chosen || chosen == filter) return;
        filter = chosen;
        Draw();
    }

    void SwitchView(object sender, RoutedEventArgs e)
    {
        asList = !asList;
        ShowView();
    }

    void ShowView()
    {
        Cards.Visibility = Show.Unless(asList || Empty.Visibility == Visibility.Visible);
        Rows.Visibility = Show.If(asList && Empty.Visibility != Visibility.Visible);
        var to = asList ? "Show as cards" : "Show as a list";
        ViewGlyph.Glyph = asList ? "\uF0E2" : "\uEA37";
        ToolTipService.SetToolTip(View, to);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(View, to);
    }

    /// <summary>As many cards as fit, together as wide as the page.</summary>
    void Fit(object sender, SizeChangedEventArgs e)
    {
        const double least = 200;
        if (Cards.ItemsPanelRoot is ItemsWrapGrid grid) grid.ItemWidth = Math.Floor(e.NewSize.Width / Math.Max(1, Math.Floor(e.NewSize.Width / least)));
    }

    void OpenFile(object sender, ItemClickEventArgs e)
    {
        var file = (HistoryFile)e.ClickedItem;
        if (file.Here) Files.Open(file.Path);
        else App.Main.Say($"{file.Name} was moved or deleted.");
    }

    void More(object sender, RoutedEventArgs e) => Menu((HistoryFile)((Button)sender).Tag).ShowAt((Button)sender);

    /// <summary>A right click, a long press, or the menu key.</summary>
    void FileMenu(UIElement sender, ContextRequestedEventArgs e)
    {
        var on = (FrameworkElement)e.OriginalSource;
        if (((on as SelectorItem)?.Content ?? on.DataContext) is not HistoryFile file) return;
        e.Handled = true;
        if (e.TryGetPosition(on, out var at)) Menu(file).ShowAt(on, at);
        else Menu(file).ShowAt(on);
    }

    MenuFlyout Menu(HistoryFile file)
    {
        var menu = new MenuFlyout();
        void Add(string words, string glyph, Action run)
        {
            var item = new MenuFlyoutItem { Text = words, Icon = new FontIcon { Glyph = glyph } };
            item.Click += (_, _) => run();
            menu.Items.Add(item);
        }
        if (file.Here)
        {
            Add("Open", "\uE8E5", () => Files.Open(file.Path));
            Add("Show in folder", "\uE838", () => Files.ShowInFolder(file.Path));
            Add("Copy", "\uE8C8", () =>
            {
                var data = new DataPackage { RequestedOperation = DataPackageOperation.Copy };
                Files.Carry(data, file.Path);
                Clipboard.SetContent(data);
            });
            Add(file.Incoming ? $"Send to {device!.Name}" : "Send again", "\uE898", () => Files.Send(device!, [file.Path]));
            menu.Items.Add(new MenuFlyoutSeparator());
        }
        Add("Remove from this list", "\uE711", () =>
        {
            Desk.Call("unlist_file", new JsonArray(device!.Id, file.Ts, file.Path));
            listed = "";
            Draw();
        });
        return menu;
    }

    void TakeAlong(object sender, DragItemsStartingEventArgs e)
    {
        var paths = e.Items.Cast<HistoryFile>().Where(file => file.Here).Select(file => file.Path).ToArray();
        e.Cancel = paths.Length == 0;
        e.Data.RequestedOperation = DataPackageOperation.Copy;
        Files.Carry(e.Data, paths);
    }

    void Again(object sender, RoutedEventArgs e) => Settle(sender, true);
    void Dismiss(object sender, RoutedEventArgs e) => Settle(sender, false);
    static void Settle(object sender, bool again)
    {
        Desk.Call("settle_failure", new JsonArray((string)((Button)sender).Tag, again));
        Desk.Call("look");
    }

    void OpenReceived(object sender, RoutedEventArgs e) => Files.OpenReceived();
    void Over(object sender, DragEventArgs e) { if (device is not null) Files.Over(e, device); }
    async void Dropped(object sender, DragEventArgs e) { if (device is not null) await Files.Dropped(e, XamlRoot, device); }
}
