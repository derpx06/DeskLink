using System.Collections.ObjectModel;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Pages;

/// <summary>The device's notifications by app, the app with the newest first.</summary>
public sealed partial class NotificationsPage : Page
{
    /// <summary>More than this many are not cleared without asking.</summary>
    const int ClearsWithoutAsking = 5;

    readonly ObservableCollection<NotificationEntry> rows = [];
    Device? device;
    int filter;

    public NotificationsPage()
    {
        InitializeComponent();
        List.ItemsSource = rows;
        Motion.Settles(List, rows);
        Loaded += (_, _) => { Desk.Changed += Draw; Draw(); };
        Unloaded += (_, _) => Desk.Changed -= Draw;
    }

    IEnumerable<DeviceNotification> Shown => device!.Notifications.Where(item => filter switch
    {
        1 => item.RequestReplyId is not null,
        2 => item.RequestReplyId is null,
        _ => true,
    });

    void Draw()
    {
        if (Desk.Current is not { Notices: { } notices } now) return;
        device = now;
        var groups = notices.Here ? Shown.GroupBy(item => item.Shown.App).ToList() : [];
        var listed = groups.SelectMany((app, nth) => app.Select((item, at) =>
            // One alone needs no heading: its row names the app. After a group it stands apart, or it would read as one of them.
            new ListedNotification(item, at == 0 && app.Count() > 1 ? app.Key : null, app.Count(),
                app.Count() == 1 && nth > 0 && groups[nth - 1].Count() > 1))).ToList();
        rows.Follow(listed, row => row.Item.Id, (key, row) => new(key, row));

        Line.Text = notices.Line;
        Here.Text = $"Show {now.Name}'s notifications here";
        Here.IsChecked = notices.Here;
        Filters.Visibility = Show.If(notices.Here && now.Notifications.Length > 0);
        Clear.Visibility = Show.If(listed.Any(row => row.Item.IsClearable));
        Clear.Content = filter == 0 ? "Clear all" : "Clear these";
        Clear.Opacity = now.FeatureTransportReady ? 1 : .55;

        Empty.Visibility = Show.If(listed.Count == 0);
        if (!notices.Here)
            Empty.Say($"Notifications from {now.Name} are off", "They stay on the device and are not shown on this computer.", "Show them here", () => SetHere(true));
        else if (filter == 0 && notices.Step is { } step)
            Empty.Say(step.Title, step.Detail, step.Button, () => Explain.Fix(step, now.Id));
        else
            Empty.Say(notices.Empty[filter].Title, notices.Empty[filter].Words);
    }

    void Filter(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        filter = Math.Max(0, sender.Items.IndexOf(sender.SelectedItem));
        Draw();
    }

    void SetHere(bool here) => Desk.Send("SetShowNotifications", device!.Id, here);
    void ShowHere(object sender, RoutedEventArgs e) => SetHere(Here.IsChecked);
    void Refresh(object sender, RoutedEventArgs e) => Desk.Send("RequestNotifications", device!.Id);
    void ClearShown(object sender, RoutedEventArgs e) => Dismiss(Shown);
    void ClearApp(object sender, RoutedEventArgs e) => Dismiss(Shown.Where(item => item.Shown.App == (string)((FrameworkElement)sender).Tag));

    async void Dismiss(IEnumerable<DeviceNotification> which)
    {
        var (from, ids) = (device!, which.Where(item => item.IsClearable).Select(item => item.Id).ToList());
        if (!from.FeatureTransportReady)
        {
            App.Main.Say($"This works again once {from.Name} is back.");
            return;
        }
        if (ids.Count > ClearsWithoutAsking && !await Dialogs.Ask(XamlRoot,
            new($"Clear {ids.Count} notifications?", $"They are cleared on {from.Name} too.", "Clear"))) return;
        foreach (var id in ids) Desk.Send("DismissNotification", from.Id, id);
        App.Main.Say($"Cleared {ids.Count} on {from.Name}");
    }
}
