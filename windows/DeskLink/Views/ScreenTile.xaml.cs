using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views;

public sealed partial class ScreenTile : Button
{
    public ScreenTile() => InitializeComponent();

    /// <summary>"Phone screen", "Computer screen"; and why it cannot be opened now, if it cannot.</summary>
    public void Say(string heading, string kind, string? why)
    {
        // A phone stands; a tablet and a computer lie.
        var stands = kind is "phone" or "";
        (Phone.Width, Phone.Height) = stands ? (104, 212) : (228, 158);
        Phone.CenterPoint = new((float)Phone.Width / 2, (float)Phone.Height / 2, 0);
        Phone.Margin = stands ? new(0, 30, 28, -60) : new(0, 34, -56, 0);
        Tall.Visibility = Theme.Show.If(stands);
        Heading.Text = heading;
        Words.Text = why ?? "See it and control it";
        Opens.Opacity = why is null ? 1 : .6;
        AutomationProperties.SetName(this, $"{heading}. {Words.Text}");
    }

    void Lift(object sender, RoutedEventArgs e)
    {
        if (!new Windows.UI.ViewManagement.UISettings().AnimationsEnabled) return;
        (Phone.Rotation, Phone.Translation) = (2, new(0, -10, 0));
    }

    void Rest(object sender, RoutedEventArgs e) => (Phone.Rotation, Phone.Translation) = (8, default);
}
