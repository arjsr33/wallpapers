using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

public sealed record DailySettings(
    bool Enabled, string Folder, string Quality, DateOnly Since, int? DeleteAfterDays = null)
{
    [System.Text.Json.Serialization.JsonIgnore]
    public bool Valid => Path.IsPathFullyQualified(Folder) && WallpaperSize.IsSupported(Quality) &&
        Since != default && DeleteAfterDays is null or (>= 1 and <= 3650);
}

public static class StateFiles
{
    public static string ForFolder(string root, string prefix, string folder)
    {
        var path = Path.TrimEndingDirectorySeparator(Path.GetFullPath(folder));
        if (OperatingSystem.IsWindows()) path = path.ToUpperInvariant();
        var key = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(path)));
        return Path.Combine(root, $"{prefix}-{key}.json");
    }

    public static T? Read<T>(string path) where T : class =>
        File.Exists(path) ? JsonSerializer.Deserialize<T>(File.ReadAllText(path)) : null;

    // Readers in other processes must see either the complete old or complete new settings.
    public static void Write<T>(string path, T data)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        var temp = $"{path}.{Guid.NewGuid():N}.tmp";
        try
        {
            File.WriteAllText(temp, JsonSerializer.Serialize(data));
            File.Move(temp, path, overwrite: true);
        }
        finally { File.Delete(temp); }
    }
}

public sealed class DailyDownloads(HttpClient http, string stateDirectory)
{
    private sealed record OwnedFile(string Name, DateTimeOffset Saved, DateTime ModifiedUtc, string Hash);
    private sealed class History
    {
        public Dictionary<string, DateOnly> Handled { get; init; } = [];
        public List<OwnedFile> Files { get; init; } = [];
    }

    // Only the background worker invokes this. Never adopt files found by scanning a folder.
    public async Task<string> RunAsync(DailySettings settings, DateTimeOffset now, CancellationToken token,
        Func<bool>? stillEnabled = null)
    {
        if (!settings.Enabled) return "Off";
        if (!settings.Valid) throw new InvalidDataException("Check your daily download settings.");
        void CheckEnabled()
        {
            token.ThrowIfCancellationRequested();
            if (stillEnabled?.Invoke() == false) throw new OperationCanceledException();
        }

        CheckEnabled();
        var path = StateFiles.ForFolder(stateDirectory, "daily", settings.Folder);
        var history = StateFiles.Read<History>(path) ?? new();
        var today = DateOnly.FromDateTime(now.DateTime);
        var earliest = today.AddDays(1 - BingSettings.MaxDaysAvailable);
        foreach (var key in history.Handled.Where(p => p.Value < earliest).Select(p => p.Key).ToList())
            history.Handled.Remove(key);

        var collection = await new WallpaperCatalog(http).LoadAsync(null, BingSettings.MaxDaysAvailable,
            "all", false, token);
        var saver = new WallpaperSaver(http, new DownloadOptions
        {
            OutputDirectory = settings.Folder, Quality = settings.Quality
        });
        int saved = 0, deleted = 0, failed = 0;
        foreach (var photo in collection.Photos)
        {
            var image = photo.Primary;
            if (image.Day < settings.Since || image.Day < earliest || image.Day > today) continue;
            var id = $"{image.DisplayDate}_{image.Identifier}_{settings.Quality}";
            if (history.Handled.ContainsKey(id)) continue;
            CheckEnabled();
            try
            {
                var result = await saver.SaveFileAsync(photo, token);
                if (result.Status == DownloadStatus.Failed) { failed++; continue; }
                if (result.Status == DownloadStatus.Downloaded)
                {
                    var file = new FileInfo(result.Path!);
                    history.Files.RemoveAll(f => f.Name == file.Name);
                    history.Files.Add(new(file.Name, now, file.LastWriteTimeUtc, Fingerprint(file.FullName)));
                    saved++;
                }
                // Remember skipped and expired items so late regional checks won't recreate them.
                history.Handled[id] = image.Day;
                StateFiles.Write(path, history);
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                failed++;
            }
        }

        if (settings.DeleteAfterDays is int days)
        {
            foreach (var file in history.Files.Where(f => f.Saved <= now.AddDays(-days)).ToList())
            {
                CheckEnabled();
                try
                {
                    if (Unchanged(settings.Folder, file))
                    {
                        CheckEnabled();
                        File.Delete(Path.Combine(settings.Folder, file.Name));
                        deleted++;
                    }
                    history.Files.Remove(file);
                }
                catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
                {
                    failed++;
                }
            }
        }
        CheckEnabled();
        StateFiles.Write(path, history);
        var report = $"{saved} saved · {deleted} deleted";
        if (failed > 0) report += $" · {failed} file errors";
        if (collection.Errors.Count > 0) report += $" · {collection.Errors.Count} region errors";
        if (!collection.Photos.Any(p => p.Primary.Day == today)) report += " · Waiting for today’s photos";
        return report;
    }

    private static bool Unchanged(string folder, OwnedFile file)
    {
        if (file.Name != Path.GetFileName(file.Name) || !file.Name.EndsWith(".jpg", StringComparison.Ordinal) ||
            new DirectoryInfo(folder).Attributes.HasFlag(FileAttributes.ReparsePoint)) return false;
        var info = new FileInfo(Path.Combine(folder, file.Name));
        return info.Exists && !info.Attributes.HasFlag(FileAttributes.ReparsePoint) &&
            info.LastWriteTimeUtc == file.ModifiedUtc && Fingerprint(info.FullName) == file.Hash;
    }

    private static string Fingerprint(string path)
    {
        using var stream = File.OpenRead(path);
        return Convert.ToHexString(SHA256.HashData(stream));
    }
}
