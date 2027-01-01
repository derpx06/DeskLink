using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using DeskLink.Engine;
using DeskLink.Model;
using Microsoft.Windows.AppLifecycle;
using Microsoft.Windows.AppNotifications;
using Microsoft.Windows.AppNotifications.Builder;

namespace DeskLink.Shell;

/// <summary>The engine's messages as Windows' own notifications, and presses on them back to it.</summary>
static class Toasts
{
    static readonly string Icons = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "DeskLink", "icons");
    static bool on;

    /// <summary>Whether Windows started this copy for a press on one.</summary>
    public static bool Woke(string[] args) => args.Any(arg => arg.StartsWith("----AppNotificationActivated:"));

    public static void Start()
    {
        if (on) return;
        try
        {
            if (!AppNotificationManager.IsSupported()) { Log.Write("Windows shows no notifications for DeskLink here"); return; }
            var windows = AppNotificationManager.Default;
            // Before Register: Windows starts another copy for a press nobody listens to.
            windows.NotificationInvoked += (_, pressed) => App.Main?.DispatcherQueue.TryEnqueue(() => Pressed(pressed));
            windows.Register("DeskLink", new Uri(Path.Combine(AppContext.BaseDirectory, "Assets", "DeskLink.ico")));
            on = true;
        }
        catch (Exception e) { Log.Write($"Windows' notifications could not be set up: {e.Message}"); }
    }

    /// <summary>They go with DeskLink: their buttons would do nothing any more.</summary>
    public static void Stop()
    {
        if (!on) return;
        on = false;
        try
        {
            AppNotificationManager.Default.RemoveAllAsync().AsTask().Wait(1000);
            AppNotificationManager.Default.Unregister();
        }
        catch (Exception e) { Log.Write($"Windows' notifications could not be taken down: {e.Message}"); }
    }

    /// <summary>DeskLink was started by a press on one.</summary>
    public static void Started(AppActivationArguments? by)
    {
        if (by is { Kind: ExtendedActivationKind.AppNotification, Data: AppNotificationActivatedEventArgs pressed }) Pressed(pressed);
    }

    static void Pressed(AppNotificationActivatedEventArgs pressed)
    {
        if (!pressed.Arguments.TryGetValue("deed", out var words)) { App.Main.Raise(); return; }
        if (JsonSerializer.Deserialize(words, Wire.Default.Deed) is { } deed) After.Press(deed, pressed.UserInput.TryGetValue("answer", out var typed) ? typed : null);
    }

    /// <summary>A <c>tell</c>: a message to show, or one whose matter is over.</summary>
    public static void Take(JsonNode tell, bool ring = false)
    {
        if ((string?)tell["unsay"] is { } over) Hide(over);
        else if (tell["say"].Deserialize(Wire.Default.Message) is { } message) Show(message, ring);
    }

    public static void Show(Message message, bool ring = false)
    {
        if (!on) return;
        try
        {
            var toast = new AppNotificationBuilder().AddText(message.Title).SetTag(Tag(message.Id));
            if (message.Body.Length > 0) toast.AddText(message.Body);
            if (message.Click is { } click) toast.AddArgument("deed", Words(click));
            if (message.AppIcon is { } icon && Picture(icon) is { } picture) toast.SetAppLogoOverride(picture, AppNotificationImageCrop.Circle);
            if (message.Answer is { } answer)
            {
                toast.AddTextBox("answer", "Write a reply", "");
                toast.AddButton(new AppNotificationButton("Send").AddArgument("deed", Words(answer)).SetInputId("answer"));
            }
            foreach (var button in message.Buttons.Take(message.Answer is null ? 5 : 4)) toast.AddButton(Button(button, message.IsCall));
            Weigh(toast, message, ring);
            var shown = toast.BuildNotification();
            // Its buttons mean nothing to the DeskLink of tomorrow.
            shown.ExpiresOnReboot = true;
            // There to be looked up, without popping up.
            shown.SuppressDisplay = message.Weight == "low";
            AppNotificationManager.Default.Show(shown);
        }
        catch (Exception e) { Log.Write($"A notification could not be shown: {e.Message}"); }
    }

    /// <summary>How much it may interrupt, and what it sounds like.</summary>
    static void Weigh(AppNotificationBuilder toast, Message message, bool ring)
    {
        if (message.IsCall)
        {
            toast.SetScenario(AppNotificationScenario.IncomingCall);
            if (ring) toast.SetAudioEvent(AppNotificationSoundEvent.Call, AppNotificationAudioLooping.Loop);
            else toast.MuteAudio();
        }
        // Until it is answered: a reminder that goes by itself reminds nobody.
        else if (message.Click?.Action == "note-open") toast.SetScenario(AppNotificationScenario.Reminder).SetAudioEvent(AppNotificationSoundEvent.Reminder);
        // A device waits for a yes, longer than any pop-up lasts. The engine takes it back when it is answered or over.
        else if (message.Buttons.Any(button => button.Deed.Action is "ask-answer" or "fix-answer")) toast.SetScenario(AppNotificationScenario.Reminder);
        else if (message.Weight == "urgent") toast.SetScenario(AppNotificationBuilder.IsUrgentScenarioSupported() ? AppNotificationScenario.Urgent : AppNotificationScenario.Reminder);
        // Somebody waits: 25 seconds, not 7.
        else if (message.Weight == "high") toast.SetDuration(AppNotificationDuration.Long);
    }

    static AppNotificationButton Button(MessageButton button, bool call)
    {
        var made = new AppNotificationButton(button.Label).AddArgument("deed", Words(button.Deed));
        if (!AppNotificationButton.IsButtonStyleSupported()) return made;
        return (call, (string?)button.Args.ElementAtOrDefault(1)) switch
        {
            (true, "answer") => made.SetButtonStyle(AppNotificationButtonStyle.Success),
            (true, "decline") => made.SetButtonStyle(AppNotificationButtonStyle.Critical),
            _ => made,
        };
    }

    public static void Hide(string id)
    {
        if (on) _ = AppNotificationManager.Default.RemoveByTagAsync(Tag(id));
    }

    static string Words(Deed deed) => JsonSerializer.Serialize(deed, Wire.Default.Deed);

    /// <summary>Windows takes 64 letters; ours carry a device's id and the id its app gave.</summary>
    static string Tag(string id) => Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(id)))[..32];

    /// <summary>Windows reads the picture from a file.</summary>
    static Uri? Picture(string icon)
    {
        // Its name comes from a device: only a hash is a file name here.
        if (!icon.All(char.IsAsciiLetterOrDigit)) return null;
        var file = Path.Combine(Icons, icon + ".png");
        if (!File.Exists(file))
        {
            if ((string?)Desk.Call("app_icon", icon) is not { } png) return null;
            // A full disk costs the notification its picture, not the notification; and half a picture never keeps the name.
            try
            {
                Directory.CreateDirectory(Icons);
                File.WriteAllBytes(file + ".part", Convert.FromBase64String(png));
                File.Move(file + ".part", file, true);
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
        }
        return new Uri(file);
    }
}
