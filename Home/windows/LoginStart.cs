using System;
using System.IO;
using Microsoft.Win32;

static class LoginStart
{
    const string Key = @"Software\Microsoft\Windows\CurrentVersion\Run";
    const string Name = "CatCursorHome";
    const string Flag = "--startup";
    static string Command => "\"" + System.Windows.Forms.Application.ExecutablePath + "\" " + Flag;
    public static bool Background(string[] args) => args.Length == 1 && args[0] == Flag;

    public static bool Enabled()
    {
        try {
            using (var key = Registry.CurrentUser.OpenSubKey(Key))
                return string.Equals(key?.GetValue(Name) as string, Command, StringComparison.OrdinalIgnoreCase);
        }
        catch (Exception e) when (AccessError(e)) { return false; }
    }

    public static bool AccessError(Exception e) => e is UnauthorizedAccessException ||
        e is System.Security.SecurityException || e is IOException || e is ArgumentException;

    // Called only by the switch. Launching the app never writes to the Run key.
    public static void Set(bool enabled)
    {
        if (enabled && Command.Length > 260) throw new IOException(Lang.L("cursor.pathLong"));
        using (var key = enabled ? Registry.CurrentUser.CreateSubKey(Key) : Registry.CurrentUser.OpenSubKey(Key, true))
        {
            if (enabled) key.SetValue(Name, Command, RegistryValueKind.String);
            else if (string.Equals(key?.GetValue(Name) as string, Command, StringComparison.OrdinalIgnoreCase))
                key.DeleteValue(Name, false);
        }
    }
}
