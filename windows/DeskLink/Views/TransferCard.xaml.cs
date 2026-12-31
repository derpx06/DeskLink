using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Theme;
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
        Motion.Glide(Bar, words.Part ?? 0);
        // Resting (paused, waiting), the words say why and the colour is quiet.
        Part.Text = words.Part is { } part ? $"{Math.Floor(part * 100)}%" : "";
        Part.Foreground = Show.Brush(words.State is null ? "DlAccentBrush" : "DlDimBrush", ActualTheme);
        Bar.Foreground = Show.Brush(words.State is null ? "DlAccentBrush" : "DlHintBrush", ActualTheme);
        Bar.Opacity = words.State is null ? 1 : .6;
        Line.Text = words.Pace.Length > 0 ? $"{words.Line} · {words.Pace}" : words.Line;
        AutomationProperties.SetName(Stop, $"Cancel {now.Name}");
        AutomationProperties.SetName(Bar, now.Name);
    }

    /// <summary>Makes <paramref name="list"/> show these, each in the card it already has.</summary>
    public static void Follow(Panel list, IReadOnlyCollection<Transfer> rows)
    {
        foreach (var gone in list.Children.Cast<TransferCard>().Where(card => rows.All(row => row.Id != card.Id)).ToList())
            list.Children.Remove(gone);
        foreach (var row in rows)
        {
            var card = list.Children.Cast<TransferCard>().FirstOrDefault(card => card.Id == row.Id);
            if (card is null)
            {
                list.Children.Add(card = new TransferCard());
                if (list.IsLoaded) Motion.Settle(card);
            }
            card.Draw(row);
        }
        // A line between them, none above the first.
        for (var at = 0; at < list.Children.Count; at++) ((TransferCard)list.Children[at]).Row.BorderThickness = new(0, at == 0 ? 0 : 1, 0, 0);
        list.Visibility = Show.If(rows.Count > 0);
    }

    void Cancel(object sender, RoutedEventArgs e)
    {
        if (row is not null) Desk.Send("CancelTransfer", row.DeviceId, row.Id);
    }
}
