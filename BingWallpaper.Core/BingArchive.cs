using System.Globalization;
using System.Net.Http.Json;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;

public static class BingSettings
{
    public const int MaxDaysAvailable = 8;
    public const string BaseUrl = "https://www.bing.com";

    // en-AU serves Bing's Rest of World (ROW) collection.
    public static readonly string[] ArchiveMarkets =
    [
        "en-US", "en-IN", "en-GB", "en-CA", "fr-CA", "de-DE", "es-ES",
        "fr-FR", "it-IT", "ja-JP", "pt-BR", "zh-CN", "en-AU"
    ];
    public static readonly string[] LiveMarkets = [.. ArchiveMarkets, "ko-KR", "nb-NO"];
}

sealed class BingArchive(HttpClient http)
{
    private sealed record Feed(BingImage[] Images);

    private sealed record ArchiveEntry(
        DateOnly Date, string? Caption, string? Title, string? Copyright,
        [property: JsonPropertyName("bing_url")] string? BingUrl);

    public async Task<BingImage[]> GetImagesAsync(
        string market, DateOnly? date, int? days, CancellationToken token)
    {
        if (date is { } oldDate && IsHistorical(oldDate))
        {
            return await GetHistoricalAsync(market, oldDate, token);
        }

        // Fetch once per market. Multiple entries can refer to the same calendar day.
        var url = $"{BingSettings.BaseUrl}/HPImageArchive.aspx?format=js&idx=0&n={BingSettings.MaxDaysAvailable}&mkt={market}&uhd=1";
        var feed = await http.GetFromJsonAsync<Feed>(url, token);
        if (feed?.Images is not { Length: > 0 })
        {
            throw new InvalidDataException("Bing returned an empty archive.");
        }

        var images = feed.Images.Select(image => image with { Market = market })
            .OrderByDescending(image => image.Day).ToArray();
        if (date is { } target)
        {
            if (target < images[^1].Day && BingSettings.ArchiveMarkets.Contains(market))
            {
                return await GetHistoricalAsync(market, target, token);
            }
            return images.Where(image => image.Day == target).ToArray();
        }

        var latest = images.Select(image => image.Day).Distinct().Take(days ?? 1).ToHashSet();
        return images.Where(image => latest.Contains(image.Day)).ToArray();
    }

    public static bool IsHistorical(DateOnly date) =>
        date < DateOnly.FromDateTime(DateTime.Today).AddDays(-BingSettings.MaxDaysAvailable);

    private async Task<BingImage[]> GetHistoricalAsync(string market, DateOnly date, CancellationToken token)
    {
        if (!BingSettings.ArchiveMarkets.Contains(market))
        {
            throw new InvalidDataException($"No historical index for {market}.");
        }

        var parts = market.Split('-');
        var index = market == "en-AU" ? "ROW-en" : $"{parts[1]}-{parts[0]}";
        var entries = await http.GetFromJsonAsync<ArchiveEntry[]>($"https://bing.npanuhin.me/{index}.json", token)
            ?? throw new InvalidDataException("The historical index was empty.");

        // Only take Bing asset IDs from the index. Never fetch an arbitrary archive URL.
        return entries.Where(entry => entry.Date == date && entry.BingUrl is not null)
            .Select(entry => new BingImage
            {
                Market = market,
                StartDate = date.ToString("yyyyMMdd", CultureInfo.InvariantCulture),
                EndDate = date.AddDays(1).ToString("yyyyMMdd", CultureInfo.InvariantCulture),
                Url = entry.BingUrl!,
                Title = entry.Caption ?? entry.Title ?? "",
                Copyright = $"{entry.Title} {entry.Copyright}".Trim()
            }).ToArray();
    }
}

public sealed record BingImage
{
    public string Market { get; init; } = "";
    public string StartDate { get; init; } = "";
    public string FullStartDate { get; init; } = "";
    public string EndDate { get; init; } = "";
    public string Url { get; init; } = "";
    public string UrlBase { get; init; } = "";
    public string Copyright { get; init; } = "";
    public string CopyrightLink { get; init; } = "";
    public string Title { get; init; } = "";

    [JsonPropertyName("wp")]
    public bool? WallpaperAvailable { get; init; }

    public DateOnly Day
    {
        get
        {
            // Bing reports local midnight in UTC. Across these feeds it falls between
            // 15:00 the previous day (Japan) and 08:00 the same day (US Pacific).
            if (DateTime.TryParseExact(FullStartDate, "yyyyMMddHHmm", CultureInfo.InvariantCulture,
                    DateTimeStyles.None, out var utcStart))
            {
                return DateOnly.FromDateTime(utcStart.AddHours(12));
            }
            return DateOnly.ParseExact(StartDate, "yyyyMMdd", CultureInfo.InvariantCulture);
        }
    }

    public string AssetId
    {
        get
        {
            var source = string.IsNullOrWhiteSpace(UrlBase) ? Url : UrlBase;
            var match = Regex.Match(source ?? "", @"[?&]id=(OHR\.[\w.-]+?)(?:_(?:UHD|4K|\d+x\d+)\.jpg)?(?:&|$)",
                RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
            return match.Groups[1].Value;
        }
    }

    // Different regions use different language codes, numbers and titles for the same photo.
    public string Identifier => Regex.Replace(AssetId, @"^OHR\.|_(?:[a-z]{2,3}-[a-z]{2}|ROW)\d+$", "",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

    public string DisplayDate => Day.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture);
    public string TitleOrIdentifier => string.IsNullOrWhiteSpace(Title) ? Identifier : Title;
}
