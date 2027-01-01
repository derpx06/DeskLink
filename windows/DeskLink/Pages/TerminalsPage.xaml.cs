using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using DeskLink.Views.Terminals;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;

namespace DeskLink.Pages;

/// <summary>The shared terminals at this computer: every one as a card, or one of them open to type in.</summary>
public sealed partial class TerminalsPage : Page, ITakesOne
{
    /// <summary>What to go to, for "a new terminal".</summary>
    public const string NewOne = "new";

    /// <summary>The one that is open; kept while the app runs, so the page is as it was left.</summary>
    static string? opened;

    readonly DispatcherTimer second = new() { Interval = TimeSpan.FromSeconds(1) };
    TerminalList list = new(null, "", [], []);
    string tabs = "";
    string[] folders = [];
    bool reading, drawing, unread;

    public TerminalsPage()
    {
        InitializeComponent();
        second.Tick += (_, _) => { if (App.Main.OnShow) Read(); };
        Loaded += (_, _) => { Desk.Changed += Read; second.Start(); Read(); };
        Unloaded += (_, _) => { Desk.Changed -= Read; second.Stop(); };
        ActualThemeChanged += (_, _) => Draw();
        Terminal.Closed += () => Open(null);
        Terminal.Restarted += Restart;
        TestDoor.Verbs["terminal"] = with => { Open((string?)with); return null; };
        TestDoor.Verbs["pretend_terminals"] = with => { second.Stop(); Desk.Changed -= Read; list = with.Deserialize(Wire.Default.TerminalList)!; Draw(); return null; };
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        if (e.Parameter as string == NewOne)
        {
            // Come back to, it does not start one more.
            if (e.NavigationMode != Microsoft.UI.Xaml.Navigation.NavigationMode.Back) Begin(null);
        }
        else if (e.Parameter is string thing) opened = thing;
    }

    public void Take(string thing)
    {
        if (thing == NewOne) Begin(null);
        else Open(thing);
    }

    /// <summary>Reads every terminal's screen, so away from this thread.</summary>
    async void Read()
    {
        if (reading || Desk.Current is not { } device) return;
        reading = true;
        try
        {
            var asked = JsonValue.Create(device.Id);
            var now = await Task.Run(() => Desk.Call("terminals", asked).Deserialize(Wire.Default.TerminalList)!);
            // About another device by now: the next look is.
            if (IsLoaded && Desk.Current?.Id == device.Id) { list = now; unread = false; Draw(); }
        }
        catch (EngineException e) { if (IsLoaded) Unread(e.Message); }
        finally { reading = false; }
    }

    /// <summary>The list says why it is not there. Over an open terminal that is one line, once, not every second.</summary>
    void Unread(string why)
    {
        var first = !unread;
        unread = true;
        if (first) Log.Write(why);
        if (All.Visibility == Visibility.Visible)
        {
            Cards.Children.Clear();
            Refused.Visibility = Search.Visibility = Note.Visibility = Visibility.Collapsed;
            Empty.Visibility = Visibility.Visible;
            Empty.Say("The terminals could not be read", why, "Try again", Read);
        }
        else if (first) App.Main.Say(why, InfoBarSeverity.Error);
    }

    void Draw()
    {
        drawing = true;
        var one = list.Sessions.FirstOrDefault(session => session.Id == opened);
        // One that has just ended is still on show, with its last words, until it is left.
        var open = one is not null || opened is not null && One.Visibility == Visibility.Visible;
        if (!open) opened = null;
        One.Visibility = Show.If(open);
        All.Visibility = Show.Unless(open);
        // One that has ended has Restart and Close on it instead.
        Outside.Visibility = Ending.Visibility = Show.If(one?.Running == true);
        if (one is not null) DrawOne(one);
        else if (!open) DrawAll();
        drawing = false;
    }

    // The list.

    void DrawAll()
    {
        var any = list.Sessions.Length > 0;
        // Worth a card only where something can be done about it.
        Refused.Visibility = Show.If(list.NoAccess?.CanAllow == true && any);
        (RefusedTitle.Text, RefusedWords.Text) = (list.NoAccess?.Title ?? "", list.NoAccess?.Words ?? "");
        Search.Visibility = Show.If(list.Sessions.Length > 3 || Search.Text.Length > 0);
        var sought = Search.Text.Trim();
        var shown = list.Sessions.Where(session => session.Title.Contains(sought, StringComparison.CurrentCultureIgnoreCase)).ToList();
        var cards = Cards.Children.OfType<TerminalCard>().ToDictionary(card => card.Id);
        if (!Cards.Children.OfType<TerminalCard>().Select(card => card.Id).SequenceEqual(shown.Select(session => session.Id)))
        {
            Cards.Children.Clear();
            foreach (var session in shown)
            {
                if (!cards.TryGetValue(session.Id, out var card))
                {
                    card = new();
                    card.Opened += Open;
                }
                Cards.Children.Add(card);
            }
            Arrange();
        }
        foreach (var (session, card) in shown.Zip(Cards.Children.OfType<TerminalCard>())) card.Draw(session);
        var never = list.NoAccess is { CanAllow: false } no ? no.Words : "";
        Note.Text = $"{list.Note} {never}".TrimEnd();
        Note.Visibility = Show.If(shown.Count > 0);
        Empty.Visibility = Show.If(shown.Count == 0);
        if (any && shown.Count == 0) Empty.Say($"Nothing matches \u201c{sought}\u201d", "Try another word, or clear the search.", "Clear search", () => Search.Text = "");
        else if (list.NoAccess is { CanAllow: true } why) Empty.Say(why.Title, "Terminals still work here. Turn on access to open them from the device too.", "Allow terminals", LetIn);
        else Empty.Say("No terminals open", never.Length > 0 ? $"Start one here. {never}" : "Start one here, or open one from the device. Both can type.", "New terminal", () => Begin(null));

        if (Folders.Items.Count > 0 && folders.SequenceEqual(list.Folders)) return;
        folders = list.Folders;
        Folders.Items.Clear();
        Folders.Items.Add(new MenuFlyoutItem { Text = "Start in", IsEnabled = false });
        foreach (var folder in list.Folders)
        {
            var item = new MenuFlyoutItem { Text = folder == "~" ? "Home folder" : folder, Icon = new FontIcon { Glyph = folder == "~" ? "\uE80F" : "\uE8B7" } };
            item.Click += (_, _) => Begin(folder);
            Folders.Items.Add(item);
        }
    }

    /// <summary>As many columns as there is room for, each at least 300 wide.</summary>
    void Arrange()
    {
        var columns = Math.Max(1, (int)((Math.Min(Whole.ActualWidth, Body.MaxWidth) - Body.Padding.Left - Body.Padding.Right + 16) / 316));
        Cards.ColumnDefinitions.Clear();
        for (var at = 0; at < columns; at++) Cards.ColumnDefinitions.Add(new());
        Cards.RowDefinitions.Clear();
        for (var at = 0; at < Cards.Children.Count; at++)
        {
            if (at % columns == 0) Cards.RowDefinitions.Add(new() { Height = GridLength.Auto });
            Grid.SetRow((FrameworkElement)Cards.Children[at], at / columns);
            Grid.SetColumn((FrameworkElement)Cards.Children[at], at % columns);
        }
    }

    void Sought(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args) => DrawAll();
    void AllowIt(object sender, RoutedEventArgs e) => LetIn();

    void LetIn()
    {
        if (Desk.Current is not { } device) return;
        Desk.Send("SetTerminalAccess", device.Id, true);
        Desk.Call("look");
        Read();
    }

    void Start(SplitButton sender, SplitButtonClickEventArgs args) => Begin(null);
    void StartAnother(object sender, RoutedEventArgs e) => Begin(null);

    bool beginning;

    /// <summary>A new one, open here at once.</summary>
    async void Begin(string? folder)
    {
        if (beginning) return;
        beginning = true;
        try
        {
            var id = await Task.Run(() => (string)Desk.Call("terminal_new", folder)!);
            Open(id);
        }
        catch (EngineException e) { App.Main.Say($"Could not start a terminal. {e.Message}", InfoBarSeverity.Error); }
        finally { beginning = false; }
    }

    // One of them.

    async void Open(string? id)
    {
        opened = id;
        // Opened again, it is joined again.
        if (id is null) { shown = null; Terminal.Leave(); }
        else
        {
            One.Visibility = Visibility.Visible;
            All.Visibility = Visibility.Collapsed;
        }
        while (reading) await Task.Delay(20);
        Read();
    }

    void DrawOne(TerminalSession session)
    {
        Fit(null, null);
        (Called.Text, Size.Text, Foot.Text) = (session.Title, session.Size, session.Foot);
        FootDot.Fill = Show.Tone(session.Shared ? "good" : "idle", ElementTheme.Dark);
        TakeSize.Visibility = Show.If(session.PhoneSize);
        if (On.ItemsSource is not TerminalUser[] before || !before.SequenceEqual(session.On)) On.ItemsSource = session.On;
        On.Visibility = Show.If(session.On.Length > 0);
        Public.IsOn = session.Public;
        Hint.Text = session.Hint ?? "";
        Hint.Visibility = Show.IfAny(session.Hint);
        DrawFacts(session.Facts);
        DrawTabs();
        if (shown != session.Id) { shown = session.Id; Terminal.Show(session.Id, session.Title); }
    }

    string? shown;

    void DrawFacts(string[][] facts)
    {
        var words = facts.SelectMany(fact => fact).ToList();
        if (Facts.Children.OfType<Grid>().SelectMany(row => row.Children.OfType<TextBlock>()).Select(text => text.Text).SequenceEqual(words)) return;
        Facts.Children.Clear();
        foreach (var fact in facts)
        {
            var row = new Grid { ColumnSpacing = 12, ColumnDefinitions = { new() { Width = GridLength.Auto }, new() } };
            var value = new TextBlock { Text = fact[1], Style = (Style)Application.Current.Resources["DlBody"], FontSize = 12, LineHeight = 16, HorizontalAlignment = HorizontalAlignment.Right, TextWrapping = TextWrapping.NoWrap, TextTrimming = TextTrimming.CharacterEllipsis };
            ToolTipService.SetToolTip(value, fact[1]);
            Grid.SetColumn(value, 1);
            row.Children.Add(new TextBlock { Text = fact[0], Style = (Style)Application.Current.Resources["DlSmall"] });
            row.Children.Add(value);
            Facts.Children.Add(row);
        }
    }

    void DrawTabs()
    {
        var now = string.Join('\n', list.Sessions.Select(session => $"{session.Id} {session.Tab} {session.Tone}")) + opened + ActualTheme;
        if (now == tabs) return;
        tabs = now;
        var at = XamlRoot is { } root ? (FocusManager.GetFocusedElement(root) as ToggleButton)?.Tag as string : null;
        Tabs.Children.Clear();
        foreach (var session in list.Sessions)
        {
            var face = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            face.Children.Add(new Microsoft.UI.Xaml.Shapes.Ellipse { Width = 8, Height = 8, Fill = Show.Tone(session.Tone, ActualTheme) });
            face.Children.Add(new TextBlock { Text = session.Tab, MaxWidth = 180, TextTrimming = TextTrimming.CharacterEllipsis });
            var tab = new ToggleButton { Tag = session.Id, Content = face, IsChecked = session.Id == opened, Height = 36, Padding = new(14, 0, 14, 0), CornerRadius = new(18) };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(tab, session.Label);
            // The open one stays pressed.
            tab.Click += (_, _) => { tab.IsChecked = session.Id == opened; if (session.Id != opened) Open(session.Id); else Terminal.Show(session.Id, session.Title); };
            if (session.Id == at) tab.Loaded += (_, _) => tab.Focus(FocusState.Programmatic);
            Tabs.Children.Add(tab);
        }
    }

    void Fit(object? sender, SizeChangedEventArgs? e)
    {
        var narrow = Whole.ActualWidth < 760;
        Body.Padding = narrow ? new(24, 20, 24, 28) : new(44, 28, 44, 40);
        (Heading.FontSize, Heading.LineHeight) = narrow ? (48, 52) : (64, 68);
        One.Padding = narrow ? new(12, 8, 12, 12) : new(20, 14, 20, 20);
        BackWords.Visibility = Show.Unless(narrow);
        Grid.SetRow(Side, narrow ? 2 : 1);
        Grid.SetColumn(Side, narrow ? 0 : 1);
        Side.Width = narrow ? double.NaN : 280;
        Side.MaxHeight = narrow ? 220 : double.PositiveInfinity;
        Side.Margin = narrow ? new(0) : new(16, 0, 0, 0);
        // Beside the terminal it is on show unless put away; under it, only when asked for.
        if (sender is not null && e is not null && (e.PreviousSize.Width == 0 || e.PreviousSize.Width < 760 != narrow)) Details.IsChecked = !narrow;
        Side.Visibility = Show.If(Details.IsChecked == true);
        if (e is not null && All.Visibility == Visibility.Visible) Arrange();
    }

    void Fold(object sender, RoutedEventArgs e) => Fit(null, null);

    void Back(object sender, RoutedEventArgs e) => Open(null);
    void OpenWindow(object sender, RoutedEventArgs e) => Desk.Call("terminal_window", opened);
    void TakeIt(object sender, RoutedEventArgs e) => Desk.Call("terminal_take_size", opened);

    void SetPublic(object sender, RoutedEventArgs e)
    {
        if (!drawing && opened is not null) Desk.Call("terminal_public", new JsonArray(opened, Public.IsOn));
    }

    void Detach(object sender, RoutedEventArgs e)
    {
        var id = (string)((Button)sender).Tag;
        Desk.Call("terminal_detach", id);
        // Nothing is lost by it, so nothing was asked.
        App.Main.Say($"Detached {Desk.Paired.FirstOrDefault(device => device.Id == id)?.Name ?? "the device"}. The terminals keep running, and it can open them again");
        Read();
    }

    async void EndIt(object sender, RoutedEventArgs e)
    {
        if (opened is not { } id) return;
        var running = list.Sessions.FirstOrDefault(session => session.Id == id)?.Running == true;
        if (running && !await Dialogs.Ask(XamlRoot, new($"End {Called.Text}?", "Whatever runs in it stops, here and on every device.", "End session"))) return;
        Desk.Call("terminal_end", id);
        if (opened == id) Open(null);
        App.Main.Say("Session ended");
    }

    /// <summary>One that still runs is joined again; else a new one takes its place, in the same folder.</summary>
    void Restart()
    {
        var before = list.Sessions.FirstOrDefault(session => session.Id == opened);
        if (before?.Running == true) Terminal.Again();
        else Begin(before?.Facts.FirstOrDefault(fact => fact[0] == "Folder")?[1]);
    }
}
