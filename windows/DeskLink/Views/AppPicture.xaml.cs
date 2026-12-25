using DeskLink.Engine;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;

namespace DeskLink.Views;

/// <summary>An app's icon as the device sent it, else its first letter.</summary>
public sealed partial class AppPicture : UserControl
{
    /// <summary>By the icon's hash, for as long as the program runs: there are as many as the person has apps that notify.</summary>
    static readonly Dictionary<string, BitmapImage> Known = [];

    string shown = "";

    public AppPicture() => InitializeComponent();

    public async void Show(string app, string? icon)
    {
        Letter.Text = app.Length > 0 ? char.ToUpper(app[0]).ToString() : "";
        shown = icon ?? "";
        Picture.Source = null;
        if (icon is null) return;
        if (!Known.TryGetValue(icon, out var picture))
        {
            if ((string?)Desk.Call("app_icon", icon) is not { } png) return;
            picture = new BitmapImage { DecodePixelWidth = 80 };
            try { await picture.SetSourceAsync(new MemoryStream(Convert.FromBase64String(png)).AsRandomAccessStream()); }
            catch (Exception e) { Log.Write($"An app's icon could not be read: {e.Message}"); return; }
            Known[icon] = picture;
        }
        // The row may show another app by now.
        if (shown == icon) Picture.Source = picture;
    }
}
