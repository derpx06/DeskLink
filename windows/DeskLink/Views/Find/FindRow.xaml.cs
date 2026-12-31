using DeskLink.Model;
using DeskLink.Theme;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;

namespace DeskLink.Views.Find;

/// <summary>A result in the list. The list keeps its rows and gives them other words, as every letter typed changes them all.</summary>
public sealed partial class FindRow : Button
{
    public FindRow() => InitializeComponent();

    public int At { get; private set; }

    /// <summary>All of its words, for a screen reader.</summary>
    public string Said { get; private set; } = "";

    public void Say(FoundRow row, ElementTheme theme)
    {
        At = row.At;
        Fill(Named, row.Title, theme);
        Fill(Line, row.Line, theme);
        Line.Visibility = Show.If(row.Line.Length > 0);
        Picture.Glyph = Glyph(row.Icon);
        Picture.Foreground = Show.Brush(row.Blocked ? "DlHintBrush" : row.Action ? "DlAccentBrush" : "DlDimBrush", theme);
        Tile.Background = Show.Brush(row.Action && !row.Blocked ? "DlAccentSoftBrush" : "DlGroundBrush", theme);
        Named.Opacity = row.Blocked ? .7 : 1;
        Cap.Visibility = Show.IfAny(row.Keys);
        Keys.Text = row.Keys ?? "";
        Said = string.Join(", ", new[] { Named.Text, Line.Text, row.Keys ?? "" }.Where(words => words.Length > 0));
        AutomationProperties.SetName(this, Said);
    }

    /// <summary>It is the one Enter opens.</summary>
    public void Mark(bool on, ElementTheme theme)
    {
        // Its line is what shows it in high contrast, where the soft colour is the ground's.
        (Background, BorderBrush) = on
            ? (Show.Brush("DlAccentSoftBrush", theme), Show.Brush("DlAccentLineBrush", theme))
            : ((Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["SubtleFillColorTransparentBrush"], null);
        BorderThickness = new(1);
        Enter.Opacity = on ? 1 : 0;
    }

    static void Fill(TextBlock into, FoundPart[] parts, ElementTheme theme)
    {
        into.Inlines.Clear();
        foreach (var part in parts)
        {
            var run = new Run { Text = part.Text };
            if (part.Hit) (run.FontWeight, run.Foreground) = (FontWeights.SemiBold, Show.Brush("DlAccentBrush", theme));
            into.Inlines.Add(run);
        }
    }

    /// <summary>The engine names what is meant; this is how Windows draws it.</summary>
    internal static string Glyph(string icon) => icon.Replace("desklink-", "").Replace("-symbolic", "") switch
    {
        "upload-file" or "upload" => "\uE898",
        "download" => "\uE896",
        "content-paste" => "\uE77F",
        "link" => "\uE71B",
        "mobile-screen-share" => "\uE8EA",
        "document-scanner" => "\uE8FE",
        "description" => "\uE8A5",
        "qr-code-scanner" => "\uED14",
        "photo-camera" => "\uE722",
        "volume-up" => "\uE767",
        "ring-volume" => "\uEA8F",
        "vibration" => "\uE877",
        "lock" => "\uE72E",
        "edit-note" => "\uE70B",
        "terminal" => "\uE756",
        "call" => "\uE717",
        "add" => "\uE710",
        "history" => "\uE81C",
        "keyboard" => "\uE765",
        "home" => "\uE80F",
        "folder" => "\uE8B7",
        "notifications" => "\uEA8F",
        "person" => "\uE77B",
        "settings" => "\uE713",
        "keep" or "keep-filled" => "\uE718",
        "device-phone" => "\uE8EA",
        "device-tablet" => "\uE70A",
        "devices" => "\uE772",
        "desktop-windows" => "\uE7F4",
        "wifi" => "\uE701",
        "device-tv" => "\uE7F4",
        "device-laptop" => "\uE7F8",
        "device-desktop" => "\uE7F4",
        "share" => "\uE72D",
        "mouse" => "\uE962",
        "refresh" => "\uE895",
        "tune" => "\uE90F",
        "directory-sync" => "\uE8AB",
        "check" => "\uE73E",
        "encrypted" => "\uEA18",
        "badge" => "\uE734",
        _ => "\uE946",
    };
}
