using System.ComponentModel;
using System.Diagnostics;
using DeskLink.Engine;
using DeskLink.Shell;
using Microsoft.UI.Xaml;
using Microsoft.Windows.Storage.Pickers;
using Windows.ApplicationModel.DataTransfer;
using Windows.Storage;

namespace DeskLink.Model;

/// <summary>What is done with files, the same from every place that offers it.</summary>
static class Files
{
    /// <summary>Lets the person choose files and sends them, or says why it cannot.</summary>
    public static async Task Choose(Device device)
    {
        // From the icon by the clock the window may be closed: what is asked or said would have no place.
        if (!App.Main.AppWindow.IsVisible) App.Main.Raise();
        var root = await App.Main.Ready();
        if (await Refused(root, device)) return;
        var picker = new FileOpenPicker(App.Main.AppWindow.Id) { CommitButtonText = "Send", SuggestedStartLocation = PickerLocationId.DocumentsLibrary };
        Send(device, (await picker.PickMultipleFilesAsync()).Select(file => file.Path));
    }

    public static bool Holds(DragEventArgs e) => e.DataView.Contains(StandardDataFormats.StorageItems);

    /// <summary>What was dropped; it is only there while the drop is held open.</summary>
    public static async Task<IReadOnlyList<IStorageItem>> Items(DragEventArgs e)
    {
        var held = e.GetDeferral();
        try { return await Items(e.DataView); }
        finally { held.Complete(); }
    }

    /// <summary>
    /// The files and folders in it, each where it can be read later. One out of an open ZIP, a web page or a mail is nowhere
    /// on this computer yet: it is written to a folder of ours first.
    /// </summary>
    public static async Task<IReadOnlyList<IStorageItem>> Items(DataPackageView data)
    {
        var items = new List<IStorageItem>();
        foreach (var item in await data.GetStorageItemsAsync())
        {
            if (item.Path.Length > 0) items.Add(item);
            else if (item is StorageFile file)
            {
                try
                {
                    var place = Path.Combine(Directory.CreateDirectory(Path.Combine(Handed, Guid.NewGuid().ToString("N"))).FullName, Path.GetFileName(file.Name));
                    // Not CopyAsync: it refuses what comes out of a ZIP.
                    using (var from = await file.OpenStreamForReadAsync())
                    using (var to = File.Create(place)) await from.CopyToAsync(to);
                    items.Add(await StorageFile.GetFileFromPathAsync(place));
                }
                catch (Exception e)
                {
                    Log.Write($"A file handed over could not be kept: {e}");
                    App.Main.Say($"\u201C{file.Name}\u201D could not be read. Save it to a folder first, and take it from there.");
                }
            }
            else App.Main.Say($"\u201C{item.Name}\u201D is a folder inside another file. Take it out to a folder on this computer first.");
        }
        return items;
    }

    static readonly string Handed = Path.Combine(Path.GetTempPath(), "DeskLink handed over");

    /// <summary>What was handed over long ago is sent by now.</summary>
    public static void ClearHanded()
    {
        if (!Directory.Exists(Handed)) return;
        foreach (var old in new DirectoryInfo(Handed).EnumerateDirectories().Where(one => one.CreationTimeUtc < DateTime.UtcNow.AddDays(-7)))
        {
            try { old.Delete(true); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
    }

    /// <summary>Something is dragged over a place that sends to <paramref name="device"/>.</summary>
    public static void Over(DragEventArgs e, Device device)
    {
        if (e.Handled || !Holds(e)) return;
        e.AcceptedOperation = DataPackageOperation.Copy;
        e.DragUIOverride.Caption = $"Send to {device.Name}";
    }

    public static async Task Dropped(DragEventArgs e, XamlRoot root, Device device)
    {
        if (e.Handled || !Holds(e)) return;
        var items = await Items(e);
        if (await Refused(root, device)) return;
        Send(device, items.OfType<StorageFile>().Select(file => file.Path));
        if (items.FirstOrDefault(item => item is StorageFolder) is { } folder)
            App.Main.Say($"\u201C{folder.Name}\u201D is a folder. Put it in the Bucket, or compress it to a ZIP file and send that.");
    }

    static async Task<bool> Refused(XamlRoot root, Device device)
    {
        if (device.Blocker("files") is not { } why) return false;
        // Asked for from the clock: the reason needs a window to be read in.
        if (!App.Main.AppWindow.IsVisible) App.Main.Raise();
        await Explain.Show(root, why, device.Id);
        return true;
    }

    public static void Send(Device device, IEnumerable<string> paths)
    {
        foreach (var path in paths) Desk.Send("SendFile", device.Id, path);
    }

    /// <summary>Opens a file or a folder with whatever Windows opens it with.</summary>
    public static void Open(string path)
    {
        try { Process.Start(new ProcessStartInfo(path) { UseShellExecute = true })?.Dispose(); }
        // Closed without choosing a program: that is an answer, not a fault.
        catch (Win32Exception e) when (e.NativeErrorCode == 1223) { }
        catch (Win32Exception e) { App.Main.Say($"Windows could not open {Path.GetFileName(path)}: {e.Message}"); }
    }

    public static void ShowInFolder(string path)
    {
        if (Path.Exists(path)) Process.Start("explorer.exe", $"/select,\"{path}\"").Dispose();
        else App.Main.Say($"{Path.GetFileName(path)} was moved or deleted.");
    }

    /// <summary>The folder received files are saved in.</summary>
    public static void OpenReceived()
    {
        if ((string?)Desk.Call("downloads") is not { } folder) return;
        try { Directory.CreateDirectory(folder); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Log.Write($"The folder for received files could not be made: {e.Message}");
            App.Main.Say($"Windows did not let DeskLink make the folder {folder}. If Windows Security protects it, allow DeskLink there under Ransomware protection.");
            return;
        }
        Open(folder);
    }

    /// <summary>Puts a file where another program can paste it, or takes it along in a drag.</summary>
    public static void Carry(DataPackage data, params string[] paths) =>
        data.SetDataProvider(StandardDataFormats.StorageItems, async request =>
        {
            var held = request.GetDeferral();
            try
            {
                var files = new List<IStorageItem>();
                foreach (var path in paths) files.Add(await StorageFile.GetFileFromPathAsync(path));
                request.SetData(files);
            }
            catch (Exception e) { Log.Write($"A file could not be taken along: {e.Message}"); }
            finally { held.Complete(); }
        });

    /// <summary>Segoe's drawing for a kind of file.</summary>
    public static string Glyph(string kind) => kind switch
    {
        "image" => "\uEB9F",
        "video" => "\uE714",
        "audio" => "\uE8D6",
        "pdf" => "\uEA90",
        "archive" => "\uF012",
        _ => "\uE8A5",
    };
}
