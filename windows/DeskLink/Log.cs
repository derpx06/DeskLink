namespace DeskLink;

/// <summary>What went wrong, in %LOCALAPPDATA%\DeskLink\app.log. Kept small: the last run and the one before.</summary>
static class Log
{
    static readonly string Folder =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "DeskLink");
    static readonly Lock Gate = new();
    static bool started;

    public static void Write(string line)
    {
        try
        {
            lock (Gate)
            {
                var file = Path.Combine(Folder, "app.log");
                if (!started)
                {
                    started = true;
                    Directory.CreateDirectory(Folder);
                    if (File.Exists(file)) File.Move(file, Path.Combine(Folder, "app.old.log"), overwrite: true);
                }
                File.AppendAllText(file, $"{DateTime.Now:HH:mm:ss.fff} {line}\n");
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }
}
