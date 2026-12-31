using DeskLink.Engine;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.ApplicationModel.DataTransfer;
using Windows.Graphics.Imaging;
using Windows.Storage;
using Windows.Storage.Streams;

namespace DeskLink.Views.Notes;

/// <summary>Photos are kept in a note as they look, not as the camera saved them: turned upright, smaller, without where they were taken.</summary>
static class Photos
{
    const double LongEdge = 2560;

    /// <summary>A picture in a note, to be shown on a card; null when its bytes are not here.</summary>
    public static async Task<BitmapImage?> OfNote(string hash)
    {
        if (await Task.Run(() => (string?)Desk.Call("note_picture", hash)) is not { } bytes) return null;
        // As wide as a card on a screen of 200 %: the whole photo is not kept in memory.
        var picture = new BitmapImage { DecodePixelWidth = 840 };
        await picture.SetSourceAsync(new MemoryStream(Convert.FromBase64String(bytes)).AsRandomAccessStream());
        return picture;
    }

    /// <summary>The photo made light, as a new file; the path itself when it is no photo or cannot be read as one.</summary>
    public static async Task<string> Lighter(string path)
    {
        if (Path.GetExtension(path).ToLowerInvariant() is not (".jpg" or ".jpeg" or ".png" or ".webp" or ".bmp")) return path;
        try
        {
            using var from = await (await StorageFile.GetFileFromPathAsync(path)).OpenReadAsync();
            return await Write(from);
        }
        // The engine takes the file as it is, or says what is wrong with it.
        catch (Exception e) { Log.Write($"A photo was not made lighter: {e.Message}"); return path; }
    }

    /// <summary>A copied picture as a file.</summary>
    public static async Task<string> FromClipboard(DataPackageView data)
    {
        using var from = await (await data.GetBitmapAsync()).OpenReadAsync();
        return await Write(from);
    }

    static async Task<string> Write(IRandomAccessStream from)
    {
        var decoder = await BitmapDecoder.CreateAsync(from);
        var scale = Math.Min(1, LongEdge / Math.Max(decoder.PixelWidth, decoder.PixelHeight));
        var size = new BitmapTransform
        {
            ScaledWidth = (uint)Math.Max(1, decoder.PixelWidth * scale), ScaledHeight = (uint)Math.Max(1, decoder.PixelHeight * scale),
            InterpolationMode = BitmapInterpolationMode.Fant,
        };
        using var picture = await decoder.GetSoftwareBitmapAsync(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Straight, size,
            ExifOrientationMode.RespectExifOrientation, ColorManagementMode.ColorManageToSRgb);
        var seeThrough = decoder.BitmapAlphaMode != BitmapAlphaMode.Ignore && decoder.DecoderInformation.CodecId != BitmapDecoder.JpegDecoderId && SeeThrough(picture);
        var path = Path.Combine(Path.GetTempPath(), $"DeskLink-{Guid.NewGuid():N}{(seeThrough ? ".png" : ".jpg")}");
        using var file = File.Create(path);
        using var to = file.AsRandomAccessStream();
        var encoder = seeThrough
            ? await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, to)
            : await BitmapEncoder.CreateAsync(BitmapEncoder.JpegEncoderId, to, new BitmapPropertySet { ["ImageQuality"] = new(.85, Windows.Foundation.PropertyType.Single) });
        encoder.SetSoftwareBitmap(picture);
        await encoder.FlushAsync();
        return path;
    }

    static bool SeeThrough(SoftwareBitmap picture)
    {
        var bytes = new byte[4 * picture.PixelWidth * picture.PixelHeight];
        picture.CopyToBuffer(System.Runtime.InteropServices.WindowsRuntime.WindowsRuntimeBufferExtensions.AsBuffer(bytes));
        for (var alpha = 3; alpha < bytes.Length; alpha += 4) if (bytes[alpha] < 255) return true;
        return false;
    }
}
