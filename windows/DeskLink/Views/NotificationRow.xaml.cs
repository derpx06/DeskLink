using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace DeskLink.Views;

/// <summary>One notification of the current device, with what can be done with it.</summary>
public sealed partial class NotificationRow : UserControl
{
    static readonly DeviceNotification Nothing = new("", "", "", "", false, null, [], 0, null);
    DeviceNotification item = Nothing;

    public NotificationRow() => InitializeComponent();

    public DeviceNotification Item
    {
        get => item;
        // A repeater's row is used again for the next one.
        set { item = value ?? Nothing; Answer.Visibility = Visibility.Collapsed; Words.Text = ""; Bindings.Update(); }
    }

    string Initial => item.AppName.Length > 0 ? char.ToUpper(item.AppName[0]).ToString() : "";
    string From => item.Time > 0 ? $"{item.AppName} · {When.Ago(item.Time)}" : item.AppName;

    void OpenAnswer(object sender, RoutedEventArgs e)
    {
        Answer.Visibility = Visibility.Visible;
        Words.Focus(FocusState.Programmatic);
    }

    void Typed(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == Windows.System.VirtualKey.Enter) Reply(sender, e);
        if (e.Key == Windows.System.VirtualKey.Escape) Answer.Visibility = Visibility.Collapsed;
    }

    void Reply(object sender, RoutedEventArgs e)
    {
        if (Words.Text.Trim() is not { Length: > 0 } words || Desk.Current is not { } device) return;
        Desk.Send("ReplyNotification", device.Id, item.RequestReplyId, words);
        Answer.Visibility = Visibility.Collapsed;
    }

    void Dismiss(object sender, RoutedEventArgs e)
    {
        if (Desk.Current is { } device) Desk.Send("DismissNotification", device.Id, item.Id);
    }
}
