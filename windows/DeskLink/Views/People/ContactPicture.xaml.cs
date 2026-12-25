using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Graphics.Imaging;
using Windows.UI;

namespace DeskLink.Views.People;

/// <summary>A contact's photo, or the initials on the colour its name always has.</summary>
public sealed partial class ContactPicture : UserControl
{
    /// <summary>The Linux app's six (tokens.rs, dl_av): white on each is 4.5:1 or better.</summary>
    static readonly Color[] Colours = [Of(0x266741), Of(0x39588A), Of(0x7D415F), Of(0x644A80), Of(0x784E14), Of(0x525864)];
    /// <summary>A few kilobytes of JPEG can claim gigapixels.</summary>
    const ulong MostPixels = 4_000_000;

    ContactFace? shown;

    public ContactPicture()
    {
        InitializeComponent();
        ActualThemeChanged += (_, _) => { if (shown is not null) Tint(shown); };
    }

    void Tint(ContactFace face) => Disc.Fill = face.Initials is null ? Theme.Show.Brush("DlRaisedOverBrush", ActualTheme) : new SolidColorBrush(Colours[face.Slot % Colours.Length]);

    static Color Of(int rgb) => Color.FromArgb(255, (byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb);

    public ContactFace? Face
    {
        get => shown;
        set
        {
            if (shown == value) return;
            shown = value;
            if (value is not null) Draw(value);
        }
    }

    void Draw(ContactFace face)
    {
        Letters.Text = face.Initials ?? "";
        Nobody.Visibility = Theme.Show.If(face.Initials is null);
        Tint(face);
        Photo.Fill = null;
        if (face.Photo && Desk.Current is { } device) Fetch(device.Id, face);
    }

    async void Fetch(string device, ContactFace face)
    {
        try
        {
            var with = new JsonArray(device, face.Uid);
            if (await Task.Run(() => (string?)Desk.Call("contact_photo", with)) is not { } jpeg) return;
            using var bytes = new MemoryStream(Convert.FromBase64String(jpeg)).AsRandomAccessStream();
            var size = await BitmapDecoder.CreateAsync(bytes);
            if ((ulong)size.PixelWidth * size.PixelHeight > MostPixels) return;
            bytes.Seek(0);
            var picture = new BitmapImage { DecodePixelWidth = 192 };
            await picture.SetSourceAsync(bytes);
            // The row may show another contact by now.
            if (ReferenceEquals(shown, face)) Photo.Fill = new ImageBrush { ImageSource = picture, Stretch = Stretch.UniformToFill };
        }
        catch (Exception e) { Log.Write($"A contact's photo could not be read: {e.Message}"); }
    }

    void Fit(object sender, SizeChangedEventArgs e) => Letters.FontSize = Nobody.FontSize = e.NewSize.Height * .38;
}
