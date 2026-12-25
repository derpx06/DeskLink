namespace DeskLink.Model;

/// <summary>What the box finds. <paramref name="Opening"/> goes back with the row that is chosen: a newer list has another.</summary>
public sealed record Found(long Opening, string Scope, string Count, string[]? Nothing, FoundGroup[] Groups);

public sealed record FoundGroup(string Title, FoundRow[] Rows);

/// <summary>One result. <paramref name="Blocked"/>: it cannot be done now, and choosing it tells why.</summary>
public sealed record FoundRow(int At, FoundPart[] Title, FoundPart[] Line, string Icon, bool Action, string? Keys, bool Blocked);

/// <summary>A piece of a result's words, and whether it is what was typed.</summary>
public sealed record FoundPart(string Text, bool Hit);

/// <summary>The words of the dialog that sends a link, and whether what is typed is one.</summary>
public sealed record LinkWords(string Title, string Words, string Hint, bool Ready);
