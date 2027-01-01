using System.Collections.ObjectModel;
using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;

namespace DeskLink.Pages;

/// <summary>The contacts the device shares: the list, and the chosen one beside it or in its place where there is no room.</summary>
public sealed partial class ContactsPage : Page, ITakesOne
{
    /// <summary>What to go to, for the dial pad.</summary>
    public const string DialPad = "dial pad";
    const double RoomForBoth = 760;
    static readonly TimeSpan AnswersWithin = TimeSpan.FromSeconds(10);

    readonly ObservableCollection<ContactEntry> rows = [];
    ContactList? list;
    Device? device;
    /// <summary>What <see cref="list"/> was read for.</summary>
    string mark = "";
    /// <summary>The contact that is open, by its uid.</summary>
    string? opened;
    string? asked;
    long? asking;
    bool reading, narrow, drawing;

    public ContactsPage()
    {
        InitializeComponent();
        List.ItemsSource = rows;
        Pick.Say("No contact chosen", "Choose one in the list to call or message from here.");
        Loaded += (_, _) => { Desk.Changed += Read; Read(); };
        Unloaded += (_, _) => Desk.Changed -= Read;
        ActualThemeChanged += (_, _) => DrawOne();
        TestDoor.Verbs["contact"] = with => { Take((string)with!); return null; };
        TestDoor.Verbs["search_contacts"] = with => { Search.Text = (string)with!; return null; };
    }

    protected override void OnNavigatedTo(NavigationEventArgs e) =>
        asked = e.NavigationMode == Microsoft.UI.Xaml.Navigation.NavigationMode.Back && e.Parameter as string == DialPad ? null : e.Parameter as string;

    public void Take(string thing)
    {
        // The list is still being read, for another device perhaps: Read goes there after that.
        if (thing != DialPad && reading) { asked = thing; return; }
        asked = null;
        if (thing == DialPad) PadFlyout.ShowAt(Pad);
        else Open(thing);
    }

    /// <summary>Reads the list when there is something new about it. It may be long, so away from this thread.</summary>
    async void Read()
    {
        if (reading || Desk.Current is not { } now) return;
        reading = true;
        try
        {
            while (Desk.Current is { } current && Wanted(current) is var wanted && wanted != mark)
            {
                if (device?.Id != current.Id) { opened = null; asking = null; Search.Text = ""; wanted = Wanted(current); }
                device = current;
                var with = new JsonArray(current.Id, Search.Text);
                var read = await Task.Run(() => Desk.Call("contacts", with).Deserialize(Wire.Default.ContactList)!);
                (list, mark) = (read, wanted);
                if (asking is { } before && read.Answers != before) asking = null;
                Draw();
            }
        }
        catch (EngineException e)
        {
            Log.Write(e.Message);
            // Whatever is asked for next is read, also what was read before.
            mark = "";
            Panes.Visibility = Visibility.Collapsed;
            Empty.Visibility = Visibility.Visible;
            Empty.Say("The contacts could not be read", e.Message, "Try again", Read);
            return;
        }
        finally { reading = false; }
        if (asked is { } thing && IsLoaded) Take(thing);
    }

    string Wanted(Device of) => $"{of.Id}|{of.Name}|{of.ContactsMark}|{of.FeatureTransportReady}|{of.Needs?.Length}|{Search.Text}";

    void Draw()
    {
        if (list is null || device is null) return;
        drawing = true;
        rows.Follow(list.Rows, row => row.Picture.Uid, (key, row) => new(key, row));
        List.SelectedItem = rows.FirstOrDefault(row => row.Key == opened);
        drawing = false;
        Asking.IsActive = asking is not null;
        Asking.Visibility = Show.If(asking is not null);
        Line.Text = asking is not null ? "Asking the device…" : list.Line;
        Search.PlaceholderText = list.Total switch { 0 => "Search contacts", 1 => "Search 1 contact", var all => $"Search {all} contacts" };
        Again.Opacity = list.NoRefresh is null ? 1 : .55;
        ToolTipService.SetToolTip(Again, list.NoRefresh ?? "Refresh from the device");

        var none = list.Total == 0;
        Panes.Visibility = Show.Unless(none);
        Empty.Visibility = Show.If(none);
        if (none && asking is not null) Empty.Say("Asking for contacts…", $"{device.Name} sends them when it allows it.");
        else if (none && list.Step is { } step) Empty.Say(step.Title, step.Detail, step.Button, () => Explain.Fix(step, device.Id));
        else if (none) Empty.Say("No contacts yet", list.Empty, list.NoRefresh is null ? "Ask the device" : null, Ask);

        var lost = !none && list.Rows.Length == 0;
        NoMatch.Visibility = Show.If(lost);
        if (lost) NoMatch.Say($"Nothing matches \u201c{Search.Text.Trim()}\u201d", "Try another name or number.", "Clear search", () => { Search.Text = ""; Search.Focus(FocusState.Programmatic); });
        DrawOne();
    }

    // The chosen one.

    void Open(string? uid)
    {
        opened = uid;
        drawing = true;
        List.SelectedItem = rows.FirstOrDefault(row => row.Key == uid);
        if (List.SelectedItem is { } row && !narrow) List.ScrollIntoView(row);
        drawing = false;
        DrawOne();
        One.ChangeView(null, 0, null, true);
    }

    void DrawOne()
    {
        // It may be gone from the device by now.
        var contact = opened is null || device is null ? null : Desk.Ask<Contact>("contact", new JsonArray(device.Id, opened));
        if (contact is null) opened = null;
        One.Visibility = Show.If(contact is not null);
        Pick.Visibility = Show.If(contact is null);
        Arrange();
        if (contact is null) return;
        Face.Face = contact.Picture;
        (NameLead.Text, NameAccent.Text) = (contact.Title, contact.TitleAccent);
        Org.Text = contact.Org ?? "";
        Org.Visibility = Show.IfAny(contact.Org);
        var first = contact.Phones.FirstOrDefault()?.Number;
        Deeds.Visibility = Show.IfAny(first);
        CallOne.Tag = WriteOne.Tag = CopyOne.Tag = first;
        CallOne.Opacity = WriteOne.Opacity = list?.NoCall is null ? 1 : .55;
        Why.Text = list?.NoCall ?? "";
        Why.Visibility = Show.IfAny(list?.NoCall);
        Fields.Children.Clear();
        foreach (var phone in contact.Phones) Field(phone.Kind, phone.Number, contact.Phones.Length > 1);
        foreach (var email in contact.Emails) Field("Email", email, false);
        FieldsCard.Visibility = Show.If(Fields.Children.Count > 0);
        NoteWords.Text = contact.Note ?? "";
        NoteOf.Visibility = Show.IfAny(contact.Note);
    }

    /// <summary>What it is, what it says, and a copy. With several numbers each can be called on its own.</summary>
    void Field(string kind, string value, bool several)
    {
        var row = new Grid { ColumnSpacing = 4, MinHeight = 48 };
        if (Fields.Children.Count > 0) row.Children.Add(new Border { Height = 1, VerticalAlignment = VerticalAlignment.Top, Background = Show.Brush("DlCardLineBrush", ActualTheme) });
        foreach (var width in new[] { new GridLength(96), new(1, GridUnitType.Star), GridLength.Auto }) row.ColumnDefinitions.Add(new() { Width = width });
        if (row.Children.Count > 0) Grid.SetColumnSpan((FrameworkElement)row.Children[0], 3);
        row.Children.Add(new TextBlock { Text = kind, Style = (Style)Application.Current.Resources["DlSmall"], VerticalAlignment = VerticalAlignment.Center });
        var words = new TextBlock { Text = value, Style = (Style)Application.Current.Resources["DlBody"], IsTextSelectionEnabled = true, VerticalAlignment = VerticalAlignment.Center, TextWrapping = TextWrapping.NoWrap, TextTrimming = TextTrimming.CharacterEllipsis, FlowDirection = FlowDirection.LeftToRight };
        ToolTipService.SetToolTip(words, value);
        Grid.SetColumn(words, 1);
        row.Children.Add(words);
        var buttons = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
        if (several) { Small("\uE717", $"Call {value}", CallThis); Small("\uE8BD", $"Message {value}", WriteThis); }
        Small("\uE8C8", kind == "Email" ? "Copy address" : "Copy number", CopyThis);
        Grid.SetColumn(buttons, 2);
        row.Children.Add(buttons);
        Fields.Children.Add(row);

        void Small(string glyph, string name, RoutedEventHandler press)
        {
            var button = new Button { Content = new FontIcon { Glyph = glyph, FontSize = 14 }, Tag = value, Width = 36, Height = 36, Padding = new(0), Style = (Style)Application.Current.Resources["SubtleButtonStyle"] };
            AutomationProperties.SetName(button, name);
            ToolTipService.SetToolTip(button, name);
            button.Click += press;
            buttons.Children.Add(button);
        }
    }

    /// <summary>Both beside each other, or the one that is wanted.</summary>
    void Arrange()
    {
        var one = opened is not null;
        Back.Visibility = Show.If(narrow);
        ListPane.Visibility = Show.Unless(narrow && one);
        OnePane.Visibility = Show.Unless(narrow && !one);
        Head.Visibility = Show.Unless(narrow && one);
        ListSide.Width = narrow ? new(one ? 0 : 1, GridUnitType.Star) : new(372);
        OneSide.Width = narrow && !one ? new(0) : new(1, GridUnitType.Star);
        Panes.ColumnSpacing = narrow ? 0 : 24;
    }

    void Fit(object sender, SizeChangedEventArgs e)
    {
        var small = e.NewSize.Width < RoomForBoth;
        if (small == narrow && e.PreviousSize.Width > 0) return;
        narrow = small;
        Body.Padding = small ? new(24, 20, 24, 20) : new(44, 28, 44, 40);
        (Heading.FontSize, Heading.LineHeight) = small ? (48, 52) : (64, 68);
        Arrange();
    }

    void GoBack(object sender, RoutedEventArgs e)
    {
        List.SelectedItem = null;
        Open(null);
    }

    void Chosen(object sender, SelectionChangedEventArgs e)
    {
        if (!drawing && List.SelectedItem is ContactEntry row) Open(row.Key);
    }

    void Sought(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args) => Read();

    /// <summary>Enter opens the first one found.</summary>
    void First(AutoSuggestBox sender, AutoSuggestBoxQuerySubmittedEventArgs args)
    {
        if (rows.Count > 0) List.SelectedItem = rows[0];
    }

    // What is done with a number.

    static string Number(object sender) => (string)((FrameworkElement)sender).Tag;

    void Do(string call, string number, string? of = null)
    {
        if (list?.NoCall is { } why) App.Main.Say(why);
        else After.Do(call, new JsonArray(of ?? device!.Id, number));
    }

    void CallThis(object sender, RoutedEventArgs e) => Do("dial", Number(sender));
    void WriteThis(object sender, RoutedEventArgs e) => Do("write_to", Number(sender));

    void CopyThis(object sender, RoutedEventArgs e)
    {
        if (After.Copy(Number(sender))) App.Main.Say(Number(sender).Contains('@') ? "Copied address" : "Copied number");
    }

    /// <summary>By the right button, a long touch or the menu key.</summary>
    void ShowMenu(UIElement sender, ContextRequestedEventArgs e)
    {
        var row = e.OriginalSource as FrameworkElement;
        if (((row as ListViewItem)?.Content ?? row?.DataContext) is not ContactEntry { Value.Number: { } number }) return;
        var menu = new MenuFlyout();
        // The page may be about another device before something is chosen.
        var of = device!.Id;
        Offer("Call on phone", "\uE717", (_, _) => Do("dial", number, of));
        Offer("Message", "\uE8BD", (_, _) => Do("write_to", number, of));
        Offer("Copy number", "\uE8C8", CopyThis);
        if (e.TryGetPosition(row, out var at)) menu.ShowAt(row, at);
        else menu.ShowAt(row);
        e.Handled = true;

        void Offer(string words, string glyph, RoutedEventHandler press)
        {
            var item = new MenuFlyoutItem { Text = words, Icon = new FontIcon { Glyph = glyph }, Tag = number };
            item.Click += press;
            menu.Items.Add(item);
        }
    }

    void PadDone() => PadFlyout.Hide();

    // Asking the device again.

    void Refresh(object sender, RoutedEventArgs e) => Ask();

    async void Ask()
    {
        if (device is not { } from || asking is not null || list is null) return;
        if (list.NoRefresh is { } why) { App.Main.Say(why); return; }
        var before = list.Answers;
        asking = before;
        Desk.Send("RequestContacts", from.Id);
        Draw();
        // A device that does not share them never answers.
        await Task.Delay(AnswersWithin);
        if (asking != before || device?.Id != from.Id) return;
        asking = null;
        Draw();
        App.Main.Say($"{from.Name} did not answer. Contacts may be off on it.");
    }
}
