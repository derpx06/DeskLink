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
    /// <summary>A slider that is pulled says many volumes: the device hears five a second.</summary>
    readonly DispatcherTimer hush = new() { Interval = TimeSpan.FromMilliseconds(200) };
    long? wanted;
    long before = 50;
    /// <summary>The same for the place in the track; while it is pulled nothing else moves it.</summary>
    readonly DispatcherTimer pull = new() { Interval = TimeSpan.FromMilliseconds(200) };
    long? sought;

    public NowPlaying()
    {
        InitializeComponent();
        clock.Tick += (_, _) => { if (pull.IsEnabled) return; position += 1000; Place(); };
        Bar.ValueChanged += (_, e) =>
        {
            if (drawing || device?.MediaStatus is null) return;
            sought = position = (long)e.NewValue;
            if (!pull.IsEnabled) { SendPlace(); pull.Start(); }
            Place();
        };
        pull.Tick += (_, _) => { if (sought is null) pull.Stop(); else SendPlace(); };
        Loud.ValueChanged += (_, e) =>
        {
            DrawSound((long)e.NewValue);
            if (drawing) return;
            wanted = (long)e.NewValue;
            if (!hush.IsEnabled) { SendVolume(); hush.Start(); }
        };
        hush.Tick += (_, _) => { if (wanted is null) hush.Stop(); else SendVolume(); };
        Unloaded += (_, _) => { clock.Stop(); hush.Stop(); pull.Stop(); };
    }

    /// <summary>In a narrow window the bar has a line of its own: beside the buttons there was no room left to pull it.</summary>
    void Fit(object sender, SizeChangedEventArgs e)
    {
        if (small) return;
        var tight = e.NewSize.Width < 600;
        Grid.SetRow(Where, tight ? 1 : 0);
        Grid.SetColumn(Where, tight ? 0 : 2);
        Grid.SetColumnSpan(Where, tight ? 4 : 1);
        Grid.SetColumnSpan(Words, tight ? 2 : 1);
        Where.Margin = new(0, tight ? 8 : 0, 0, 0);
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
        var last = device?.MediaStatus;
        device = from;
        var media = from.MediaStatus;
        Visibility = Show.If(media is { Title.Length: > 0 });
        if (media is null || Visibility == Visibility.Collapsed) { clock.Stop(); return; }
        Title.Text = media.Title;
        By.Text = string.Join(" · ", new[] { media.Artist, media.Player }.Where(words => words.Length > 0));
        PlayIcon.Glyph = media.IsPlaying ? "\uE769" : "\uE768";
        AutomationProperties.SetName(Play, media.IsPlaying ? "Pause" : "Play");
        ToolTipService.SetToolTip(Play, media.IsPlaying ? "Pause" : "Play");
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
        if (media != last && !pull.IsEnabled) position = media.Position ?? 0;
        Bar.IsEnabled = media.CanSeek;
        Sound.Visibility = Show.If(media.Volume is not null && !small);
        // What the device last said must not pull the slider from under the hand.
        if (media.Volume is { } volume && !hush.IsEnabled && (long)Loud.Value != volume)
        {
            drawing = true;
            Loud.Value = volume;
            drawing = false;
        }
        DrawSound((long)Loud.Value);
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

    void DrawSound(long volume)
    {
        SoundIcon.Glyph = MuteIcon.Glyph = volume switch { 0 => "\uE74F", < 34 => "\uE993", < 67 => "\uE994", _ => "\uE995" };
        LoudWords.Text = volume.ToString();
        AutomationProperties.SetName(Muting, volume == 0 ? "Sound on" : "Mute");
        ToolTipService.SetToolTip(Muting, volume == 0 ? "Sound on" : "Mute");
        if (volume > 0) before = volume;
    }

    void SendPlace()
    {
        if (sought is { } place && device?.MediaStatus is { } media) Desk.Send("SendMprisSetPosition", device.Id, media.Player, place);
        sought = null;
    }

    void SendVolume()
    {
        if (wanted is { } volume && device?.MediaStatus is { } media) Desk.Send("SendMprisSetVolume", device.Id, media.Player, volume);
        wanted = null;
    }

    void Mute(object sender, RoutedEventArgs e) => Loud.Value = Loud.Value > 0 ? 0 : before;
    void SoundChosen(object sender, object e) => SendVolume();

    static string Clock(long ms) => TimeSpan.FromMilliseconds(ms) is var t && t.TotalHours >= 1 ? t.ToString(@"h\:mm\:ss") : t.ToString(@"m\:ss");

    void Do(object sender, RoutedEventArgs e)
    {
        if (device?.MediaStatus is { } media) Desk.Send("SendMprisAction", device.Id, media.Player, (string)((Button)sender).Tag);
    }
}
