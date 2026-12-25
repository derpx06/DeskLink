using DeskLink.Model;

namespace DeskLink.Views;

/// <summary>One of Home's quick actions: what it is called, why it cannot run now (then a click says so), what it does.</summary>
public sealed record QuickAction(string Name, string Glyph, string Hint, Need? Blocker, Action Run)
{
    /// <summary>One that cannot run looks quiet but can still be pressed: that tells why, and mends it.</summary>
    public double Strength => Blocker is null ? 1 : .55;
}
