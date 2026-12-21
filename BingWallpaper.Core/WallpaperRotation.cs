public sealed record RotationResult(BingImage Image, string Path, bool Downloaded);

public sealed class WallpaperRotation(HttpClient http, string stateDirectory)
{
    private sealed class Rotation
    {
        public HashSet<string> Shown { get; init; } = [];
        public DateOnly? OlderDay { get; set; }
    }

    // Rotate independently of the daily worker, including when the worker has never been enabled.
    public async Task<RotationResult> NextAsync(DownloadOptions options, DateOnly start, string market,
        CancellationToken token)
    {
        var path = StateFiles.ForFolder(stateDirectory, $"rotation-{market}-{options.Quality}", options.OutputDirectory);
        var rotation = StateFiles.Read<Rotation>(path) ?? new();
        var catalog = new WallpaperCatalog(http);
        var saver = new WallpaperSaver(http, options);
        var recent = DateOnly.FromDateTime(DateTime.Today).AddDays(1 - BingSettings.MaxDaysAvailable);
        var day = start;
        for (var attempt = 0; attempt < 3; attempt++)
        {
            var live = day >= recent;
            var result = live
                ? await catalog.LoadAsync(null, BingSettings.MaxDaysAvailable, market, false, token)
                : await catalog.LoadAsync(day, null, market, false, token);
            foreach (var photo in result.Photos.Where(p => p.Primary.Day <= day))
            {
                var image = photo.Primary;
                if (rotation.Shown.Contains(image.Identifier)) continue;
                var file = await saver.SaveFileAsync(photo, token);
                if (file.Path == null) continue;

                rotation.Shown.Add(image.Identifier);
                if (!live) rotation.OlderDay = day;
                StateFiles.Write(path, rotation);
                return new(image, file.Path, file.Status == DownloadStatus.Downloaded);
            }

            if (result.Errors.Count > 0)
                throw new IOException("Some regions couldn’t be reached. Try again or choose a different region.");
            if (day == DateOnly.MinValue) break;
            day = live ? recent.AddDays(-1) : day.AddDays(-1);
            if (live && rotation.OlderDay is { } older && older < day) day = older;
        }
        throw new IOException("No more photos at this size nearby. Try another date, region or size.");
    }
}
