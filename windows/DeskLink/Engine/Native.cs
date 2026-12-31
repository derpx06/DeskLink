using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

namespace DeskLink.Engine;

/// <summary>The engine's six C functions (engine/src/api.rs). Nothing else in the app touches the library.</summary>
static unsafe partial class Native
{
    const string Library = "desklink_engine";
    const uint Version = 1;

    [LibraryImport(Library)] private static partial uint desklink_version();
    [LibraryImport(Library)] private static partial byte desklink_start(delegate* unmanaged[Cdecl]<byte*, nuint, void> say);
    [LibraryImport(Library)] private static partial byte* desklink_call(byte* text, nuint length);
    [LibraryImport(Library)] private static partial void desklink_free(byte* text);
    [LibraryImport(Library)] private static partial void desklink_stop();

    /// <summary>Gets every message, on the engine's own thread.</summary>
    static Action<byte[]>? said;

    public static bool Start(Action<byte[]> onSaid)
    {
        if (desklink_version() is var found && found != Version)
            throw new InvalidOperationException($"The engine is version {found}, this app needs {Version}. Install DeskLink again.");
        said = onSaid;
        return desklink_start(&Said) != 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static void Said(byte* text, nuint length)
    {
        // Nothing may be thrown into the engine.
        try { said?.Invoke(new ReadOnlySpan<byte>(text, (int)length).ToArray()); }
        catch (Exception e) { Log.Write($"A message from the engine failed: {e}"); }
    }

    public static string Call(string request)
    {
        var bytes = Encoding.UTF8.GetBytes(request);
        fixed (byte* text = bytes)
        {
            var answer = desklink_call(text, (nuint)bytes.Length);
            try { return Marshal.PtrToStringUTF8((nint)answer) ?? ""; }
            finally { desklink_free(answer); }
        }
    }

    public static void Stop() => desklink_stop();
}
