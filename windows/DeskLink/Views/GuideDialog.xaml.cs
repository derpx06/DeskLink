using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace DeskLink.Views;

/// <summary>What DeskLink can do, and how to start each one.</summary>
public sealed partial class GuideDialog : ContentDialog
{
    /// <summary>The button that was pressed: done once the guide is gone, as there is one dialog at a time.</summary>
    JsonArray? chosen;

    GuideDialog(Guide guide)
    {
        InitializeComponent();
        (Title, Line.Text, Cards.ItemsSource) = (guide.Title, guide.Line, guide.Cards);
    }

    public static async Task Open(XamlRoot root)
    {
        var dialog = new GuideDialog(Desk.Ask<Guide>("guide", Desk.Current?.Id)!) { XamlRoot = root };
        await Dialogs.Show(dialog);
        if (dialog.chosen is { } press) After.Do("guide_press", press);
    }

    void Press(object sender, RoutedEventArgs e)
    {
        var button = (Button)sender;
        var card = (string)((FrameworkElement)VisualTreeHelper.GetParent(button)).Tag;
        chosen = new JsonArray(Desk.Current?.Id, card, (string)button.Content);
        Hide();
    }
}
