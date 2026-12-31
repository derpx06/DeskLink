namespace DeskLink.Model;

/// <summary>What is said around a device's notifications. <c>Empty</c>: for all, for the ones that take a reply, for the others.</summary>
public sealed record Notices(bool Here, string Line, EmptyWords[] Empty, Need? Step);

public sealed record DeviceNotification(
    string Id, bool IsClearable, string? RequestReplyId, string[] Actions, string? AppIcon, NotificationWords Shown);

public sealed record NotificationWords(string App, string Title, string Words, string When);

/// <summary>A row of the page: the first of an app that has several carries the app's heading.</summary>
public sealed record ListedNotification(DeviceNotification Item, string? Lead, int Count, bool Apart = false);

public sealed class NotificationEntry(string key, ListedNotification value) : Entry<ListedNotification>(key, value);
