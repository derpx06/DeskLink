using Microsoft.UI.Xaml.Media;

namespace DeskLink.Model;

/// <summary>One of the settings' sections: its name, how it is now in a line, and its parts with their rows.</summary>
public sealed record SettingSection(string Title, string? Line, SettingPart[] Parts);

public sealed record SettingPart(string Title, string Line, SettingRow[] Rows);

/// <summary>
/// A setting. <paramref name="Kind"/> is how it is drawn: "switch", "open" (it leads somewhere), "button", "note",
/// "step" (something is missing for it), "device", "edge" (where a device sits) or "look".
/// </summary>
public sealed record SettingRow(
    string Key, string Kind, string Title, string Line, bool On = false, bool Blocked = false, string? Button = null, bool Bad = false,
    bool Under = false, string? DeviceType = null, string? Chip = null, Need? Step = null, EdgeChoice[]? Edges = null);

public sealed record EdgeChoice(string Id, string Words, bool On);

/// <summary>A row in the page's one list; the first of a part has its words over it.</summary>
public sealed record ListedSetting(SettingRow Row, string? Lead, string? LeadLine);

public sealed class SettingEntry(string key, ListedSetting value) : Entry<ListedSetting>(key, value);

/// <summary>A section in the list of them.</summary>
public sealed record SectionRow(string Title, string? Line, string Glyph)
{
    public override string ToString() => Line is null ? Title : $"{Title}, {Line}";
}

public sealed class SectionEntry(string key, SectionRow value) : Entry<SectionRow>(key, value);

/// <summary>How DeskLink looks, what there is to choose from, and the brushes that are not as they are drawn.</summary>
public sealed record Appearance(
    string Style, bool Serif, bool Compact, string? Custom, bool OwnAccent, ThemeChoice[] Themes, Swatch[] Swatches,
    Dictionary<string, string> Light, Dictionary<string, string> Dark);

public sealed record ThemeChoice(string Id, string Name, bool On, LookColours Light, LookColours Dark);

/// <summary>What a small picture of the window needs.</summary>
public sealed record LookColours(string Ground, string Side, string Page, string Text, string Dim, string Accent);

public sealed record Swatch(string Id, string Name, bool On, string? Light, string? Dark);

/// <summary>A picture to choose by: its name and its colours; with two, the other half is in the second.</summary>
public sealed record LookChoice(string Name, LookColours Colours, LookColours? Half)
{
    public override string ToString() => Name;
}

public sealed class LookEntry(string key, LookChoice value) : Entry<LookChoice>(key, value);

public sealed record SwatchChoice(string Name, Brush Fill)
{
    public override string ToString() => Name;
}

public sealed class SwatchEntry(string key, SwatchChoice value) : Entry<SwatchChoice>(key, value);

public sealed record PasswordWords(string Title, string Words, string? Problem, bool Ready);

/// <summary>What connected and when, by day.</summary>
public sealed record Past(PastDay[] Days, int Older, Notice Empty);
public sealed record PastDay(string Title, PastRow[] Rows);
public sealed record PastRow(string Event, string Title, string Line, string Time, string Full, bool Bad);
public sealed record Notice(string Title, string Words);

public sealed record Checks(CheckRow[] Rows, string Report);
public sealed record CheckRow(string Title, string Line, string Tech, string Tone);

public sealed record AboutWords(
    string Version, string By, string Profile, string Copyright, string Website, string Repo, string Contribute, string Issues, string Privacy, NewsWords News, Licence[] Notices, string Details);
public sealed record NewsWords(string Lead, string[] Lines);
public sealed record Licence(string Name, string? Whose, [property: System.Text.Json.Serialization.JsonPropertyName("licence")] string Terms);
