sealed class BingWallpaperDownloader(HttpClient http, CommandLineOptions options)
{
    public async Task<RunResult> RunAsync(CancellationToken token)
    {
        var period = options.TargetDate is { } target ? $"Date: {target:yyyy-MM-dd}" : $"Recent days: {options.Days}";
        Console.WriteLine($"{period} | Market: {options.Market} | Quality: {options.Quality}");
        if (options.TargetDate is { } date && date < DateOnly.FromDateTime(DateTime.Today).AddDays(-BingSettings.MaxDaysAvailable))
            Console.WriteLine("Looking up historical Bing image IDs at bing.npanuhin.me.");
        if (!options.DryRun)
        {
            Directory.CreateDirectory(options.OutputDirectory);
            Console.WriteLine($"Saving to: {options.OutputDirectory}");
        }

        var result = await new WallpaperCatalog(http).LoadAsync(options.TargetDate, options.Days, options.Market,
            options.IncludeNonWallpaperImages, token);
        var failed = result.Errors.Count;
        var downloaded = 0;
        var skipped = result.Unavailable;
        foreach (var error in result.Errors)
            Console.Error.WriteLine(error);
        if (skipped > 0)
            Console.WriteLine($"Bing marks {skipped} photos as unavailable for wallpaper use.");

        if (result.Missing.Count > 0)
        {
            Console.WriteLine($"No entry for {options.TargetDate:yyyy-MM-dd} in: {string.Join(", ", result.Missing)}.");
            if (options.TargetDate == DateOnly.FromDateTime(DateTime.Today))
            {
                Console.WriteLine("Regions publish at different times. Run again later to check for new photos.");
            }
        }

        if (result.Photos.Count == 0 && skipped == 0 && failed == 0)
        {
            Console.Error.WriteLine("No matching Bing wallpapers were found.");
            failed++;
        }

        var saver = new WallpaperSaver(http, options, Console.WriteLine);
        foreach (var photo in result.Photos)
        {
            token.ThrowIfCancellationRequested();
            var image = photo.Primary;
            var markets = photo.Sources.Select(source => source.Market).Distinct();
            Console.WriteLine($"{image.DisplayDate} {image.TitleOrIdentifier} [{string.Join(", ", markets)}]");
            if (options.DryRun)
            {
                foreach (var candidate in ImageCandidate.Build(photo.Sources, options.Quality))
                    Console.WriteLine($"  {candidate.Uri}");
                skipped++;
                continue;
            }

            try
            {
                switch (await saver.SaveAsync(photo, token))
                {
                    case DownloadStatus.Downloaded: downloaded++; break;
                    case DownloadStatus.Skipped: skipped++; break;
                    case DownloadStatus.Failed: failed++; break;
                }
            }
            catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
            {
                Console.Error.WriteLine($"{image.Identifier}: {exception.Message}");
                failed++;
            }
        }

        Console.WriteLine($"Distinct photos: {result.Photos.Count + result.Unavailable}, downloaded: {downloaded}, skipped: {skipped}, failed: {failed}");
        return new RunResult(downloaded, skipped, failed);
    }
}

sealed record RunResult(int DownloadedCount, int SkippedCount, int FailedCount);
