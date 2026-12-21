using System.Net;
using System.Net.Http.Headers;

public sealed record WallpaperSize(string Quality, JpegSize? Dimensions)
{
    public static readonly JpegSize[] Variants =
    [
        new(2560, 1600), new(2560, 1440), new(1920, 1200), new(1920, 1080),
        new(1366, 768), new(1280, 768), new(1280, 720), new(1024, 768),
        new(800, 600), new(640, 480),
        new(1440, 2560), new(1080, 1920), new(768, 1366), new(768, 1280),
        new(768, 1024), new(720, 1280), new(480, 800), new(480, 640)
    ];

    public static string Normalize(string quality) => quality switch
    {
        "uhd" => "4k",
        "1440p" => "2560x1440",
        "1080p" => "1920x1080",
        "720p" => "1280x720",
        _ => quality
    };

    public static bool IsSupported(string quality) =>
        Normalize(quality) is "4k" or "original" or "highest" ||
        Variants.Any(size => size.ToString() == Normalize(quality));

    public static bool Matches(string quality, JpegSize size) => Normalize(quality) switch
    {
        "4k" => size.Is4K,
        "highest" or "original" => true,
        var resolution => size.ToString() == resolution
    };
}

// A successful HTTP response can contain a placeholder or a different resolution.
// Only advertise a variant after checking its actual JPEG frame dimensions.
public sealed class ResolutionCatalog(HttpClient http)
{
    private const int ProbeLength = 16384;

    public async Task<List<WallpaperSize>> GetCommonAsync(IReadOnlyList<Wallpaper> photos, CancellationToken token)
    {
        if (photos.Count == 0) return [];
        using var slots = new SemaphoreSlim(5);
        async Task<WallpaperSize?> CheckAsync(JpegSize? requested)
        {
            var label = requested?.ToString() ?? "UHD";
            JpegSize? first = null;
            bool all4K = true, sameSize = true;
            foreach (var photo in photos)
            {
                await slots.WaitAsync(token);
                JpegSize? actual;
                try
                {
                    actual = await ProbeAsync(new ImageCandidate(photo.Primary, label), token);
                }
                finally
                {
                    slots.Release();
                }
                if (actual is not { } size || (requested.HasValue && size != requested)) return null;
                first ??= size;
                sameSize &= size == first;
                all4K &= size.Is4K;
            }
            return new WallpaperSize(requested.HasValue ? label : all4K ? "4k" : "original", sameSize ? first : null);
        }

        var tasks = WallpaperSize.Variants.Select(size => (JpegSize?)size).Prepend(null).Select(CheckAsync);
        var results = await Task.WhenAll(tasks);
        return results.OfType<WallpaperSize>().ToList();
    }

    private async Task<JpegSize?> ProbeAsync(ImageCandidate candidate, CancellationToken token)
    {
        using var timeout = CancellationTokenSource.CreateLinkedTokenSource(token);
        timeout.CancelAfter(TimeSpan.FromSeconds(8));
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, candidate.Uri);
            request.Headers.Range = new RangeHeaderValue(0, ProbeLength - 1);
            using var response = await http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, timeout.Token);
            if (response.StatusCode is not (HttpStatusCode.OK or HttpStatusCode.PartialContent)) return null;
            await using var stream = await response.Content.ReadAsStreamAsync(timeout.Token);
            var data = new byte[ProbeLength];
            int count = await stream.ReadAtLeastAsync(data, data.Length, throwOnEndOfStream: false, timeout.Token);
            using var header = new MemoryStream(data, 0, count, writable: false);
            var size = JpegSize.ReadHeader(header);
            return size is { Width: >= 320, Height: >= 320 } ? size : null;
        }
        catch (Exception ex) when (ex is HttpRequestException or IOException ||
            (ex is OperationCanceledException && !token.IsCancellationRequested))
        {
            return null;
        }
    }
}
