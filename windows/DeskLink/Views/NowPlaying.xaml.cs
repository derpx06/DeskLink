using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;

namespace DeskLink.Views;

public sealed partial class NowPlaying : UserControl
{
    /// <summary>Between two reports the bar moves on by itself.</summary>
    readonly DispatcherTimer clock = new() { Interval = TimeSpan.FromSeconds(1) };
    Device? device;
    long position;
    string? cover;
    bool drawing, small;

    public NowPlaying()
    {
        InitializeComponent();
        clock.Tick += (_, _) => { position += 1000; Place(); };
        Bar.ValueChanged += (_, e) =>
        {
            if (drawing || device?.MediaStatus is not { } media) return;
            position = (long)e.NewValue;
            Desk.Send("SendMprisSetPosition", device.Id, media.Player, position);
            Place();
        };
        Unloaded += (_, _) => clock.Stop();
    }

    /// <summary>For a narrow place: a smaller picture and no bar.</summary>
    public bool Small
    {
        set
        {
            small = value;
            Picture.Width = Picture.Height = value ? 40 : 52;
            // The room the bar had goes to the title.
            if (value) Words.SetValue(Grid.ColumnSpanProperty, 2);
        }
    }

    public void Draw(Device from)
    {
        var before = device?.MediaStatus;
        device = from;
        var media = from.MediaStatus;
        Visibility = Show.If(media is { Title.Length: > 0 });
        if (media is null || Visibility == Visibility.Collapsed) { clock.Stop(); return; }
        Title.Text = media.Title;
        By.Text = string.Join(" · ", new[] { media.Artist, media.Player }.Where(words => words.Length > 0));
        PlayIcon.Glyph = media.IsPlaying ? "\uE769" : "\uE768";
        AutomationProperties.SetName(Play, media.IsPlaying ? "Pause" : "Play");
        Back.IsEnabled = media.Controls?.Previous != false;
        Next.IsEnabled = media.Controls?.Next != false;
        Play.IsEnabled = (media.IsPlaying ? media.Controls?.Pause : media.Controls?.Play) != false;
        if (media.Cover != cover)
        {
            cover = media.Cover;
            // Read at the size it is drawn: a cover can be far bigger.
            Cover.Background = cover is null ? null : new ImageBrush { Stretch = Stretch.UniformToFill, ImageSource = new BitmapImage { DecodePixelWidth = 128, UriSource = new(cover) } };
            Cover.Visibility = Show.IfAny(cover);
        }
        Where.Visibility = Show.If(media.Length > 0 && !small);
        // Any other news about the device must not pull the bar back to the last report.
        if (media != before) position = media.Position ?? 0;
        Bar.IsEnabled = media.CanSeek;
        if (media.IsPlaying) clock.Start(); else clock.Stop();
        Place();
    }

    void Place()
    {
        if (device?.MediaStatus?.Length is not { } length || length <= 0) return;
        position = Math.Min(position, length);
        drawing = true;
        Bar.Maximum = length;
        Bar.Value = position;
        drawing = false;
        At.Text = Clock(position);
        Left.Text = "-" + Clock(length - position);
    }

    static string Clock(long ms) => TimeSpan.FromMilliseconds(ms) is var t && t.TotalHours >= 1 ? t.ToString(@"h\:mm\:ss") : t.ToString(@"m\:ss");

    void Do(object sender, RoutedEventArgs e)
    {
        if (device?.MediaStatus is { } media) Desk.Send("SendMprisAction", device.Id, media.Player, (string)((Button)sender).Tag);
    }
}
