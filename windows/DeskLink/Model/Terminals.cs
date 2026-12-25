using DeskLink.Theme;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;

namespace DeskLink.Model;

/// <summary>The Terminals page (engine/src/terminals).</summary>
public sealed record TerminalList(NoAccess? NoAccess, string Note, string[] Folders, TerminalSession[] Sessions);

/// <summary>Why the device cannot open the terminals, and whether there is a switch for it.</summary>
public sealed record NoAccess(string Title, string Words, bool CanAllow);

/// <summary>A shared terminal. <c>Tint</c> is the ground of its picture, <c>Label</c> what a screen reader hears of it.</summary>
public sealed record TerminalSession(
    string Id, string Label, string Title, string Tab, string Origin, string State, string Tone, string Tint, bool Running, TerminalSpan[][] Lines,
    string Size, bool PhoneSize, string Foot, bool Shared, TerminalUser[] On, bool Public, string? Hint, string[][] Facts);

public sealed record TerminalSpan(string Text, string? Color, bool Bold, bool Italic, bool Underline, bool Dim);

/// <summary>A device that has it open.</summary>
public sealed record TerminalUser(string Id, string Name)
{
    public string DetachLabel => $"Detach {Name} from its terminals";
}
