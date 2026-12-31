using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace DeskLink.Views.People;

/// <summary>A number to call: typed, pressed, or found by a contact's name.</summary>
public sealed partial class DialPad : UserControl
{
    /// <summary>A number was chosen to be called; what comes next is the question.</summary>
    public event Action? Done;

    string? device;

    public DialPad()
    {
        InitializeComponent();
        foreach (var (key, at) in "123456789*0#".Select((key, at) => (key.ToString(), at)))
        {
            // The device would run these as codes.
            var code = key is "*" or "#";
            var button = new Button { Content = key, FontSize = 20, Height = 48, HorizontalAlignment = HorizontalAlignment.Stretch, IsTabStop = false, Opacity = code ? .45 : 1 };
            button.Click += (_, _) => { if (code) App.Main.Say("Codes cannot be dialled from the computer"); else Put(Typed.Text + key); };
            Grid.SetRow(button, at / 3);
            Grid.SetColumn(button, at % 3);
            Keys.Children.Add(button);
        }
        Loaded += (_, _) => { device = Desk.Current?.Id; Typed.Text = ""; Offer(); Typed.Focus(FocusState.Programmatic); };
    }

    void Put(string number)
    {
        if (number.Length > Typed.MaxLength) return;
        Typed.Text = number;
        Typed.SelectionStart = number.Length;
    }

    void Offer()
    {
        if (device is null || Desk.Pretending) return;
        var typed = Typed.Text.Trim();
        var offer = Desk.Ask<DialPadOffer>("dial_pad", new JsonArray(device, typed))!;
        // The number itself, whole, needs no offer.
        Found.ItemsSource = offer.Found.Where(match => match.Number != typed).ToList();
        Recent.ItemsSource = offer.Recent;
        Recents.Visibility = Show.If(typed.Length == 0 && offer.Recent.Length > 0);
        Call.IsEnabled = typed.Length > 0;
    }

    void Go(string number)
    {
        // A name was typed: its number first, to be seen before it is called.
        if (!number.Any(char.IsAsciiDigit) && (Found.ItemsSource as List<DialMatch>)?.FirstOrDefault() is { } match) { Put(match.Number); return; }
        if (device is null || number.Trim().Length == 0) return;
        Done?.Invoke();
        After.Do("dial_typed", new JsonArray(device, number.Trim()));
    }

    void Type(object sender, TextChangedEventArgs e) => Offer();
    void Pick(object sender, RoutedEventArgs e) => Put((string)((Button)sender).Tag);
    void Again(object sender, RoutedEventArgs e) => Go((string)((Button)sender).Tag);
    void Dial(object sender, RoutedEventArgs e) => Go(Typed.Text);

    void Enter(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != Windows.System.VirtualKey.Enter) return;
        e.Handled = true;
        Go(Typed.Text);
    }

    void Forget(object sender, RoutedEventArgs e)
    {
        Desk.Call("dial_forget", device);
        Offer();
    }
}
