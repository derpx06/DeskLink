using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace DeskLink.Views.People;

/// <summary>A device's call, over whatever page is open: who, for how long, and what can be done from here.</summary>
public sealed partial class CallBar : UserControl
{
    /// <summary>Narrower than this the buttons are their drawings alone.</summary>
    const double RoomForWords = 620;

    readonly DispatcherTimer second = new() { Interval = TimeSpan.FromSeconds(1) };
    Call? call;
    bool words = true;

    public CallBar()
    {
        InitializeComponent();
        second.Tick += (_, _) => Tick();
        ActualThemeChanged += (_, _) => { if (call is not null) Dress(call); };
    }

    public void Draw(Call? now)
    {
        if (Same(call, now)) return;
        var buttons = now is not null && !(call?.Buttons.SequenceEqual(now.Buttons) == true && call.Blocked == now.Blocked);
        call = now;
        Visibility = Show.If(now is not null);
        second.Stop();
        Pulse.Stop();
        if (now is null) return;
        Who.Text = now.Who;
        Hint.Text = now.Hint ?? "";
        Hint.Visibility = Show.IfAny(now.Hint);
        Tick();
        if (now.Since is not null) second.Start();
        // Not for a person who turned Windows' animations off.
        if (now.Ringing && new Windows.UI.ViewManagement.UISettings().AnimationsEnabled) Pulse.Begin();
        AutomationProperties.SetName(this, $"{now.Who}, {Line.Text}");
        if (buttons) Dress(now);
    }

    static bool Same(Call? a, Call? b) =>
        a is null || b is null ? a is null && b is null : a with { Buttons = b.Buttons } == b && a.Buttons.SequenceEqual(b.Buttons);

    void Tick()
    {
        if (call is null) return;
        var timer = "";
        if (call.Since is { } since)
        {
            var up = TimeSpan.FromSeconds(Math.Max(0, (DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() - since) / 1000));
            timer = up.TotalHours >= 1 ? $" · {(int)up.TotalHours}:{up:mm\\:ss}" : $" · {up:m\\:ss}";
        }
        Line.Text = call.Lead + timer + call.Rest;
    }

    void Dress(Call now)
    {
        // Only for the same one: a second Enter after answering must not hang up.
        var at = XamlRoot is { } root ? (FocusManager.GetFocusedElement(root) as Button)?.Tag as string : null;
        Buttons.Children.Clear();
        foreach (var button in now.Buttons)
        {
            var glyph = button.Action switch { "answer" => "\uE717", "decline" or "end" => "\uE778", "silence" => "\uE74F", "mute" => "\uF781", _ => "\uE720" };
            var inside = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            inside.Children.Add(new FontIcon { Glyph = glyph, FontSize = 16 });
            if (words) inside.Children.Add(new TextBlock { Text = button.Label });
            var made = new Button { Tag = button.Action, Content = inside, Height = 40, MinWidth = 40, Padding = new(words ? 16 : 0, 0, words ? 16 : 0, 0), Opacity = now.Blocked is null ? 1 : .55 };
            if (button.Look != "plain") Paint(made, button.Look == "answer" ? "DlGoodBrush" : "DlBadBrush");
            made.Click += (_, _) => Press(button.Action);
            AutomationProperties.SetName(made, button.Label);
            ToolTipService.SetToolTip(made, now.Blocked ?? (button.Keys is null ? button.Label : $"{button.Label} ({button.Keys})"));
            if (button.Action == at) made.Loaded += (_, _) => made.Focus(FocusState.Programmatic);
            Buttons.Children.Add(made);
        }
    }

    void Paint(Button button, string colour)
    {
        button.Style = (Style)Application.Current.Resources["AccentButtonStyle"];
        var (fill, ink) = (Show.Brush(colour, ActualTheme), Show.Brush("DlCardBrush", ActualTheme));
        foreach (var (state, strength) in new[] { ("", 1.0), ("PointerOver", .88), ("Pressed", .76) })
        {
            button.Resources[$"AccentButtonBackground{state}"] = new Microsoft.UI.Xaml.Media.SolidColorBrush(((Microsoft.UI.Xaml.Media.SolidColorBrush)fill).Color) { Opacity = strength };
            button.Resources[$"AccentButtonForeground{state}"] = ink;
        }
    }

    void Press(string action)
    {
        if (call is null) return;
        if (call.Blocked is { } why) App.Main.Say(why);
        else After.Do("call_press", new JsonArray(call.Device, action));
    }

    /// <summary>A key of the window's that nothing else took: A or Enter answers, and so on.</summary>
    public bool Take(VirtualKey key)
    {
        var name = key == VirtualKey.Escape ? "Esc" : key.ToString();
        if (call?.Buttons.FirstOrDefault(button => button.Keys?.Split(" or ").Contains(name) == true) is not { } button) return false;
        Press(button.Action);
        return true;
    }

    void Fit(object sender, SizeChangedEventArgs e)
    {
        if (words == e.NewSize.Width >= RoomForWords) return;
        words = !words;
        if (call is not null) Dress(call);
    }
}
