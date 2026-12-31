using System.Text;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;

namespace DeskLink.Pages;

/// <summary>
/// The code and the devices near. The question "is this the same code?" is asked by the main window (see
/// <see cref="Shell.PairQuestion"/>), because a device may ask to pair while any page is shown.
/// </summary>
public sealed partial class PairPage : Page
{
    readonly System.Collections.ObjectModel.ObservableCollection<DeviceEntry> rows = [];
    string? drawn;
    string near = "";

    public PairPage()
    {
        InitializeComponent();
        Devices.ItemsSource = rows;
        Loaded += (_, _) =>
        {
            Back.Visibility = Show.If(Frame.CanGoBack);
            Desk.Changed += Draw;
            App.Main.AppWindow.Changed += Seen;
            Desk.Send("StartQrPairing");
            Desk.Send("Discover");
            Draw();
        };
        Unloaded += (_, _) =>
        {
            Desk.Changed -= Draw;
            App.Main.AppWindow?.Changed -= Seen; // none any more as DeskLink ends
            Desk.Send("CancelQrPairing");
        };
    }

    /// <summary>No code works that nobody can see: with the window closed there is none.</summary>
    static void Seen(Microsoft.UI.Windowing.AppWindow window, Microsoft.UI.Windowing.AppWindowChangedEventArgs now)
    {
        if (now.DidVisibilityChange) Desk.Send(window.IsVisible ? "StartQrPairing" : "CancelQrPairing");
    }

    void Draw()
    {
        var code = Desk.State.PairingCode;
        // A code lasts a few minutes; the page always shows one that works.
        if (code is null && drawn is not null && App.Main.AppWindow.IsVisible) Desk.Send("StartQrPairing");
        if (code != drawn && code is not null) Code.Data = Squares(code);
        Making.IsActive = code is null;
        Code.Opacity = code is null ? 0 : 1;
        drawn = code;

        var devices = Desk.State.Devices.Where(device => !device.Trusted).ToList();
        var ids = string.Join(" ", devices.Select(device => $"{device.Id}{device.Status}{device.Name}"));
        if (ids != near) rows.Follow(devices, device => device.Id, (key, device) => new(key, device));
        near = ids;
        Nobody.Visibility = Show.If(devices.Count == 0);
    }

    /// <summary>The code's dark squares as one shape, with the quiet edge the standard asks for given by the card.</summary>
    static Geometry Squares(string text)
    {
        var qr = Desk.Call("qr", text)!;
        var (side, dark) = ((int)qr["side"]!, (string)qr["dark"]!);
        var path = new StringBuilder("F1");
        for (var at = 0; at < dark.Length; at++)
        {
            if (dark[at] == '1') path.Append($"M{at % side} {at / side}h1v1h-1z");
        }
        return (Geometry)XamlBindingHelper.ConvertValue(typeof(Geometry), path.ToString());
    }

    void Ask(object sender, RoutedEventArgs e) => Desk.Send("RequestPair", (string)((Button)sender).Tag);

    void GoBack(object sender, RoutedEventArgs e)
    {
        if (Frame.CanGoBack) Frame.GoBack();
    }
}
