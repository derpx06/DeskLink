using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;

namespace DeskLink.Theme;

/// <summary>Small helpers the pages bind to.</summary>
static class Show
{
    public static Visibility If(bool shown) => shown ? Visibility.Visible : Visibility.Collapsed;
    public static Visibility Unless(bool hidden) => If(!hidden);
    public static Visibility IfAny(string? words) => If(!string.IsNullOrEmpty(words));

    /// <summary>The same in a row that changes in place: x:Bind does not call again for words that became null, only for <paramref name="row"/>.</summary>
    public static Visibility IfAny(string? words, object? row) => IfAny(words);

    /// <summary>A button's name in a row: what it does, and to which.</summary>
    public static string Of(string does, string? what) =>
        what?.Trim().Split('\n')[0].Trim() is { Length: > 0 } line ? $"{does}: {(line.Length > 60 ? line[..60] : line)}" : does;

    /// <summary>The colour of a state: "good", "warn", "bad", "live", else quiet. Always beside a word that says the same.</summary>
    public static Brush Tone(string? tone, ElementTheme theme) => Brush(tone switch
    {
        "good" => "DlGoodBrush",
        "warn" => "DlWarnBrush",
        "bad" => "DlBadBrush",
        "live" => "DlAccentBrush",
        _ => "DlHintBrush",
    }, theme);

    /// <summary>One of Theme/Colors.xaml's brushes as it is in <paramref name="theme"/> now.</summary>
    public static Brush Brush(string name, ElementTheme theme)
    {
        var colours = Application.Current.Resources.MergedDictionaries.First(d => d.ContainsKey(name));
        var key = new Windows.UI.ViewManagement.AccessibilitySettings().HighContrast ? "HighContrast"
            : theme == ElementTheme.Light ? "Light" : "Default";
        return (Brush)((ResourceDictionary)colours.ThemeDictionaries[key])[name];
    }
}
