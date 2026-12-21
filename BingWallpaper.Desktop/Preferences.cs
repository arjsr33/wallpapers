using System.Text.Json;

namespace BingWallpaper.Desktop;

internal sealed record Preferences(string Folder, bool FullHD, bool SaveMetadata, string? Resolution = null)
{
    private static readonly string FilePath = PreferencesPath();

    private static string PreferencesPath()
    {
        // A fresh Linux account may not have created its data directory yet.
        var root = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData,
            Environment.SpecialFolderOption.DoNotVerify);
        if (!Path.IsPathFullyQualified(root))
            root = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".local", "share");
        return Path.Combine(root, "BingWallpapers", "preferences.json");
    }

    public static Preferences Load()
    {
        try
        {
            var prefs = JsonSerializer.Deserialize<Preferences>(File.ReadAllText(FilePath));
            if (prefs != null && Path.IsPathFullyQualified(prefs.Folder)) return prefs;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or ArgumentException)
        {
            // A missing or unreadable preference file need not prevent browsing.
        }
        return new Preferences(new DownloadOptions().OutputDirectory, false, false);
    }

    public void Save()
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(FilePath)!);
            File.WriteAllText(FilePath, JsonSerializer.Serialize(this));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // The user's selection still applies to this session.
        }
    }
}
