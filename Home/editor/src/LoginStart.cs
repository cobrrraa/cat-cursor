using System;
using System.IO;
using Microsoft.Win32;

static class LoginStart
{
    const string Key = @"Software\Microsoft\Windows\CurrentVersion\Run";
    public static string RegistryName = "CatCursorHomeRustExperimental";
    const string Flag = "--startup";

    public static string TargetExe = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "CatCursorHomeRust.exe");
    static string Command => "\"" + TargetExe + "\" " + Flag;
    public static bool Background(string[] args) => args.Length == 1 && args[0] == Flag;

    static string Target(RegistryKey key)
    {
        var value = (key?.GetValue(RegistryName) as string)?.Trim();
        if (string.IsNullOrEmpty(value) || !value.EndsWith(Flag, StringComparison.Ordinal)) return null;
        int split = value.Length - Flag.Length;
        if (split == 0 || !char.IsWhiteSpace(value[split - 1])) return null;
        var path = value.Substring(0, split).Trim().Trim('"');
        return path.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) && path.IndexOf('"') < 0 ? path : null;
    }

    static bool Current(string path) =>
        string.Equals(path, TargetExe, StringComparison.OrdinalIgnoreCase);

    static string Registered()
    {
        try
        {
            using (var key = Registry.CurrentUser.OpenSubKey(Key)) return Target(key);
        }
        catch (Exception e) when (AccessError(e)) { return null; }
    }

    public static bool Enabled() => Current(Registered());
    public static string OtherCopy()
    {
        var path = Registered();
        return Current(path) ? null : path;
    }
    public static bool AccessError(Exception e) => e is UnauthorizedAccessException ||
        e is System.Security.SecurityException || e is IOException || e is ArgumentException;

    public static void Set(bool enabled)
    {
        if (enabled && Command.Length > 260) throw new IOException(Lang.L("cursor.pathLong"));
        using (var key = enabled ? Registry.CurrentUser.CreateSubKey(Key) : Registry.CurrentUser.OpenSubKey(Key, true))
        {
            if (enabled) key.SetValue(RegistryName, Command, RegistryValueKind.String);
            else if (Current(Target(key)))
                key.DeleteValue(RegistryName, false);
            if (Current(Target(key)) != enabled) throw new IOException(Lang.L("cursor.startError"));
        }
    }
}
