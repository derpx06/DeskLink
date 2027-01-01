using System.Collections.ObjectModel;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using DeskLink.Views.Settings;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace DeskLink.Pages;

/// <summary>The settings, for this computer and the device the window is about. What there is and what it says is the engine's.</summary>
public sealed partial class SettingsPage : Page, ITakesOne
{
    /// <summary>It was opened before there is a device: it goes back to the first page then.</summary>
    public const string Alone = "alone";
    const double RoomForBoth = 760;
    static readonly string[] glyphs = ["\uE7F8", "\uE72D", "\uE7F4", "\uE72E", "\uE895", "\uE90F"];

    readonly ObservableCollection<SectionEntry> sections = [];
    readonly ObservableCollection<SettingEntry> rows = [];
    SettingSection[] all = [];
    int? opened;
    bool narrow, drawing, alone, reading, again;
    /// <summary><see cref="all"/> is what was found for the words searched for, not every section.</summary>
    bool found;
    string? asked;

    public SettingsPage()
    {
        InitializeComponent();
        (List.ItemsSource, Rows.ItemsSource) = (sections, rows);
        Loaded += (_, _) =>
        {
            Desk.Changed += Read;
            Look.Changed += Read;
            SettingView.Turn += Turn;
            SettingView.Pressed += Press;
            SettingView.Placed += Place;
            Read();
        };
        Unloaded += (_, _) =>
        {
            Desk.Changed -= Read;
            Look.Changed -= Read;
            SettingView.Turn -= Turn;
            SettingView.Pressed -= Press;
            SettingView.Placed -= Place;
        };
        TestDoor.Verbs["setting"] = with => { Take((string)with!); return null; };
        TestDoor.Verbs["search_settings"] = with => { Search.Text = (string)with!; return null; };
    }

    static string? Device => Desk.Current?.Id;

    void ShowAbout(object sender, RoutedEventArgs e) => After.Open("about");

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        alone = e.Parameter as string == Alone;
        asked = alone ? null : e.Parameter as string;
        Leave.Visibility = Show.If(alone);
    }

    /// <summary>Goes to a section by its number, or to a row by its key.</summary>
    public void Take(string thing)
    {
        // Not before every row is there: Read comes back to it.
        if (Searching || found || reading || all.Length == 0)
        {
            asked = thing;
            Search.Text = "";
            Read();
            return;
        }
        asked = null;
        if (int.TryParse(thing, out var section)) { Open(section); return; }
        var at = Array.FindIndex(all, one => one.Parts.Any(part => part.Rows.Any(row => row.Key == thing)));
        if (at < 0) return;
        Open(at);
        UpdateLayout();
        if (rows.ToList().FindIndex(row => row.Key == thing) is >= 0 and var row) Rows.GetOrCreateElement(row).StartBringIntoView(new() { VerticalAlignmentRatio = 0, AnimationDesired = false });
    }

    /// <summary>Reads the rows away from this thread. What changes meanwhile is read once after it, and only the last is drawn.</summary>
    async void Read()
    {
        again = true;
        if (reading) return;
        reading = true;
        try
        {
            while (again)
            {
                again = false;
                var (device, words) = (Device, Search.Text);
                var now = await Task.Run(() => Desk.Ask<SettingSection[]>("settings", new JsonArray(device, words)));
                if (!IsLoaded) return;
                if (again) continue;
                (all, found) = (now ?? [], !string.IsNullOrWhiteSpace(words));
                Draw();
            }
        }
        catch (Exception reason) when (reason is EngineException or DllNotFoundException)
        {
            Log.Write(reason.Message);
            if (all.Length > 0) { App.Main.Say(reason.Message, InfoBarSeverity.Error); return; }
            NoMatch.Glyph = "\uE783";
            NoMatch.Say("The settings could not be read", reason.Message, "Try again", Read);
            NoMatch.Visibility = Visibility.Visible;
            return;
        }
        finally { reading = false; }
        if (asked is { } thing && all.Length > 0) Take(thing);
    }

    bool Searching => !string.IsNullOrWhiteSpace(Search.Text);

    void Draw()
    {
        drawing = true;
        if (opened is null && !narrow) opened = 0;
        // While something is searched for their lines stay as they were.
        sections.Follow([.. all.Select((section, at) => (Key: at.ToString(), Row: new SectionRow(section.Title, section.Line, glyphs[at])))],
            row => row.Key, (key, row) => new(key, row.Row), row => row.Row);
        List.SelectedItem = found || opened is not { } open ? null : sections[open];
        var shown = found ? all : opened is { } one ? [all[one]] : [];
        var listed = shown.SelectMany(section => section.Parts.SelectMany(part => part.Rows.Select((row, at) => new ListedSetting(row,
            at > 0 ? null : !found ? part.Title : part.Title.Length > 0 ? $"{section.Title} \u00B7 {part.Title}" : section.Title,
            at > 0 || found ? null : part.Line)))).ToList();
        rows.Follow(listed, row => row.Row.Key, (key, row) => new(key, row));
        Which.Text = found ? "Found" : opened is { } which ? all[which].Title : "";
        // A section can be all about a paired device: before there is one its page says so instead of staying blank.
        var none = listed.Count == 0;
        Which.Visibility = Show.Unless(found && none);
        NoMatch.Visibility = Show.If(none);
        if (none) NoMatch.Glyph = found ? "\uE721" : "\uE8EA";
        if (none && found) NoMatch.Say($"Nothing matches \u201c{Search.Text.Trim()}\u201d", "Try another word.", "Clear search", () => { Search.Text = ""; Search.Focus(FocusState.Programmatic); });
        else if (none) NoMatch.Say("Pair a device first", "These settings are about a paired device.", "Pair a device", () => Frame.Navigate(typeof(PairPage)));
        drawing = false;
        Arrange();
    }

    void Open(int? section)
    {
        opened = section;
        Draw();
        One.ChangeView(null, 0, null, true);
    }

    void Arrange()
    {
        var one = found || opened is not null;
        Back.Visibility = Show.If(narrow && !found);
        List.Visibility = Show.Unless(narrow && one);
        OnePane.Visibility = Show.If(one);
        ListSide.Width = narrow ? new(one ? 0 : 1, GridUnitType.Star) : new(272);
        OneSide.Width = narrow && !one ? new(0) : new(1, GridUnitType.Star);
        Panes.ColumnSpacing = narrow ? 0 : 28;
    }

    void Fit(object sender, SizeChangedEventArgs e)
    {
        var small = e.NewSize.Width < RoomForBoth;
        if (small == narrow && e.PreviousSize.Width > 0) return;
        narrow = small;
        Body.Padding = small ? new(24, 20, 24, 0) : new(44, 28, 44, 0);
        (Heading.FontSize, Heading.LineHeight) = small ? (48, 52) : (64, 68);
        Search.Width = small ? 200 : 280;
        if (all.Length > 0) Draw();
    }

    void Chosen(object sender, SelectionChangedEventArgs e)
    {
        if (drawing || List.SelectedItem is not SectionEntry section) return;
        var at = int.Parse(section.Key);
        // Searching ends with it.
        if (Searching) { opened = at; Search.Text = ""; }
        else Open(at);
    }

    void Again(object sender, ItemClickEventArgs e) { if (narrow) Open(int.Parse(((SectionEntry)e.ClickedItem).Key)); }

    void GoBack(object sender, RoutedEventArgs e) => Open(null);
    void GoAway(object sender, RoutedEventArgs e) => Frame.GoBack();
    void Sought(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args) => Read();

    // What was turned or pressed.

    void Turn(SettingRow row, bool on)
    {
        if (row.Key is "serif" or "compact") { Look.Set(row.Key, on); return; }
        // There is none yet to turn on: it is asked for first.
        if (row.Key == "password" && on) { AskPassword(row.Key); return; }
        Try(row.Key, () => Desk.Call("set", new JsonArray(Device, row.Key, on)));
    }

    void Place(string edge) => Try("glide", () => Desk.Call("place", new JsonArray(Device, edge)));

    /// <summary>What could not be done is said, and the switch goes back.</summary>
    void Try(string key, Action what)
    {
        try { what(); }
        catch (EngineException e) { App.Main.Say(e.Message, InfoBarSeverity.Error); PutBack(key); }
    }

    void PutBack(string key)
    {
        if (rows.ToList().FindIndex(row => row.Key == key) is >= 0 and var at && Rows.TryGetElement(at) is StackPanel { Children: [.., SettingView view] }) view.Undo();
    }

    async void AskPassword(string key)
    {
        if (!await PasswordDialog.Ask(XamlRoot)) PutBack(key);
        else Desk.Call("look");
    }

    async void Press(SettingRow row, bool button)
    {
        if (row.Step is { } step) { Explain.Fix(step, Device); return; }
        switch (row.Key)
        {
            case "updates": Desk.Call("check_update"); Read(); break;
            case "pair": Frame.Navigate(typeof(PairPage)); break;
            case "password": AskPassword(row.Key); break;
            case "history": await HistoryDialog.Open(XamlRoot, Desk.Current); break;
            case "system_check": await CheckDialog.Open(XamlRoot); break;
            case "guide": After.Open("guide"); break;
            case "about": await AboutDialog.Open(XamlRoot); break;
            default:
                var key = button && row.Kind == "device" ? row.Key.Replace("device:", "remove:") : row.Key;
                After.Do("press_setting", new JsonArray(Device, key));
                Read();
                break;
        }
    }
}
