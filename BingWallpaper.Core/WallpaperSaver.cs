using System.Net;
using System.Text.Json;
using System.Text.RegularExpressions;

public class DownloadOptions
{
    public string Market { get; init; } = "all";
    public string OutputDirectory { get; init; } = DefaultOutputDirectory();
    public string Quality { get; init; } = "4k";
    public bool IncludeNonWallpaperImages { get; init; }
    public bool Overwrite { get; init; }
    public bool SaveMetadata { get; init; }

    protected static string DefaultOutputDirectory()
    {
        var pictures = Environment.GetFolderPath(Environment.SpecialFolder.MyPictures);
        var root = string.IsNullOrWhiteSpace(pictures) ? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Pictures") : pictures;
        return Path.Combine(root, "Bing Wallpapers");
    }
}

public sealed record SavedWallpaper(DownloadStatus Status, string? Path);

public sealed class WallpaperSaver(HttpClient http, DownloadOptions options, Action<string>? log = null)
{
    private static readonly JsonSerializerOptions JsonOptions = new() { WriteIndented = true };

    public async Task<DownloadStatus> SaveAsync(Wallpaper photo, CancellationToken token) =>
        (await SaveFileAsync(photo, token)).Status;

    public async Task<SavedWallpaper> SaveFileAsync(Wallpaper photo, CancellationToken token)
    {
        token.ThrowIfCancellationRequested();
        Directory.CreateDirectory(options.OutputDirectory);
        var sources = photo.Sources;
        var image = sources[0];
        var markets = sources.Select(source => source.Market).Distinct().ToArray();
        var candidates = ImageCandidate.Build(sources, options.Quality).ToArray();
        var stem = Stem(image);
        if (!options.Overwrite && FindExisting(photo, candidates) is { } existing)
        {
            log?.Invoke($"  Already exists: {Path.GetFileName(existing)}");
            return new(DownloadStatus.Skipped, existing);
        }

        foreach (var candidate in candidates)
        {
            var path = Path.Combine(options.OutputDirectory, $"{stem}_{candidate.Label}.jpg");
            if (!options.Overwrite && File.Exists(path))
            {
                // Keep a previous low-resolution or damaged file intact.
                path = Path.Combine(options.OutputDirectory, $"{stem}_{candidate.Label}_verified.jpg");
                if (File.Exists(path)) continue;
            }
            if (await TryDownloadAsync(candidate, path, markets, token))
            {
                return new(DownloadStatus.Downloaded, path);
            }
        }

        var requirement = options.Quality is "4k" or "uhd" ? "4K JPEG (at least 3840x2160)" : $"{options.Quality} JPEG";
        log?.Invoke($"No valid {requirement} available for {image.DisplayDate} {image.Identifier}.");
        return new(DownloadStatus.Failed, null);
    }

    private string Stem(BingImage image)
    {
        // Use a stable photo ID even when a different region publishes first.
        var name = options.Market == "all" ? image.Identifier : $"{image.Market}_{image.Identifier}";
        return $"{image.DisplayDate}_{name}";
    }

    internal string? FindExisting(Wallpaper photo, ImageCandidate[]? candidates = null)
    {
        var sources = photo.Sources;
        var stem = Stem(photo.Primary);
        candidates ??= ImageCandidate.Build(sources, options.Quality).ToArray();
        var labels = candidates.Select(candidate => candidate.Label).Distinct().ToArray();
        // Older releases used the localized title. Only a matching JPEG of the
        // requested quality counts, never a sidecar or an unrelated resolution.
        var stems = new HashSet<string> { stem };
        foreach (var source in sources)
        {
            stems.Add($"{source.DisplayDate}_{source.Market}_{source.Identifier}");
            stems.Add($"{source.DisplayDate}_{source.Market}_{FileName.Sanitize(source.TitleOrIdentifier)}");
        }

        foreach (var name in stems)
        foreach (var label in labels)
        foreach (var suffix in new[] { ".jpg", "_verified.jpg" })
        {
            var path = Path.Combine(options.OutputDirectory, $"{name}_{label}{suffix}");
            if (File.Exists(path) && JpegSize.Read(path) is { } size && WallpaperSize.Matches(options.Quality, size))
            {
                return path;
            }
        }
        return null;
    }

    private async Task<bool> TryDownloadAsync(ImageCandidate candidate, string path, string[] markets, CancellationToken token)
    {
        var tempPath = Path.Combine(options.OutputDirectory, $"{Guid.NewGuid():N}.tmp");
        try
        {
            using var timeout = CancellationTokenSource.CreateLinkedTokenSource(token);
            timeout.CancelAfter(http.Timeout);
            using var response = await http.GetAsync(candidate.Uri, HttpCompletionOption.ResponseHeadersRead, timeout.Token);
            if (response.StatusCode == HttpStatusCode.NotFound)
            {
                return false;
            }
            response.EnsureSuccessStatusCode();
            if (response.Content.Headers.ContentType?.MediaType?.StartsWith("image/", StringComparison.OrdinalIgnoreCase) != true)
            {
                return false;
            }

            await using (var destination = File.Create(tempPath))
            {
                await response.Content.CopyToAsync(destination, timeout.Token);
            }

            if (JpegSize.Read(tempPath) is not { } size)
            {
                return false;
            }
            if (!WallpaperSize.Matches(options.Quality, size))
            {
                log?.Invoke($"  Rejected {candidate.Image.Market} {candidate.Label} ({size}).");
                return false;
            }

            token.ThrowIfCancellationRequested();
            File.Move(tempPath, path, overwrite: options.Overwrite);
            var bytes = new FileInfo(path).Length;
            log?.Invoke($"  Downloaded {Path.GetFileName(path)} ({size}, {Bytes.Format(bytes)})");
            log?.Invoke($"  {candidate.Image.Copyright}");
            if (options.SaveMetadata)
            {
                await SaveMetadataAsync(path, candidate, size, markets, bytes, token);
            }
            return true;
        }
        catch (Exception exception) when (exception is HttpRequestException ||
            (exception is OperationCanceledException && !token.IsCancellationRequested))
        {
            log?.Invoke($"  {candidate.Image.Market} {candidate.Label}: {exception.Message}");
            return false;
        }
        finally
        {
            File.Delete(tempPath);
        }
    }

    private async Task SaveMetadataAsync(
        string path, ImageCandidate candidate, JpegSize size, string[] markets, long bytes, CancellationToken token)
    {
        var image = candidate.Image;
        var metadata = new
        {
            DownloadedAtUtc = DateTimeOffset.UtcNow,
            FileName = Path.GetFileName(path),
            Bytes = bytes,
            size.Width,
            size.Height,
            QualityLabel = candidate.Label,
            SourceUri = candidate.Uri,
            image.Market,
            Markets = markets,
            WallpaperDate = image.DisplayDate,
            image.StartDate,
            image.EndDate,
            image.Title,
            image.Copyright,
            image.CopyrightLink
        };
        var target = Path.ChangeExtension(path, ".json");
        if (!options.Overwrite && File.Exists(target)) return;
        await using var output = new FileStream(target, options.Overwrite ? FileMode.Create : FileMode.CreateNew,
            FileAccess.Write, FileShare.None);
        await JsonSerializer.SerializeAsync(output, metadata, JsonOptions, token);
    }
}

public sealed record ImageCandidate(BingImage Image, string Label)
{
    public string Uri => $"{BingSettings.BaseUrl}/th?id={Image.AssetId}_{Label}.jpg";

    public static IEnumerable<ImageCandidate> Build(BingImage[] sources, string quality)
    {
        string[] labels = WallpaperSize.Normalize(quality) switch
        {
            "original" => ["UHD"],
            "highest" => ["UHD", "3840x2160", "4K", "2560x1440", "1920x1200", "1920x1080"],
            "4k" => ["UHD", "3840x2160", "4K"],
            var size when WallpaperSize.IsSupported(size) => [size],
            _ => throw new ArgumentException($"Unsupported resolution {quality}.")
        };

        // Try the original UHD in every region before alternative size suffixes.
        var distinct = sources.DistinctBy(source => source.AssetId, StringComparer.OrdinalIgnoreCase).ToArray();
        return labels.SelectMany(label => distinct.Select(source => new ImageCandidate(source, label)));
    }
}

static class FileName
{
    public static string Sanitize(string value)
    {
        var invalidCharacters = Path.GetInvalidFileNameChars().ToHashSet();
        var cleaned = new string(value
            .Select(character => invalidCharacters.Contains(character) ? '-' : character)
            .ToArray());
        cleaned = Regex.Replace(cleaned, @"\s+", " ").Trim();
        cleaned = Regex.Replace(cleaned, @"-+", "-").Trim('-', ' ');
        return string.IsNullOrWhiteSpace(cleaned) ? "BingWallpaper" : cleaned[..Math.Min(cleaned.Length, 80)];
    }
}

static class Bytes
{
    public static string Format(long value)
    {
        string[] units = ["B", "KB", "MB", "GB"];
        double size = value;
        var unit = 0;

        while (size >= 1024 && unit < units.Length - 1)
        {
            size /= 1024;
            unit++;
        }

        return $"{size:0.##} {units[unit]}";
    }
}

public enum DownloadStatus
{
    Downloaded,
    Skipped,
    Failed
}
