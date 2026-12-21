// Independent of manual Next wallpaper. The daily playlist never goes back to an earlier date.
public sealed class DailyDesktop(string root, Func<string, Task<bool>> apply)
{
    private sealed record Displayed(DateOnly Day, string Folder, string Quality, string File, DateTimeOffset At);
    private readonly string statePath = Path.Combine(root, "daily-desktop.json");

    public void Reset() => File.Delete(statePath);

    // The worker wakes for this deadline or for a fresh regional check, whichever comes first.
    // A null deadline means that no further change is needed until the playlist changes.
    public async Task<DateTimeOffset?> UpdateAsync(DailySettings settings, DateTimeOffset now, Func<bool> active)
    {
        if (!settings.Enabled || !settings.SetDesktop || !settings.Valid || !active()) return null;
        var today = DateOnly.FromDateTime(now.DateTime);
        if (settings.Since > today) return null;
        var last = StateFiles.Read<Displayed>(statePath);
        if (last?.Day != today || last.Folder != settings.Folder || last.Quality != settings.Quality)
            last = null;
        if (last != null && settings.RotationMinutes == null) return null;

        var files = DailyDownloads.TodayFiles(root, settings, today)
            .Distinct().Where(file => Usable(file, settings.Quality)).ToList();
        if (files.Count == 0) return null;
        var current = last == null ? -1 : files.IndexOf(last.File);
        if (current >= 0 && files.Count == 1) return null;
        if (last != null && settings.RotationMinutes is int interval)
        {
            var due = last.At.AddMinutes(interval);
            if (now < due) return due;
        }

        var next = files[(current + 1) % files.Count];
        if (!active()) return null;
        if (!await apply(next)) throw new IOException("This desktop couldn’t set the wallpaper.");
        if (!active()) return null;
        StateFiles.Write(statePath, new Displayed(today, settings.Folder, settings.Quality, next, now));
        return files.Count > 1 && settings.RotationMinutes is int minutes ? now.AddMinutes(minutes) : null;
    }

    private static bool Usable(string path, string quality)
    {
        try
        {
            var file = new FileInfo(path);
            return file.Exists && !file.Attributes.HasFlag(FileAttributes.ReparsePoint)
                && JpegSize.Read(path) is { } size && WallpaperSize.Matches(quality, size);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return false; }
    }
}
