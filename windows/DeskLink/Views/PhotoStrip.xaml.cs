using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Shell;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;
using Windows.Storage;
using Windows.Storage.Streams;

namespace DeskLink.Views;

public sealed partial class PhotoStrip : UserControl
{
    Device? device;
    string drawn = "";

    public PhotoStrip()
    {
        InitializeComponent();
        Visibility = Visibility.Collapsed;
    }

    public async void Draw(Device of)
    {
        var mark = $"{of.Id} {of.PhotosMark}";
        if (mark == drawn) return;
        (drawn, device) = (mark, of);
        var photos = (await Task.Run(() => Desk.Call("photos", of.Id))).Deserialize(Wire.Default.Photos)!;
        if (mark != drawn) return; // another device was chosen meanwhile
        Visibility = Show.If(photos.Files.Length > 0);
        Strip.Visibility = Show.If(photos.On);
        Kept.Visibility = Show.Unless(photos.On);
        From.Text = $"New photos and screenshots from {of.Name}";
        KeptWords.Text = $"Pictures kept from {of.Name} (Accept photos is off)";
        Tiles.ItemsSource = photos.Files;
    }

    static HistoryFile Of(object sender) => (HistoryFile)((FrameworkElement)sender).Tag;

    void Open(object sender, RoutedEventArgs e) => Files.Open(Of(sender).Path);
    void More(object sender, RoutedEventArgs e) => Actions(Of(sender)).ShowAt((FrameworkElement)sender);

    void Menu(UIElement sender, ContextRequestedEventArgs e)
    {
        e.Handled = true;
        if (e.TryGetPosition(sender, out var at)) Actions(Of(sender)).ShowAt(sender, at);
        else Actions(Of(sender)).ShowAt((FrameworkElement)sender);
    }

    MenuFlyout Actions(HistoryFile photo)
    {
        var menu = new MenuFlyout();
        void Add(string words, string glyph, Action run)
        {
            var item = new MenuFlyoutItem { Text = words, Icon = new FontIcon { Glyph = glyph } };
            item.Click += (_, _) => run();
            menu.Items.Add(item);
        }
        Add("Open", "\uE8E5", () => Files.Open(photo.Path));
        Add("Copy", "\uE8C8", () => Copy(photo.Path));
        Add("Save to Downloads", "\uE896", () => After.Do("save_photo", new JsonArray(photo.Path, photo.Name)));
        menu.Items.Add(new MenuFlyoutSeparator());
        Add("Remove", "\uE74D", () => Remove(new("Remove this picture?", "It is deleted from this computer.", "Remove"), "remove_photo", photo.Path));
        return menu;
    }

    /// <summary>As a picture for a document or a chat, and as a file for a folder.</summary>
    static async void Copy(string path)
    {
        try
        {
            var data = new DataPackage { RequestedOperation = DataPackageOperation.Copy };
            data.SetBitmap(RandomAccessStreamReference.CreateFromFile(await StorageFile.GetFileFromPathAsync(path)));
            Files.Carry(data, path);
            Clipboard.SetContent(data);
            App.Main.Say("Copied");
        }
        catch (Exception problem)
        {
            Log.Write($"A photo was not copied: {problem.Message}");
            App.Main.Say("Could not copy it. Use Open or Save to Downloads instead.");
        }
    }

    async void Remove(Question sure, string call, string what)
    {
        if (!await Dialogs.Ask(XamlRoot, sure)) return;
        After.Do(call, what);
        Desk.Call("look");
    }

    void RemoveAll(object sender, RoutedEventArgs e) =>
        Remove(new("Remove all kept pictures?", "They are deleted from this computer.", "Remove"), "forget_photos", device!.Id);

    void TakeAlong(UIElement sender, DragStartingEventArgs e)
    {
        e.Data.RequestedOperation = DataPackageOperation.Copy;
        Files.Carry(e.Data, Of(sender).Path);
    }
}
