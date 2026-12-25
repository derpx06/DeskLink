using System.Collections.ObjectModel;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DeskLink.Views.Settings;

/// <summary>The style and the theme, or the accent: every choice is put on at once.</summary>
public sealed partial class LookCard : UserControl
{
    const string Own = "custom";
    static readonly (string Id, string Name)[] styles = [("system", "As Windows"), ("light", "Light"), ("dark", "Dark")];

    readonly ObservableCollection<LookEntry> styleRows = [], themeRows = [];
    readonly ObservableCollection<SwatchEntry> accentRows = [];

    public LookCard()
    {
        InitializeComponent();
        (Styles.ItemsSource, Themes.ItemsSource, Accents.ItemsSource) = (styleRows, themeRows, accentRows);
        Loaded += (_, _) => { Look.Changed += Draw; Draw(); };
        Unloaded += (_, _) => Look.Changed -= Draw;
        ActualThemeChanged += (_, _) => Draw();
    }

    /// <summary>The accent, or the style and the theme.</summary>
    public bool Accent
    {
        set => (AccentCard.Visibility, StyleCard.Visibility) = (Show.If(value), Show.Unless(value));
    }

    public static Visibility IfHalf(LookColours? half) => Show.If(half is not null);
    public static Visibility IfOwn(string key) => Show.If(key == Own);

    void Draw()
    {
        if (Look.Now is not { } now) return;
        var dark = ActualTheme == ElementTheme.Dark;
        var chosen = now.Themes.First(theme => theme.On);
        styleRows.Follow([.. styles.Select(style => (style.Id, Shown: new LookChoice(style.Name, style.Id == "dark" ? chosen.Dark : chosen.Light, style.Id == "system" ? chosen.Dark : null)))],
            row => row.Id, (key, row) => new(key, row.Shown), row => row.Shown);
        themeRows.Follow([.. now.Themes], theme => theme.Id, (key, theme) => new(key, OfTheme(theme)), OfTheme);
        accentRows.Follow([.. now.Swatches], swatch => swatch.Id, (key, swatch) => new(key, OfSwatch(swatch)), OfSwatch);
        Styles.SelectedItem = styleRows.FirstOrDefault(row => row.Key == now.Style) ?? styleRows[0];
        Themes.SelectedItem = themeRows.First(row => row.Key == chosen.Id);
        Accents.SelectedItem = now.OwnAccent ? accentRows.FirstOrDefault(row => row.Key == now.Swatches.FirstOrDefault(swatch => swatch.On)?.Id) : null;
        Accents.IsEnabled = now.OwnAccent;
        Accents.Opacity = now.OwnAccent ? 1 : .4;
        AccentLine.Text = now.OwnAccent ? "Used for buttons, selection and links" : "The System look has the accent Windows is set to";

        LookChoice OfTheme(ThemeChoice theme) => new(theme.Name, dark ? theme.Dark : theme.Light, null);
        SwatchChoice OfSwatch(Swatch swatch) => new(swatch.Name, (dark ? swatch.Dark : swatch.Light) is { } colour ? Look.Fill(colour) : Show.Brush("DlRaisedBrush", ActualTheme));
    }

    void PickStyle(object sender, ItemClickEventArgs e) => Look.Set("style", ((LookEntry)e.ClickedItem).Key);
    void PickTheme(object sender, ItemClickEventArgs e) => Look.Set("theme", ((LookEntry)e.ClickedItem).Key);

    async void PickAccent(object sender, ItemClickEventArgs e)
    {
        var id = ((SwatchEntry)e.ClickedItem).Key;
        if (id != Own) { Look.Set("accent", id); return; }
        var picker = new ColorPicker { IsAlphaEnabled = false, IsMoreButtonVisible = false, ColorSpectrumShape = ColorSpectrumShape.Ring, Color = Look.Fill(Look.Now?.Custom ?? "#3B47D1").Color };
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "Your own accent",
            Content = new ScrollViewer { Content = picker },
            PrimaryButtonText = "Use this colour",
            CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Primary,
        };
        if (await Dialogs.Show(dialog) == ContentDialogResult.Primary) Look.Set("accent", $"#{picker.Color.R:X2}{picker.Color.G:X2}{picker.Color.B:X2}");
        // Not taken: the one that is in force is the chosen one again.
        else Draw();
    }
}
