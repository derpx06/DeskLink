namespace DeskLink.Model;

/// <summary>A device's contacts as they are listed. <c>NoCall</c> and <c>NoRefresh</c> say why not; null when it can be done.</summary>
public sealed record ContactList(int Total, string Line, ContactRow[] Rows, string Empty, Need? Step, long Answers, string? NoRefresh, string? NoCall);

/// <summary>One of them; the first of its letter carries it.</summary>
public sealed record ContactRow(string Name, string? Under, string? Number, string? Letter, ContactFace Picture)
{
    public override string ToString() => Under is null ? Name : $"{Name}, {Under}";
}

/// <summary>Its photo is asked for by the uid. No initials: the name starts with no letter.</summary>
public sealed record ContactFace(string Uid, string? Initials, int Slot, bool Photo);

public sealed class ContactEntry(string key, ContactRow value) : Entry<ContactRow>(key, value);

public sealed record Contact(string Name, string Title, string TitleAccent, string? Org, ContactPhone[] Phones, string[] Emails, string? Note, ContactFace Picture);

public sealed record ContactPhone(string Kind, string Number);

/// <summary>What the dial pad offers: who matches what is typed, and the last numbers.</summary>
public sealed record DialPadOffer(DialMatch[] Found, string[] Recent);

public sealed record DialMatch(string Name, string Number);

/// <summary>The call that is up, or ringing. Between <c>Lead</c> and <c>Rest</c> goes its timer, from <c>Since</c>.</summary>
public sealed record Call(string Device, string Id, string Who, string Lead, long? Since, string Rest, bool Ringing, string? Hint, string? Blocked, CallButton[] Buttons);

/// <summary><c>Look</c>: "answer", "end" or "plain". <c>Keys</c>: such as "A or Enter".</summary>
public sealed record CallButton(string Action, string Label, string Look, string? Keys);

/// <summary>A sealed file that cannot be read just now, so what is typed is not saved.</summary>
public sealed record Unsaved(string Key, string Title, string Words, Fresh Fresh);

public sealed record Fresh(string Title, string Words, string Yes);
