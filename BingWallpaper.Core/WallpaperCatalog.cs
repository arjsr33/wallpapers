using System.Net;
using System.Net.Http.Headers;
using System.Text.Json;

public sealed record Wallpaper(BingImage[] Sources)
{
    public BingImage Primary => Sources[0];
    public IEnumerable<string> PreviewUrls => Sources.DistinctBy(image => image.AssetId)
        .Select(image => $"{BingSettings.BaseUrl}/th?id={image.AssetId}_1366x768.jpg");
}

public sealed record CollectionResult(
    List<Wallpaper> Photos, string[] Markets, List<string> Missing, List<string> Errors, int Unavailable);

public sealed class WallpaperCatalog(HttpClient http)
{
    private readonly BingArchive archive = new(http);

    public static HttpClient CreateHttpClient()
    {
        // Bing sets cookies for the last requested market. Keep each lookup independent.
        var http = new HttpClient(new HttpClientHandler
        {
            UseCookies = false,
            AutomaticDecompression = DecompressionMethods.All
        })
        {
            Timeout = TimeSpan.FromSeconds(45)
        };
        http.DefaultRequestHeaders.UserAgent.ParseAdd("BingWallpaperDownloader/3.0");
        http.DefaultRequestHeaders.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
        http.DefaultRequestHeaders.Accept.Add(new MediaTypeWithQualityHeaderValue("image/*"));
        return http;
    }

    public async Task<CollectionResult> LoadAsync(DateOnly? date, int? days, string marketFilter,
        bool includeNonWallpaper, CancellationToken token)
    {
        var historical = date is { } chosen && BingArchive.IsHistorical(chosen);
        string[] markets = marketFilter == "all"
            ? historical ? BingSettings.ArchiveMarkets : BingSettings.LiveMarkets
            : [marketFilter];

        var errors = new List<string>();
        var missing = new List<string>();
        var images = new List<BingImage>();
        // Keep market preference deterministic even when requests complete out of order.
        foreach (var batch in markets.Chunk(4))
        {
            token.ThrowIfCancellationRequested();
            var results = await Task.WhenAll(batch.Select(market => ReadMarketAsync(market, date, days, token)));
            foreach (var (market, entries, error) in results)
            {
                if (error is not null)
                {
                    errors.Add($"{market}: {error}");
                }
                else if (entries.Length == 0)
                {
                    missing.Add(market);
                }
                images.AddRange(entries);
            }
        }

        var photos = new List<Wallpaper>();
        var unavailable = 0;
        var groups = images.GroupBy(image => $"{image.DisplayDate}_{image.Identifier}", StringComparer.OrdinalIgnoreCase)
            .OrderByDescending(group => group.First().Day);
        foreach (var group in groups)
        {
            var sources = group.Where(image => image.WallpaperAvailable != false || includeNonWallpaper).ToArray();
            if (sources.Length > 0)
                photos.Add(new Wallpaper(sources));
            else
                unavailable++;
        }
        return new CollectionResult(photos, markets, missing, errors, unavailable);
    }

    private async Task<(string Market, BingImage[] Entries, string? Error)> ReadMarketAsync(
        string market, DateOnly? date, int? days, CancellationToken token)
    {
        try
        {
            var entries = await archive.GetImagesAsync(market, date, days, token);
            var usable = entries.Where(entry => !string.IsNullOrWhiteSpace(entry.Identifier)).ToArray();
            var error = usable.Length == entries.Length ? null : "Some entries have unusable Bing image IDs.";
            return (market, usable, error);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
            throw;
        }
        catch (Exception exception) when (exception is HttpRequestException or IOException or InvalidDataException
            or JsonException or FormatException or OperationCanceledException)
        {
            return (market, [], exception.Message);
        }
    }

}
