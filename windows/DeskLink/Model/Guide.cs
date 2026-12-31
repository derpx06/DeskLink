namespace DeskLink.Model;

/// <summary>"Get started": what DeskLink does, a card for each.</summary>
public sealed record Guide(string Title, string Line, GuideCard[] Cards);

/// <summary><paramref name="NotNow"/>: why it cannot be used now; its buttons are then what mends that.</summary>
public sealed record GuideCard(string Id, string Icon, string Title, string How, string? NotNow, string[] Buttons);
