using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace DeskLink.Views;

/// <summary>One notification of the current device, with what can be done with it.</summary>
public sealed partial class NotificationRow : UserControl
{
    static readonly DeviceNotification Nothing = new("", false, null, [], null, new("", "", "", ""));
    /// <summary>Replies begun and not sent, by notification: they outlive the row, which is used again for others.</summary>
    static readonly Dictionary<string, string> Drafts = [];

    DeviceNotification item = Nothing;

    public NotificationRow()
    {
        InitializeComponent();
        SizeChanged += (_, _) => Bindings.Update();
    }

    /// <summary>The three newest, and any that is being answered: newer ones must not take the words from under the person.</summary>
    public static List<ListedNotification> Newest(Device from) =>
        [.. from.Notifications.Where((one, at) => at < 3 || Drafts.ContainsKey(one.Id)).Select(one => new ListedNotification(one, null, 1))];

    /// <summary>With the device's own buttons and room for all the words.</summary>
    public bool Full { get; set; }

    public DeviceNotification Item
    {
        get => item;
        set
        {
            var before = item;
            item = value ?? Nothing;
            Bindings.Update();
            if (before.AppIcon != item.AppIcon || before.Shown.App != item.Shown.App) Icon.Show(item.Shown.App, item.AppIcon);
            ReplyButton.Visibility = Show.If(item.RequestReplyId is not null);
            DismissButton.Visibility = Show.If(item.IsClearable);
            AutomationProperties.SetName(ReplyButton, Show.Of("Reply", item.Shown.Title));
            AutomationProperties.SetName(DismissButton, Show.Of("Dismiss", item.Shown.Title));
            if (!before.Actions.SequenceEqual(item.Actions)) Actions.ItemsSource = Full ? item.Actions : null;
            Actions.Visibility = Show.If(Full && item.Actions.Length > 0);
            AutomationProperties.SetName(this, $"{item.Shown.App}: {item.Shown.Title}. {item.Shown.Words}. {item.Shown.When}");
            if (before.Id == item.Id) return;
            Words.MaxLines = 2;
            var draft = Drafts.GetValueOrDefault(item.Id);
            Reply.Text = draft ?? "";
            Reply.PlaceholderText = $"Reply to {item.Shown.Title}";
            Answer.Visibility = Show.If(draft is not null);
        }
    }

    string From => string.Join(" · ", new[] { item.Shown.App == item.Shown.Title || ActualWidth < 400 ? "" : item.Shown.App, item.Shown.When }.Where(words => words.Length > 0));
    /// <summary>The title gives way before the app and the time do.</summary>
    double TitleRoom => Math.Max(ActualWidth * .45, ActualWidth - 330);

    void Unfold(object sender, TappedRoutedEventArgs e) => Words.MaxLines = Words.MaxLines == 0 ? 2 : 0;

    void OpenAnswer(object sender, RoutedEventArgs e)
    {
        Answer.Visibility = Visibility.Visible;
        Drafts.TryAdd(item.Id, "");
        Reply.Focus(FocusState.Programmatic);
    }

    void CloseAnswer()
    {
        Drafts.Remove(item.Id);
        Answer.Visibility = Visibility.Collapsed;
        Reply.Text = "";
        Focus(FocusState.Programmatic);
    }

    void Drafted(object sender, TextChangedEventArgs e)
    {
        if (Drafts.ContainsKey(item.Id)) Drafts[item.Id] = Reply.Text;
    }

    void Typed(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter) Send(sender, e);
        else if (e.Key == VirtualKey.Escape) CloseAnswer();
        else return;
        e.Handled = true;
    }

    void Pressed(object sender, KeyRoutedEventArgs e)
    {
        // Only for the row itself: the keys of its text field and buttons are theirs.
        if (!ReferenceEquals(e.OriginalSource, this)) return;
        e.Handled = true;
        if (e.Key is VirtualKey.Delete or VirtualKey.Back or VirtualKey.E && item.IsClearable) Dismiss(sender, e);
        else if (e.Key is VirtualKey.Enter or VirtualKey.R && item.RequestReplyId is not null) OpenAnswer(sender, e);
        else if (e.Key == VirtualKey.Space) Words.MaxLines = Words.MaxLines == 0 ? 2 : 0;
        else e.Handled = false;
    }

    void Send(object sender, RoutedEventArgs e)
    {
        if (Reply.Text.Trim() is not { Length: > 0 } words || !Reaches(out var device)) return;
        Desk.Send("ReplyNotification", device.Id, item.RequestReplyId, words);
        CloseAnswer();
    }

    void Act(object sender, RoutedEventArgs e)
    {
        if (Reaches(out var device)) Desk.Send("TriggerNotificationAction", device.Id, item.Id, (string)((Button)sender).Content);
    }

    void Dismiss(object sender, RoutedEventArgs e)
    {
        if (Reaches(out var device)) Desk.Send("DismissNotification", device.Id, item.Id);
    }

    /// <summary>All of these go to the device. While it is away its list can be read, and the words typed stay.</summary>
    static bool Reaches(out Device device)
    {
        device = Desk.Current!;
        if (device is { FeatureTransportReady: true }) return true;
        App.Main.Say($"This works again once {device?.Name} is back.");
        return false;
    }
}
