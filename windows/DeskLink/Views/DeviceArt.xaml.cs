using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;

namespace DeskLink.Views;

public sealed partial class DeviceArt : UserControl
{
    public static readonly DependencyProperty KindProperty = DependencyProperty.Register(
        nameof(Kind), typeof(string), typeof(DeviceArt), new PropertyMetadata("phone", (art, _) => ((DeviceArt)art).Bindings.Update()));

    public DeviceArt() => InitializeComponent();

    /// <summary>The device's type as it says it itself: "phone", "tablet", "laptop", "desktop", "tv".</summary>
    public string Kind { get => (string)GetValue(KindProperty); set => SetValue(KindProperty, value); }
    /// <summary>The line's width in a 120-wide drawing: small drawings need a wider one.</summary>
    public double Line { get; set; } = 6;

    // The Linux app's own drawings (ui_kit/device_art.rs).
    Geometry Outline => (Geometry)XamlBindingHelper.ConvertValue(typeof(Geometry), Kind.ToLowerInvariant() switch
    {
        "tablet" => "M20 22h80a6 6 0 0 1 6 6v64a6 6 0 0 1-6 6H20a6 6 0 0 1-6-6V28a6 6 0 0 1 6-6z M52 88h16",
        "laptop" => "M24 28h72a4 4 0 0 1 4 4v46H20V32a4 4 0 0 1 4-4z M10 90h100l-6 6H16z",
        "desktop" or "computer" => "M18 20h84a4 4 0 0 1 4 4v52a4 4 0 0 1-4 4H18a4 4 0 0 1-4-4V24a4 4 0 0 1 4-4z M60 80v14 M42 100h36",
        "tv" or "television" => "M12 22h96a4 4 0 0 1 4 4v52a4 4 0 0 1-4 4H12a4 4 0 0 1-4-4V26a4 4 0 0 1 4-4z M40 98h40 M60 82v16",
        _ => "M38 12h44a6 6 0 0 1 6 6v84a6 6 0 0 1-6 6H38a6 6 0 0 1-6-6V18a6 6 0 0 1 6-6z M52 98h16",
    });
}
