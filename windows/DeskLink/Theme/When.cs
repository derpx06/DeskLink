namespace DeskLink.Theme;

static class When
{
    /// <summary>"Just now", "5 min ago", "14:05", "Mon 14:05", "3 Dec" from a time in milliseconds since 1970.</summary>
    public static string Ago(long ms)
    {
        var then = DateTimeOffset.FromUnixTimeMilliseconds(ms).LocalDateTime;
        var past = DateTime.Now - then;
        return past.TotalMinutes < 1 ? "Just now"
            : past.TotalHours < 1 ? $"{(int)past.TotalMinutes} min ago"
            : then.Date == DateTime.Today ? then.ToString("t")
            : past.TotalDays < 6 ? then.ToString("ddd t")
            : then.ToString("d MMM");
    }
}
