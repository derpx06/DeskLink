using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;

namespace DeskLink.Model;

/// <summary>What the engine says there is, as last said (see docs/ENGINE-API.md).</summary>
public sealed record State(
    string Phones, Device[] Devices, Transfer[] Transfers, Failure[]? Failures, string? FilesMark, Ask[] Asks, string? PairingCode, JsonObject Settings, Need[] Needs,
    long NotesMark, string? ClipsMark, TrayWords Tray, Call? Call, Unsaved[]? Unsaved, UpdateState? Update = null)
{
    public static readonly State Empty = new("loading", [], [], [], "", [], null, [], [], 0, "", new("offline", "DeskLink"), null, null);
}

public sealed record Device(
    string Id, string Name, string DeviceType, string Status, bool Trusted, bool FeatureTransportReady, bool Quiet, bool Dozing,
    string Address, string? VerificationKey, string? LastError, Shown Shown,
    BatteryStatus? BatteryStatus, MediaStatus? MediaStatus, ScreenView? ScreenView, string DesktopSession,
    DeviceNotification[] Notifications, Dictionary<string, Need>? Blocked, Need[]? Needs, Bucket? Bucket, Notices? Notices, string? ContactsMark, string? PhotosMark = null, bool PairConfirmed = false)
{
    /// <summary>Why "files", "screen", "clipboard", "photo", "ring" or "lock" cannot be done with it now; null when it can.</summary>
    public Need? Blocker(string action) => Blocked?.GetValueOrDefault(action);
}

/// <summary>The words and tones for a device, made by the engine so every DeskLink says the same.</summary>
public sealed record Shown(
    string Title, string TitleAccent, string Tone, string Word, string Detail, string Short, string Subtitle, bool Away, string? Battery, string? Session, string Kind, string? Code, string? Error, string? Skew = null);

/// <summary>The icon by the clock: "connected", "connecting", "offline" or "live" (somebody uses this computer, or asks), and its tooltip.</summary>
public sealed record TrayWords(string Mark, string Words);

/// <summary>A mark that is another when the update rows are, and the line about a newer DeskLink while there is one.</summary>
public sealed record UpdateState(string Mark, string? Offer);

/// <summary>A newer DeskLink with every word about it, and how this copy is updated.</summary>
public sealed record Offer(
    bool Asked, bool Required, string Version, string Title, string From, string To, string Spoken, string? Body, string InstalledWith, OfferNote[] Notes,
    string How, string Later, string Skip, string Done, string? Run, string? Command, string? CommandNote, string Copy, string Copied, string? Text, string? Lag,
    string Promise, string Page, string PageButton);
public sealed record OfferNote(string Icon, string Title, string? Detail);

public sealed record BatteryStatus(int CurrentCharge, bool IsCharging);

public sealed record MediaStatus(
    string Player, string Title, string Artist, string Album, bool IsPlaying, long? Volume, long? Position, long? Length, bool CanSeek,
    MediaControls? Controls = null, string? Cover = null);

/// <summary>What the player lets itself be told; what it did not say is allowed.</summary>
public sealed record MediaControls(bool? Play, bool? Pause, bool? Next, bool? Previous);

public sealed record ScreenView(string State, string? Reason);

/// <summary>Something that is missing, and the button that mends it (none: the words say what to do).</summary>
public sealed record Need(string Id, string Title, string Detail, bool OnPhone, string? Button);

public sealed record Transfer(string Id, string DeviceId, string Name, bool Incoming, long Done, long Total, bool Preparing, bool Paused, TransferWords Shown);

/// <summary>A transfer's words: its line, how much is done (0 to 1, or not known), its pace, and the word for a state in which it waits.</summary>
public sealed record TransferWords(string Line, double? Part, string Pace, string? State, bool Attention, string Kind);

/// <summary>A transfer that ended badly, until it is dismissed or tried again.</summary>
public sealed record Failure(string Id, string DeviceId, string Title, string Detail, bool Again);

/// <summary>Something a device asks to be allowed here.</summary>
public sealed record Ask(string Device, string Key, string Words);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(State)), JsonSerializable(typeof(Transfer[])), JsonSerializable(typeof(History)), JsonSerializable(typeof(Photos)), JsonSerializable(typeof(Guide)), JsonSerializable(typeof(JsonNode))]
[JsonSerializable(typeof(NoteList)), JsonSerializable(typeof(Note)), JsonSerializable(typeof(NoteLook)), JsonSerializable(typeof(NoteEdit)), JsonSerializable(typeof(NoteSaved)), JsonSerializable(typeof(NoteAttached)), JsonSerializable(typeof(ReminderForm)), JsonSerializable(typeof(Completion[]))]
[JsonSerializable(typeof(Clips)), JsonSerializable(typeof(Snippet[])), JsonSerializable(typeof(Message)), JsonSerializable(typeof(Question)), JsonSerializable(typeof(Deed)), JsonSerializable(typeof(TerminalList))]
[JsonSerializable(typeof(ContactList)), JsonSerializable(typeof(Contact)), JsonSerializable(typeof(DialPadOffer))]
[JsonSerializable(typeof(SettingSection[])), JsonSerializable(typeof(Appearance)), JsonSerializable(typeof(PasswordWords)), JsonSerializable(typeof(Past)), JsonSerializable(typeof(Checks)), JsonSerializable(typeof(AboutWords)), JsonSerializable(typeof(Need)), JsonSerializable(typeof(Found)), JsonSerializable(typeof(LinkWords)), JsonSerializable(typeof(Offer))]
sealed partial class Wire : JsonSerializerContext;

public sealed class DeviceEntry(string key, Device value) : Entry<Device>(key, value);
