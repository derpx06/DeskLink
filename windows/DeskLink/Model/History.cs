namespace DeskLink.Model;

/// <summary>What came from and went to a device (the engine's <c>files</c>).</summary>
public sealed record History(bool Any, HistoryFilter[] Filters, EmptyWords Empty, HistoryFile[] Files);

public sealed record HistoryFilter(string Id, string Label);

public sealed record EmptyWords(string Title, string Words);

public sealed record HistoryFile(long Ts, string Name, string Path, bool Incoming, bool Here, string Size, string When, string Kind, string? Extension)
{
    public override string ToString() => Spoken;
    public string Badge => Extension is { Length: > 0 and < 6 } ? Extension : "FILE";
    public string Line => Here ? $"{Size} · {When}" : "Moved or deleted";
    public string Way => Incoming ? "Received" : "Sent";
    public double Strength => Here ? 1 : .55;
    public string Spoken => $"{Name}, {Way.ToLowerInvariant()} {When}, {(Here ? Size : "moved or deleted")}";
}

public sealed class FileEntry(string key, HistoryFile value) : Entry<HistoryFile>(key, value);

/// <summary>What a device sent by itself; not <c>On</c>: it may no longer, and these are still kept.</summary>
public sealed record Photos(bool On, HistoryFile[] Files);
