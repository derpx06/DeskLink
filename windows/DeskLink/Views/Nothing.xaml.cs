using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views;

/// <summary>A place with nothing in it yet: what will be here, and at most one button.</summary>
public sealed partial class Nothing : UserControl
{
    Action? press;

    public Nothing() => InitializeComponent();

    public string Glyph { set => Picture.Glyph = value; }

    public void Say(string title, string words, string? button = null, Action? pressed = null)
    {
        (Heading.Text, Words.Text, Button.Content, press) = (title, words, button, pressed);
        Button.Visibility = Show.IfAny(button);
    }

    void Pressed(object sender, RoutedEventArgs e) => press?.Invoke();
}
