using DeskLink.Engine;
using DeskLink.Model;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views;

/// <summary>One file on its way, updated in place so the bar never flickers and Cancel stays under the pointer.</summary>
public sealed partial class TransferCard : UserControl
{
    Transfer? row;

    public TransferCard() => InitializeComponent();

    public string Id => row?.Id ?? "";

    public void Draw(Transfer now)
    {
        row = now;
        var words = now.Shown;
        What.Text = now.Name;
        Way.Glyph = now.Incoming ? "\uE896" : "\uE898";
        Bar.IsIndeterminate = words.Part is null;
        Bar.Value = words.Part ?? 0;
        Bar.ShowPaused = words.State is not null && !now.Preparing;
        Part.Text = words.State ?? (words.Part is { } part ? $"{Math.Floor(part * 100)}%" : "");
        Line.Text = words.Pace.Length > 0 ? $"{words.Line} · {words.Pace}" : words.Line;
        AutomationProperties.SetName(Stop, $"Cancel {now.Name}");
        AutomationProperties.SetName(Bar, now.Name);
    }

    void Cancel(object sender, RoutedEventArgs e)
    {
        if (row is not null) Desk.Send("CancelTransfer", row.DeviceId, row.Id);
    }
}
