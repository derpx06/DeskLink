using DeskLink.Engine;
using DeskLink.Model;
using Windows.Media;
using Windows.Storage;
using Windows.Storage.Streams;

namespace DeskLink.Shell;

/// <summary>
/// What plays on a device, in Windows' own media controls: over the volume, on the lock screen, and under the keyboard's
/// media keys. The engine leaves DeskLink's own entry out of what it tells the devices of this computer's players.
/// </summary>
static class MediaKeys
{
    static SystemMediaTransportControls? controls;
    static (string Device, MediaStatus Media)? shown;
    static string? cover;

    public static void Follow(MainWindow window)
    {
        try { controls = SystemMediaTransportControlsInterop.GetForWindow(WinRT.Interop.WindowNative.GetWindowHandle(window)); }
        // Windows without its media parts (an "N" edition): the app has its own controls.
        catch (Exception reason) { Log.Write($"No media controls: {reason.Message}"); return; }
        controls.IsEnabled = false;
        controls.ButtonPressed += (_, pressed) => Press(pressed.Button);
        controls.PlaybackPositionChangeRequested += (_, asked) =>
        {
            if (shown is var (device, media)) Desk.Send("SendMprisSetPosition", device, media.Player, (long)asked.RequestedPlaybackPosition.TotalMilliseconds);
        };
        Desk.Changed += Draw;
        Draw();
    }

    public static void Stop()
    {
        Desk.Changed -= Draw;
        if (controls is not null) controls.IsEnabled = false;
    }

    /// <summary>What plays now goes first, then what is paused on the device the window is about.</summary>
    static (string Device, MediaStatus Media)? Pick()
    {
        static bool Has(Device? device) => device is { FeatureTransportReady: true, MediaStatus.Title.Length: > 0 };
        var from = Desk.Paired.FirstOrDefault(device => Has(device) && device.MediaStatus!.IsPlaying) ?? (Has(Desk.Current) ? Desk.Current : null);
        return from is null ? null : (from.Id, from.MediaStatus!);
    }

    static void Draw()
    {
        var now = Pick();
        if (now == shown) return;
        shown = now;
        controls!.IsEnabled = now is not null;
        if (now is not var (_, media)) { controls.PlaybackStatus = MediaPlaybackStatus.Closed; return; }
        controls.IsPlayEnabled = media.Controls?.Play != false;
        controls.IsPauseEnabled = media.Controls?.Pause != false;
        controls.IsNextEnabled = media.Controls?.Next != false;
        controls.IsPreviousEnabled = media.Controls?.Previous != false;
        controls.PlaybackStatus = media.IsPlaying ? MediaPlaybackStatus.Playing : MediaPlaybackStatus.Paused;
        var words = controls.DisplayUpdater;
        words.Type = MediaPlaybackType.Music;
        (words.MusicProperties.Title, words.MusicProperties.Artist, words.MusicProperties.AlbumTitle) = (media.Title, media.Artist, media.Album);
        words.Update();
        if (media.Cover != cover) Paint(cover = media.Cover);
        if (media.Length is not { } length || length <= 0) return;
        controls.UpdateTimelineProperties(new()
        {
            EndTime = TimeSpan.FromMilliseconds(length), MaxSeekTime = TimeSpan.FromMilliseconds(media.CanSeek ? length : 0),
            Position = TimeSpan.FromMilliseconds(Math.Clamp(media.Position ?? 0, 0, length)),
        });
    }

    static async void Paint(string? file)
    {
        try
        {
            var picture = file is null ? null : RandomAccessStreamReference.CreateFromFile(await StorageFile.GetFileFromPathAsync(file));
            // Another song may have begun meanwhile.
            if (cover != file) return;
            controls!.DisplayUpdater.Thumbnail = picture;
            controls.DisplayUpdater.Update();
        }
        catch (Exception reason) { Log.Write($"The cover could not be shown: {reason.Message}"); }
    }

    static void Press(SystemMediaTransportControlsButton button)
    {
        var action = button switch
        {
            SystemMediaTransportControlsButton.Play => "Play",
            SystemMediaTransportControlsButton.Pause => "Pause",
            SystemMediaTransportControlsButton.Next => "Next",
            SystemMediaTransportControlsButton.Previous => "Previous",
            SystemMediaTransportControlsButton.Stop => "Stop",
            _ => null,
        };
        if (action is not null && shown is var (device, media)) Desk.Send("SendMprisAction", device, media.Player, action);
    }
}
