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

    static bool Matches(RegistryKey key)
    {
        var value = key?.GetValue(Name) as string;
        if (string.IsNullOrWhiteSpace(value)) return false;
        value = value.Trim();
        if (!value.EndsWith(Flag, StringComparison.Ordinal)) return false;
        int split = value.Length - Flag.Length;
        if (split == 0 || !char.IsWhiteSpace(value[split - 1])) return false;
        string path = value.Substring(0, split).Trim().Trim('"');
        return string.Equals(path, System.Windows.Forms.Application.ExecutablePath, StringComparison.OrdinalIgnoreCase);
    }

    public static bool Enabled()
    {
        try {
            using (var key = Registry.CurrentUser.OpenSubKey(Key))
                return Matches(key);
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
            else if (Matches(key))
                key.DeleteValue(Name, false);
            if (Matches(key) != enabled) throw new IOException(Lang.L("cursor.startError"));
        }
    }
}
