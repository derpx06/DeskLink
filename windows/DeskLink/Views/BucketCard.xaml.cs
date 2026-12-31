using System.Text.Json.Nodes;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Windows.Storage.Pickers;

namespace DeskLink.Views;

/// <summary>The Bucket: how it is and what it needs. The folder itself is Explorer's to show.</summary>
public sealed partial class BucketCard : UserControl
{
    Device? device;

    public BucketCard() => InitializeComponent();

    Bucket Now => device!.Bucket!;

    public void Draw(Device of)
    {
        device = of;
        Visibility = Show.If(of.Bucket is not null);
        if (of.Bucket is not { } bucket) return;
        var on = bucket.Is == "on";
        Heading.Text = bucket.Title;
        Words.Text = bucket.Words;
        TurnOn.Visibility = Show.If(bucket.Is is "off" or "asked");
        Refuse.Visibility = Show.If(bucket.Is is "asked" or "waiting");
        Refuse.Content = bucket.Is == "waiting" ? "Cancel" : "Not now";
        Retry.Visibility = Show.If(on && bucket.Failed);
        Open.Visibility = More.Visibility = Show.If(on);
        Room.Visibility = Show.If(on);
        Theme.Motion.Glide(Used, bucket.Part);
        Size.Text = bucket.Items == 0 ? "Nothing in it yet. Drop files here to put them on both." : bucket.Size;
        Problem.Visibility = Show.If(bucket.Problem is not null);
        ProblemTitle.Text = bucket.Problem?.Title ?? "";
        ProblemDetail.Text = bucket.Problem?.Detail ?? "";
        Fix.Content = bucket.Problem?.Fix;
        Fix.Visibility = Show.IfAny(bucket.Problem?.Fix);
        // A menu that is open stays open: the list is only another one when its files are.
        var conflicts = (bucket.Conflicts ?? []).Select(one => one with { Device = of.Id }).ToArray();
        if (Conflicts.ItemsSource is not Conflict[] before || !before.SequenceEqual(conflicts)) Conflicts.ItemsSource = conflicts;
        Conflicts.Visibility = Show.If(conflicts.Length > 0);
        NotSynced.Visibility = Show.If(bucket.NotSynced is { Length: > 0 });
        NotSynced.Text = $"Not synced: {string.Join(", ", bucket.NotSynced ?? [])}";
    }

    /// <summary>For the card's own buttons. What waits for a menu, a picker or an answer keeps the device it was about: the card may show another by then.</summary>
    void Ask(JsonNode what) => Bucket.Do(device!.Id, what);

    void Accept(object sender, RoutedEventArgs e) => Ask("turn_on");
    void Decline(object sender, RoutedEventArgs e) => Ask(Now.Is == "waiting" ? "turn_off" : "decline");
    void Again(object sender, RoutedEventArgs e) => Ask("retry");
    void OpenFolder(object sender, RoutedEventArgs e) => Files.Open(Now.Folder!);

    async void FixIt(object sender, RoutedEventArgs e)
    {
        var id = device!.Id;
        if (Now.Problem?.Sure is { } sure && !await Dialogs.Ask(XamlRoot, sure)) return;
        Bucket.Do(id, "fix");
    }

    static void Keep(object sender, string which)
    {
        var conflict = (Conflict)((FrameworkElement)sender).Tag;
        Bucket.Do(conflict.Device, new JsonObject { ["settle"] = new JsonArray(conflict.Path, which) });
    }

    void KeepBoth(object sender, RoutedEventArgs e) => Keep(sender, "both");
    void KeepHere(object sender, RoutedEventArgs e) => Keep(sender, "here");
    void KeepThere(object sender, RoutedEventArgs e) => Keep(sender, "there");
    void KeepThereForGood(object sender, RoutedEventArgs e) => Keep(sender, "there_for_good");

    void FillMenu(object sender, object e)
    {
        Menu.Items.Clear();
        var of = device!;
        MenuFlyoutItem Item(string words, string glyph, Action run)
        {
            var item = new MenuFlyoutItem { Text = words, Icon = new FontIcon { Glyph = glyph } };
            item.Click += (_, _) => run();
            return item;
        }
        Menu.Items.Add(Item("Add files\u2026", "\uE8E5", () => AddFiles(of.Id)));
        Menu.Items.Add(Item("Add a folder\u2026", "\uE8F4", () => AddFolder(of.Id)));
        var limit = new MenuFlyoutSubItem { Text = "Storage limit", Icon = new FontIcon { Glyph = "\uEDA2" } };
        foreach (var gigabytes in Now.Limits ?? [])
        {
            var choice = new RadioMenuFlyoutItem { Text = $"{gigabytes} GB", GroupName = "limit", IsChecked = gigabytes == Now.Limit };
            choice.Click += (_, _) => Bucket.Do(of.Id, new JsonObject { ["limit"] = gigabytes });
            limit.Items.Add(choice);
        }
        Menu.Items.Add(limit);
        Menu.Items.Add(new MenuFlyoutSeparator());
        Menu.Items.Add(Item("Turn off the Bucket\u2026", "\uE7E8", () => TurnOff(of)));
    }

    static void Add(string id, IEnumerable<string> paths)
    {
        var all = paths.Select(path => (JsonNode)path).ToArray();
        if (all.Length > 0) Bucket.Do(id, new JsonObject { ["add"] = new JsonArray(all) });
    }

    static async void AddFiles(string id)
    {
        var picker = new FileOpenPicker(App.Main.AppWindow.Id) { CommitButtonText = "Add", SuggestedStartLocation = PickerLocationId.DocumentsLibrary };
        Add(id, (await picker.PickMultipleFilesAsync()).Select(file => file.Path));
    }

    static async void AddFolder(string id)
    {
        var picker = new FolderPicker(App.Main.AppWindow.Id) { CommitButtonText = "Add", SuggestedStartLocation = PickerLocationId.DocumentsLibrary };
        if (await picker.PickSingleFolderAsync() is { } folder) Add(id, [folder.Path]);
    }

    async void TurnOff(Device of)
    {
        var sure = new Question("Turn off the Bucket?",
            $"Things stop syncing with {of.Name}. Nothing is deleted: everything stays in {of.Bucket!.Folder} and on the other device.", "Turn off");
        if (await Dialogs.Ask(XamlRoot, sure)) Bucket.Do(of.Id, "turn_off");
    }

    void Over(object sender, DragEventArgs e)
    {
        if (Now.Is is not ("on" or "waiting") || !Files.Holds(e)) return;
        // Here, not on the page around it, which sends.
        e.Handled = true;
        e.AcceptedOperation = Windows.ApplicationModel.DataTransfer.DataPackageOperation.Copy;
        e.DragUIOverride.Caption = "Put in the Bucket";
        Card.BorderBrush = (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["DlAccentBrush"];
    }

    void Left(object sender, DragEventArgs e) => Card.ClearValue(Border.BorderBrushProperty);

    async void Dropped(object sender, DragEventArgs e)
    {
        Left(sender, e);
        if (Now.Is is not ("on" or "waiting") || !Files.Holds(e)) return;
        e.Handled = true;
        var id = device!.Id;
        Add(id, (await Files.Items(e)).Select(item => item.Path));
    }
}
