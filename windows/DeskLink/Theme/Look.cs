using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace DeskLink.Theme;

/// <summary>
/// The look the person chose, put on: the engine says which colours differ from the ones DeskLink is drawn in
/// (Theme/Colors.xaml), and those brushes are recoloured where they are, WinUI's own accent ones too.
/// </summary>
static class Look
{
    /// <summary>WinUI's brushes that are the accent: buttons, switches, links, progress, selected words.</summary>
    static readonly string[] Fills = ["AccentFillColorDefaultBrush", "AccentFillColorSecondaryBrush", "AccentFillColorTertiaryBrush", "AccentFillColorSelectedTextBackgroundBrush", "SystemFillColorAttentionBrush"];
    static readonly string[] Words = ["AccentTextFillColorPrimaryBrush", "AccentTextFillColorSecondaryBrush", "AccentTextFillColorTertiaryBrush"];
    static readonly string[] OnFills = ["TextOnAccentFillColorPrimaryBrush", "TextOnAccentFillColorSecondaryBrush", "AccentButtonForeground"];

    static readonly Dictionary<(string Theme, string Name), Color> drawn = [];
    /// <summary>For as long as DeskLink runs: it stops telling when it is let go.</summary>
    static readonly Windows.UI.ViewManagement.UISettings windows = new();
    static ResourceDictionary? compact;

    public static Appearance? Now { get; private set; }
    /// <summary>Every window puts itself on again: <see cref="Dress"/>.</summary>
    public static event Action? Changed;

    /// <summary>Midnight and Tinted colour the window's edge as well.</summary>
    public static bool OwnGround => Now?.Themes.Any(theme => theme is { On: true, Id: "mango" or "classic" }) == true;

    public static ElementTheme Style => Now?.Style switch { "light" => ElementTheme.Light, "dark" => ElementTheme.Dark, _ => ElementTheme.Default };

    public static void Start(DispatcherQueue window)
    {
        try { Put(Desk.Ask<Appearance>("appearance")); }
        // Without the engine the window says so itself, in the colours it comes with.
        catch (Exception e) when (e is DllNotFoundException or BadImageFormatException or EntryPointNotFoundException) { return; }
        // Windows' own accent or its style is another one now.
        windows.ColorValuesChanged += (_, _) => window.TryEnqueue(() => Put(Desk.Ask<Appearance>("appearance")));
    }

    /// <summary>Changes one thing ("style", "theme", "accent", "serif", "compact"), here and for the next start.</summary>
    public static void Set(string what, JsonNode value) => Put(Desk.Ask<Appearance>("set_appearance", new JsonObject { [what] = value }));

    /// <summary>
    /// Puts the look on a window. What is looked up by theme is only looked up again when the theme changes: so it
    /// changes there and back, which nobody sees.
    /// </summary>
    public static void Dress(FrameworkElement root)
    {
        root.RequestedTheme = root.ActualTheme == ElementTheme.Dark ? ElementTheme.Light : ElementTheme.Dark;
        root.RequestedTheme = Style;
    }

    public static Color Read(string text) => Color.FromArgb(Part(text, 1), Part(text, 3), Part(text, 5), Part(text, 7));
    static byte Part(string text, int at) => Convert.ToByte(text.Substring(at, 2), 16);
    /// <summary>`#rrggbb` or `#AARRGGBB`.</summary>
    public static SolidColorBrush Fill(string? text) => new(text is null ? Microsoft.UI.Colors.Transparent : Read(text.Length == 7 ? "#FF" + text[1..] : text));

    static void Put(Appearance? now)
    {
        if (now is null) return;
        Now = now;
        Colour("Light", now.Light);
        Colour("Default", now.Dark);
        var all = Application.Current.Resources;
        // Over the ones in Theme/Styles.xaml, or not.
        foreach (var serif in new[] { "DlSerif", "DlSerifItalic" })
        {
            if (now.Serif) all.Remove(serif);
            else all[serif] = new FontFamily("Segoe UI Variable Display, Segoe UI");
        }
        if (now.Compact && compact is null) all.MergedDictionaries.Add(compact = new() { Source = new("ms-appx:///Microsoft.UI.Xaml/DensityStyles/Compact.xaml") });
        else if (!now.Compact && compact is not null) { all.MergedDictionaries.Remove(compact); compact = null; }
        Changed?.Invoke();
    }

    static void Colour(string theme, Dictionary<string, string> now)
    {
        foreach (var name in now.Keys.Where(name => name.StartsWith("Dl") || name.StartsWith("Nav")).Union(drawn.Keys.Where(old => old.Theme == theme).Select(old => old.Name)).ToList())
            One(name, now.GetValueOrDefault(name));
        foreach (var name in Fills) One(name, now.GetValueOrDefault("Accent"));
        foreach (var name in Words) One(name, now.GetValueOrDefault("DlAccentBrush"));
        foreach (var name in OnFills) One(name, now.GetValueOrDefault("OnAccent"));
        if (Find(Application.Current.Resources, theme, "DlHeroBrush") is LinearGradientBrush hero)
            foreach (var (stop, at) in hero.GradientStops.Select((stop, at) => (stop, at)))
                stop.Color = Pick($"Hero{at + 1}", stop.Color, now.GetValueOrDefault($"Hero{at + 1}"));

        void One(string name, string? to)
        {
            if (Find(Application.Current.Resources, theme, name) is SolidColorBrush brush) brush.Color = Pick(name, brush.Color, to);
        }

        // The colour as it was drawn is kept the first time, for when there is none of another look.
        Color Pick(string name, Color was, string? to)
        {
            if (!drawn.TryGetValue((theme, name), out var own)) drawn[(theme, name)] = own = was;
            if (to is null) return own;
            var next = Read(to);
            // A see-through one stays that.
            return own.A < 255 && !name.StartsWith("Dl") && !name.StartsWith("Nav") ? Color.FromArgb(own.A, next.R, next.G, next.B) : next;
        }
    }

    /// <summary>The accent as it is worn now.</summary>
    public static Color Accent(bool dark) =>
        Find(Application.Current.Resources, dark ? "Default" : "Light", "DlAccentBrush") is SolidColorBrush brush ? brush.Color : Microsoft.UI.Colors.Transparent;

    static object? Find(ResourceDictionary within, string theme, string name)
    {
        if (within.ThemeDictionaries.TryGetValue(theme, out var found) && found is ResourceDictionary themed && themed.TryGetValue(name, out var brush)) return brush;
        foreach (var part in within.MergedDictionaries.Reverse())
            if (Find(part, theme, name) is { } below) return below;
        return null;
    }
}
