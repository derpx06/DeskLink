using DeskLink.Model;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Storage;
using Windows.Storage.FileProperties;

namespace DeskLink.Views;

/// <summary>What a file looks like: Explorer's own picture of it, else a drawing of its kind.</summary>
public sealed partial class FilePicture : UserControl
{
    public FilePicture() => InitializeComponent();

    public double GlyphSize { get; set; } = 40;

    HistoryFile? file;

    public HistoryFile? File
    {
        get => file;
        set
        {
            if (file?.Path == value?.Path && file?.Here == value?.Here) return;
            file = value;
            Picture.Source = null;
            Kind.Glyph = Files.Glyph(value?.Kind ?? "");
            if (value is { Here: true, Kind: "image" or "video" or "pdf" or "document" }) Load(value.Path);
        }
    }

    async void Load(string path)
    {
        try
        {
            var from = await StorageFile.GetFileFromPathAsync(path);
            using var picture = await from.GetThumbnailAsync(ThumbnailMode.SingleItem, 320);
            // Without a picture Windows gives the program's icon: our drawing is calmer.
            if (picture is not { Type: ThumbnailType.Image }) return;
            var bitmap = new BitmapImage();
            await bitmap.SetSourceAsync(picture);
            // A list's row is used again for another file while this one was read.
            if (file?.Path == path) Picture.Source = bitmap;
        }
        catch (Exception e) { Log.Write($"No picture of a file: {e.Message}"); }
    }
}
