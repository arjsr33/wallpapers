// Manual Next wallpaper has a separate history. Folder rotation grants no deletion rights.
public sealed class DailyDesktop(string root, Func<string, Task<bool>> apply)
{
    private sealed record Displayed(DateOnly Day, string Folder, string Quality, string File, DateTimeOffset At,
        RotationSource Source = RotationSource.Today, int Days = 0, RotationOrder Order = RotationOrder.Newest,
        int Seed = 0);
    private readonly string statePath = Path.Combine(root, "daily-desktop.json");

    public void Reset() => File.Delete(statePath);

    public async Task<DateTimeOffset?> UpdateAsync(DailySettings settings, DateTimeOffset now, Func<bool> active)
    {
        if (!settings.Enabled || !settings.SetDesktop || !settings.Valid || !active()) return null;
        var today = DateOnly.FromDateTime(now.DateTime);
        if (settings.Since > today) return null;
        var interval = settings.RotationMinutes;
        // Switching off timed rotation restores the single daily Bing photo.
        var source = interval == null ? RotationSource.Today : settings.Source;
        var order = interval == null ? RotationOrder.Newest : settings.Order;
        int days = source == RotationSource.Custom ? settings.CustomDays : 0;
        var last = StateFiles.Read<Displayed>(statePath);
        if (last != null && (last.Folder != settings.Folder || last.Quality != settings.Quality ||
            last.Source != source || last.Days != days || last.Order != order ||
            (source == RotationSource.Today && last.Day != today))) last = null;
        if (last != null)
        {
            if (interval == null) return null;
            var due = last.At.AddMinutes(interval.Value);
            if (now < due) return due;
        }

        var files = source == RotationSource.Today
            ? DailyDownloads.TodayFiles(root, settings, today).Distinct()
                .Where(file => Usable(file, settings.Quality)).ToList()
            : RotationLibrary.ListFiles(settings, today, active);
        // Recheck a one-photo or empty folder for new arrivals without a network request.
        DateTimeOffset? retry = source == RotationSource.Today ? null : now.AddMinutes(interval!.Value);
        if (files.Count == 0) return retry;
        int seed = last?.Seed ?? Random.Shared.Next();
        if (order == RotationOrder.Shuffle)
            new Random(seed).Shuffle(System.Runtime.InteropServices.CollectionsMarshal.AsSpan(files));
        else if (source == RotationSource.Today && order == RotationOrder.Oldest)
            files.Reverse();

        int current = last == null ? -1 : files.IndexOf(last.File);
        for (int i = 1; i <= files.Count; i++)
        {
            var next = files[(current + i) % files.Count];
            if (next == last?.File) continue;
            if (!active()) return null;
            try
            {
                var info = new FileInfo(next);
                if (!info.Exists || info.Attributes.HasFlag(FileAttributes.ReparsePoint)) continue;
                if (!await apply(next)) throw new IOException("This desktop couldn’t set the wallpaper.");
            }
            catch (Exception ex) when (ex is InvalidDataException or FileNotFoundException or UnauthorizedAccessException)
            {
                continue;
            }
            if (!active()) return null;
            StateFiles.Write(statePath, new Displayed(today, settings.Folder, settings.Quality, next, now,
                source, days, order, seed));
            return files.Count > 1 && interval is int minutes ? now.AddMinutes(minutes) : retry;
        }
        return retry;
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
