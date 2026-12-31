using System.Text.Json.Nodes;
using Windows.UI.Text;

namespace DeskLink.Model;

/// <summary>What the Notes page shows of one view: cards, or to-dos, or reminders.</summary>
public sealed record NoteList(
    NoteView[] Views, string View, bool Any, bool Elsewhere, Notebook[] Books, string Book, string[] Tags, string? Tag,
    EmptyWords None, NoteCopies Copies, NoteCard[] Cards, NoteTask[] Tasks, NoteReminder[] Reminders);

public sealed record NoteView(string Key, string Title);
public sealed record Notebook(string Id, string Name, bool Paired, int Notes);
public sealed record NoteCopies(int Same, int Different);
public sealed record NoteChip(string Words, bool Late);
public sealed record NoteCard(
    string Id, string Title, string Icon, string Cover, string Preview, bool More, bool Pinned, bool Archived, bool Trashed,
    string When, NoteChip? Reminder, string? Picture)
{
    public string Headline => $"{Icon} {Title}".Trim();
    /// <summary>The preview on one line, with a ticked box as a sign and not a coloured emoji.</summary>
    public string Gist => Preview.Replace("\u2611", "\U0001F5F9").ReplaceLineEndings("  ");
}
public sealed record NoteTask(string Note, int Line, bool Done, string Words, string From)
{
    public TextDecorations Struck => Done ? TextDecorations.Strikethrough : TextDecorations.None;
}
public sealed record NoteReminder(string Note, string? Group, string Words, string From, NoteChip Chip);

/// <summary>A note as the editor opens it. <c>Trash</c>: it is in the trash, and what that means.</summary>
public sealed record Note(
    string Id, string Title, string Body, long Modified, bool Pinned, bool Archived, string? Trash, string Icon, string Cover,
    string Font, bool Wide, bool Small, NoteChip? Reminder, string Saved, NoteFile[] Files, string? FilesLine, bool FilesFailed)
{
    /// <summary>Whether <paramref name="other"/> would look the same: a record compares its list by which list it is.</summary>
    public bool Same(Note other) => Files.SequenceEqual(other.Files) && this with { Files = other.Files } == other;
}
public sealed record NoteFile(string Hash, string Name, bool Image, string Size, bool Here);
public sealed record NoteSaved(long Modified, string Saved);
public sealed record NoteAttached(string Line, bool FillingUp);

public sealed record ReminderForm(bool IsSet, Reminder Reminder, Choice[] Repeats, Lead[] Leads, int[] Lengths, long? Tomorrow);
public sealed record Reminder(
    long At, string Kind, string Text, string Repeat, int[] Lead, int? Minutes, string Place, long Notified, long? Snooze);
public sealed record Choice(string Key, string Words);
public sealed record Lead(int Minutes, string Words)
{
    public override string ToString() => Words;
}

/// <summary>How a note's text is drawn, line by line; no lines when it is too long to style.</summary>
public sealed record NoteLook(NoteLine[]? Lines, string Count, NoteHeading[]? Outline);
/// <summary>One line. <c>Hidden</c>: its Markdown marks, [from, to]. <c>Spans</c>: [from, to, style, what it leads to].</summary>
public sealed record NoteLine(
    string Kind, int Detail, int Depth, string? Number, int Prefix, int[][] Hidden, JsonArray[] Spans, string? File, bool Image, string? Name);
public sealed record NoteHeading(int Line, int Level, string Words);
/// <summary>Replace <c>Start..End</c> with <c>Text</c>, then select <c>From..To</c>.</summary>
public sealed record NoteEdit(int Start, int End, string Text, int From, int To);
public sealed record Completion(string Kind, string Id, string Words)
{
    public override string ToString() => Words;
}

/// <summary>The clipboard as shared with the device, newest first.</summary>
public sealed record Clips(bool On, string About, string? Unchecked, Clip[] Items, EmptyWords None, Need? Step);
public sealed record Clip(string Text, bool Here, string Line);
public sealed record Snippet(string Id, string Label, string Text);

public sealed class ClipEntry(string key, Clip value) : Entry<Clip>(key, value);

public sealed class SnippetEntry(string key, Snippet value) : Entry<Snippet>(key, value);

public sealed class NoteEntry(string key, NoteCard value) : Entry<NoteCard>(key, value);

public sealed class TaskEntry(string key, NoteTask value) : Entry<NoteTask>(key, value);
