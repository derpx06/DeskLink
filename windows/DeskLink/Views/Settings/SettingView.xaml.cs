using DeskLink.Model;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views.Settings;

/// <summary>A row of the settings. It says what was pressed; the page does it.</summary>
public sealed partial class SettingView : UserControl
{
    /// <summary>The engine turns a switch a moment after it is asked: until then the switch stays where the person put it.</summary>
    static readonly TimeSpan Settles = TimeSpan.FromSeconds(2);

    SettingRow? item;
    LookCard? look;
    EdgeChoice[]? drawn;
    bool drawing, asked;
    long until;

    public SettingView()
    {
        InitializeComponent();
        ActualThemeChanged += (_, _) => { if (item is not null) Draw(item); };
    }

    /// <summary>The switch was turned.</summary>
    public static event Action<SettingRow, bool>? Turn;
    /// <summary>The row, its button (true), was pressed.</summary>
    public static event Action<SettingRow, bool>? Pressed;
    /// <summary>The device sits at another edge.</summary>
    public static event Action<string>? Placed;

    public SettingRow? Item
    {
        get => item;
        set
        {
            if (item?.Key != value?.Key) until = 0;
            item = value;
            if (value is not null) Draw(value);
        }
    }

    void Draw(SettingRow row)
    {
        var looks = row.Kind == "look";
        if (looks && look is null) ((Grid)Content).Children.Add(look = new());
        if (look is not null) (look.Visibility, look.Accent) = (Show.If(looks), row.Key == "accent");
        Card.Visibility = Ends.Visibility = Show.Unless(looks);
        Whole.Visibility = Show.If(row.Kind is "open" or "device");
        if (looks) return;

        drawing = true;
        Card.Margin = new(row.Under ? 24 : 0, 0, 0, 0);
        Card.Background = Show.Brush(row.Kind == "step" ? "DlWarnSoftBrush" : "DlCardBrush", ActualTheme);
        (Called.Text, Line.Text) = (row.Title, row.Line);
        Called.Foreground = Show.Brush(row.Bad ? "DlBadBrush" : "DlTextBrush", ActualTheme);
        Line.Visibility = Show.IfAny(row.Line);
        Drawing.Visibility = Show.Unless(row.Under);
        Art.Visibility = Show.If(row.Kind == "device");
        Glyph.Visibility = Show.Unless(row.Kind == "device");
        if (row.DeviceType is { } type) Art.Kind = type;
        Glyph.Glyph = Picture(row);
        Glyph.Foreground = Show.Brush(row.Bad ? "DlBadBrush" : row.Kind == "step" ? "DlWarnBrush" : "DlDimBrush", ActualTheme);

        ChipBox.Visibility = Show.IfAny(row.Chip);
        Chip.Text = row.Chip ?? "";
        var button = row.Step?.Button ?? row.Button;
        Button.Visibility = Show.IfAny(button);
        Button.Content = button;
        Switch.Visibility = Show.If(row.Kind == "switch");
        Switch.IsEnabled = !row.Blocked;
        if (row.Blocked) until = 0;
        Switch.IsOn = Environment.TickCount64 < until ? asked : row.On;
        On.Visibility = Show.If(row.Kind is "open" or "device");
        // What is read out: a switch alone says nothing of what it switches.
        foreach (var part in new FrameworkElement[] { Switch, Whole })
        {
            AutomationProperties.SetName(part, row.Title);
            AutomationProperties.SetHelpText(part, row.Line);
        }
        AutomationProperties.SetName(Button, $"{button} {row.Title}");
        DrawEdges(row);
        drawing = false;
    }

    /// <summary>The computer in the middle and a place at each of its sides.</summary>
    void DrawEdges(SettingRow row)
    {
        Edges.Visibility = Show.If(row.Edges is not null);
        if (row.Edges is not { } edges || (drawn is not null && edges.SequenceEqual(drawn))) return;
        drawn = edges;
        Edges.Children.Clear();
        var screen = new DeviceArt { Kind = "desktop", Width = 96, Height = 96, Line = 3 };
        (int, int) Place(string id) => id switch { "left" => (1, 0), "right" => (1, 2), "top" => (0, 1), _ => (2, 1) };
        Put(screen, (1, 1));
        foreach (var edge in edges)
        {
            var side = new RadioButton { GroupName = "edge", IsChecked = edge.On, Tag = edge.Id, MinWidth = 0, Padding = new(6, 0, 0, 0), VerticalContentAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center, Content = new DeviceArt { Kind = row.DeviceType ?? "phone", Width = 36, Height = 36, Opacity = edge.On ? 1 : .4 } };
            AutomationProperties.SetName(side, edge.Words);
            ToolTipService.SetToolTip(side, edge.Words);
            side.Checked += (_, _) => Placed?.Invoke(edge.Id);
            Put(side, Place(edge.Id));
        }

        void Put(FrameworkElement what, (int Row, int Column) at)
        {
            Grid.SetRow(what, at.Row);
            Grid.SetColumn(what, at.Column);
            Edges.Children.Add(what);
        }
    }

    /// <summary>The words end where the switch and the buttons begin.</summary>
    void MakeRoom(object sender, SizeChangedEventArgs e) => Row.Margin = new(0, 0, e.NewSize.Width > 0 ? e.NewSize.Width + 16 : 0, 0);

    void Turned(object sender, RoutedEventArgs e)
    {
        if (drawing || item is null) return;
        (asked, until) = (Switch.IsOn, Environment.TickCount64 + (long)Settles.TotalMilliseconds);
        Turn?.Invoke(item, asked);
    }

    /// <summary>Puts the switch back: what it was to do was not done.</summary>
    public void Undo()
    {
        until = 0;
        if (item is not null) Draw(item);
    }

    void Press(object sender, RoutedEventArgs e) => Pressed?.Invoke(item!, false);
    void PressButton(object sender, RoutedEventArgs e) => Pressed?.Invoke(item!, true);

    static string Picture(SettingRow row) => row.Kind == "step" ? "\uE7BA" : row.Key switch
    {
        "awake" or "awake_from" => "\uE708",
        "login" => "\uE7E8",
        "name" => "\uE977",
        "pair" => "\uE710",
        "serif" => "\uE8D2",
        "compact" => "\uE8C4",
        "tray" => "\uE840",
        "show_notifications" or "forward" or "forward_to" or "no_apps" => "\uEA8F",
        "command_alerts" => "\uE756",
        "dnd" => "\uE708",
        "clipboard" or "clipboard_with" => "\uE77F",
        "talk_here" => "\uE702",
        "pause_music" => "\uE769",
        "calls_here" => "\uE717",
        "caller_locked" => "\uE72E",
        "ring_here" => "\uE767",
        "names" => "\uE77B",
        "mic" or "mic_to" => "\uE720",
        "bucket" => "\uE8B7",
        "downloads" => "\uE896",
        "file_manager" => "\uE72D",
        "gallery" => "\uE91B",
        "glide" or "remote_control" or "keep_approval" or "full_control" => "\uE962",
        "edge" => "\uE7F4",
        "glide_again" => "\uE7BA",
        "password" => "\uE8D7",
        "terminal" => "\uE756",
        "unlock" => "\uE785",
        "walk_away" => "\uE72E",
        "unpair" => "\uE8CD",
        "updates" => "\uE895",
        "versions" => "\uE8FD",
        "update_check" => "\uE81C",
        "update_channel" => "\uE734",
        "update_skipped" => "\uE711",
        "update_note" => "\uE946",
        "history" => "\uE81C",
        "system_check" => "\uE9D9",
        "logs" => "\uE9F9",
        "about" => "\uE946",
        _ => "\uE713",
    };
}
