using System.Text.Json;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace DeskLink.Views.Settings;

/// <summary>What works on this computer, and what is missing for the rest.</summary>
public sealed partial class CheckDialog : ContentDialog
{
    string report = "";

    CheckDialog()
    {
        InitializeComponent();
        IsPrimaryButtonEnabled = false;
        Loaded += (_, _) => Look();
    }

    public static async Task Open(XamlRoot root) => await Dialogs.Show(new CheckDialog { XamlRoot = root });

    async void Look()
    {
        var checks = await Task.Run(() => Desk.Call("check").Deserialize(Wire.Default.Checks)!);
        (Rows.ItemsSource, report) = (checks.Rows, checks.Report);
        Looking.Visibility = Visibility.Collapsed;
        Scroll.Visibility = Visibility.Visible;
        IsPrimaryButtonEnabled = true;
    }

    void Copy(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        // It stays open: there may be more to read.
        args.Cancel = true;
        After.Copy(report);
        PrimaryButtonText = "Copied";
    }

    public static string Picture(string tone) => tone switch { "good" => "\uE73E", "warn" => "\uE7BA", _ => "\uE711" };
    public static Brush Tint(string tone) => Show.Tone(tone, ((FrameworkElement)App.Main.Content).ActualTheme);
}
