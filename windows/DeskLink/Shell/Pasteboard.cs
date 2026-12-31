using System.Runtime.InteropServices;
using Windows.ApplicationModel.DataTransfer;

namespace DeskLink.Shell;

/// <summary>Windows' clipboard. Another program can hold it for a moment: it is asked again a few times, and only then is that said.</summary>
static class Pasteboard
{
    public const string InUse = "The clipboard is in use by another program. Try again.";

    /// <summary>True: it is there to be pasted.</summary>
    public static bool Put(string words)
    {
        var data = new DataPackage();
        data.SetText(words);
        return Put(data);
    }

    public static bool Put(DataPackage data) => Try(() => { Clipboard.SetContent(data); return true; });

    /// <summary>What is on it; null when it could not be had, which has been said.</summary>
    public static DataPackageView? Read() => Try(() => Clipboard.GetContent());

    /// <summary>What DeskLink put there stays when DeskLink ends.</summary>
    public static void Keep() => Try(() => { Clipboard.Flush(); return true; });

    static T? Try<T>(Func<T> what)
    {
        for (var left = 4; ; left--)
        {
            try { return what(); }
            catch (Exception e) when (e is COMException or UnauthorizedAccessException)
            {
                if (left == 0)
                {
                    Log.Write($"The clipboard could not be had: {e.Message}");
                    App.Main.Say(InUse);
                    return default;
                }
            }
            Thread.Sleep(40);
        }
    }
}
