using System.Text.Json.Nodes;
using DeskLink.Shell;
using DeskLink.Engine;
using DeskLink.Model;
using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Windows.Storage.Pickers;

namespace DeskLink.Views.Notes;

/// <summary>A file in a note: a picture shown as one, anything else by its name.</summary>
public sealed partial class NoteFileCard : UserControl
{
    readonly MarkdownBox box;
    NoteFile file = new("", "", false, "", false);
    int row;

    public NoteFileCard(MarkdownBox box)
    {
        InitializeComponent();
        this.box = box;
    }

    public static double HeightOf(NoteFile file) => file is { Image: true, Here: true } ? 236 : 64;

    public void Draw(NoteFile now, int line)
    {
        row = line;
        if (now == file) return;
        var other = now.Hash != file.Hash || now.Here != file.Here;
        file = now;
        Height = HeightOf(now);
        Named.Text = now.Name.Length > 0 ? now.Name : "File";
        Size.Text = now.Here ? now.Size : "Not arrived yet";
        Kind.Glyph = now.Image ? "\uEB9F" : "\uE8A5";
        AutomationProperties.SetName(Face, $"{Named.Text}, {Size.Text}");
        ToolTipService.SetToolTip(Face, now.Image && now.Here ? Named.Text : null);
        if (!other) return;
        Picture.Source = null;
        About.Visibility = Visibility.Visible;
        if (now is { Image: true, Here: true }) Load(now.Hash);
    }

    async void Load(string hash)
    {
        try
        {
            var picture = await Photos.OfNote(hash);
            if (picture is null || file.Hash != hash) return;
            Picture.Source = picture;
            About.Visibility = Visibility.Collapsed;
        }
        catch (Exception e) { Log.Write($"A note's picture could not be shown: {e.Message}"); }
    }

    void Opening(object sender, object e) => NewName.Visibility = TakeOut.Visibility = Show.Unless(box.ReadOnly);

    bool Missing()
    {
        if (!file.Here) App.Main.Say("This file has not arrived yet. It comes when the device it is on is connected.");
        return !file.Here;
    }

    async void OpenIt(object sender, RoutedEventArgs e)
    {
        if (Missing()) return;
        var (hash, name) = (file.Hash, Named.Text);
        try { Model.Files.Open((string)(await Task.Run(() => Desk.Call("note_do", new JsonObject { ["open"] = new JsonArray(hash, name) })))!); }
        catch (EngineException problem) { App.Main.Say(problem.Message); }
    }

    async void SaveCopy(object sender, RoutedEventArgs e)
    {
        if (Missing()) return;
        var hash = file.Hash;
        var ending = Path.GetExtension(Named.Text) is { Length: > 1 } known ? known : ".bin";
        var picker = new FileSavePicker(App.Main.AppWindow.Id) { SuggestedFileName = string.Join("_", Path.GetFileNameWithoutExtension(Named.Text).Split(Path.GetInvalidFileNameChars())), DefaultFileExtension = ending };
        picker.FileTypeChoices.Add("This kind of file", [ending]);
        if ((await picker.PickSaveFileAsync())?.Path is not { } path) return;
        // The engine writes only where there is no file. Beside the chosen one first: what is replaced goes when the copy is whole.
        var fresh = Path.Combine(Path.GetDirectoryName(path)!, $".desklink-{Guid.NewGuid():N}.tmp");
        try
        {
            await Task.Run(() =>
            {
                try
                {
                    Desk.Call("note_do", new JsonObject { ["export"] = new JsonArray(hash, fresh) });
                    File.Move(fresh, path, overwrite: true);
                }
                finally { File.Delete(fresh); }
            });
            App.Main.Say($"Saved as {Path.GetFileName(path)}");
        }
        catch (Exception problem) when (problem is EngineException or IOException or UnauthorizedAccessException) { App.Main.Say(problem.Message); }
    }

    async void Rename(object sender, RoutedEventArgs e)
    {
        var (note, hash) = (box.Note, file.Hash);
        var name = new TextBox { Text = Named.Text, MaxLength = 200 };
        name.SelectAll();
        var ask = new ContentDialog { XamlRoot = XamlRoot, Title = "Rename the file", Content = name, PrimaryButtonText = "Rename", CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Primary };
        if (await Dialogs.Show(ask) != ContentDialogResult.Primary || name.Text.Trim().Length == 0) return;
        // Changed on another device meanwhile, this card may be another file's: that one keeps its name.
        if (box.Note != note || file.Hash != hash) App.Main.Say("The note has changed. Try again.");
        else box.Do(new JsonObject { ["rename_file"] = new JsonArray(row, name.Text.Trim()) });
    }

    void Remove(object sender, RoutedEventArgs e) => box.RemoveFile(row);
}
