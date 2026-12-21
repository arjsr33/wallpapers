using System.Collections.Concurrent;
using System.Net;
using System.Net.Http.Json;
using System.Text.Json;

public sealed partial class DownloaderTests : IDisposable
{
    private readonly string output = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString("N"));
    private readonly ConcurrentBag<Uri> requests = [];
    private static readonly DateOnly Today = DateOnly.FromDateTime(DateTime.Today);

    [Fact]
    public void DefaultsToLocalTodayAcrossMarketsIn4K()
    {
        var options = CommandLineOptions.Parse([]);
        Assert.Equal(Today, options.TargetDate);
        Assert.Equal("all", options.Market);
        Assert.Equal("4k", options.Quality);
    }

    [Theory]
    [InlineData("2024-02-29")]
    [InlineData("20240229")]
    public void DateFormatsAreAccepted(string value) =>
        Assert.Equal(new DateOnly(2024, 2, 29), CommandLineOptions.Parse(["--date", value]).TargetDate);

    [Theory]
    [InlineData("--date 2025-02-29")]
    [InlineData("--date 9999-12-31")]
    [InlineData("--days 0")]
    [InlineData("--date 2024-02-29 --days 1")]
    [InlineData("--days 2 --pick-date")]
    [InlineData("--market ../../")]
    public void InvalidOptionsAreRejected(string input) =>
        Assert.Throws<ArgumentException>(() => CommandLineOptions.Parse(input.Split(' ')));

    [Fact]
    public async Task PickerOnlyOffersVerifiedSizesSharedBySelectedPhotos()
    {
        using var http = new HttpClient(new RangeHandler());
        var collection = new ResolutionCatalog(http);
        Wallpaper BuildPhoto(string name) => new([new BingImage { UrlBase = $"/th?id=OHR.{name}_EN-US123" }]);
        var lake = BuildPhoto("Lake");
        var bridge = BuildPhoto("Bridge");
        var shared = await collection.GetCommonAsync([lake, bridge], CancellationToken.None);
        Assert.Equal(["4k", "1080x1920"], shared.Select(option => option.Quality));
        Assert.Equal(new JpegSize(3840, 2160), shared[0].Dimensions);
        var single = await collection.GetCommonAsync([lake], CancellationToken.None);
        Assert.Equal(["4k", "1920x1200", "1080x1920"], single.Select(option => option.Quality));
    }

    private sealed class RangeHandler : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken token)
        {
            Assert.Equal("bytes=0-16383", request.Headers.Range?.ToString());
            var query = request.RequestUri!.Query;
            var response = query switch
            {
                var q when q.EndsWith("_UHD.jpg") => Jpeg(3840, 2160),
                var q when q.EndsWith("_1080x1920.jpg") => Jpeg(1080, 1920),
                var q when q.Contains("Lake") && q.EndsWith("_1920x1200.jpg") => Jpeg(1920, 1200),
                var q when q.EndsWith("_1280x720.jpg") => Jpeg(640, 480),
                _ => new HttpResponseMessage(HttpStatusCode.NotFound)
            };
            if (response.IsSuccessStatusCode) response.StatusCode = HttpStatusCode.PartialContent;
            return Task.FromResult(response);
        }
    }

    [Theory]
    [InlineData("720p", 1280, 720)]
    [InlineData("1080x1920", 1080, 1920)]
    [InlineData("1920x1200", 1920, 1200)]
    public async Task ExplicitResolutionSavesExactSizeOnly(string quality, int width, int height)
    {
        var respondWithCorrectSize = false;
        HttpResponseMessage Respond(Uri uri)
        {
            if (uri.AbsolutePath != "/th") return Feed(Entry("Lake_EN-US123", Today, "0800"));
            Assert.EndsWith($"_{width}x{height}.jpg", uri.Query);
            return respondWithCorrectSize ? Jpeg(width, height) : Jpeg(3840, 2160);
        }
        string[] args = ["--market", "en-US", "-q", quality];
        Assert.Equal(1, (await RunAsync(Respond, args)).FailedCount);
        Assert.Empty(Directory.GetFiles(output));
        respondWithCorrectSize = true;
        Assert.Equal(1, (await RunAsync(Respond, args)).DownloadedCount);
        Assert.Equal(new JpegSize(width, height), JpegSize.Read(Assert.Single(Directory.GetFiles(output))));
        Assert.Equal(1, (await RunAsync(Respond, args)).SkippedCount);
    }

    [Fact]
    public async Task GalleryListsPreviewsAndSavesOnlyTheSelectedPhotoIn4K()
    {
        using var http = new HttpClient(new Handler(uri =>
        {
            requests.Add(uri);
            return uri.AbsolutePath == "/th" ? Jpeg(3840, 2160)
                : Feed(Entry("Lake_EN-US1", Today, "0800"), Entry("Bridge_EN-US2", Today, "0800"));
        }));
        var gallery = await new WallpaperCatalog(http).LoadAsync(Today, null, "en-US", false, CancellationToken.None);
        Assert.Equal(2, gallery.Photos.Count);
        Assert.Single(requests);
        Assert.False(Directory.Exists(output));
        var chosen = gallery.Photos[1];
        Assert.EndsWith("_1366x768.jpg", Assert.Single(chosen.PreviewUrls));

        var saver = new WallpaperSaver(http, new DownloadOptions { OutputDirectory = output });
        Assert.Equal(DownloadStatus.Downloaded, await saver.SaveAsync(chosen, CancellationToken.None));
        var file = Assert.Single(Directory.GetFiles(output));
        Assert.EndsWith("_Bridge_UHD.jpg", file);
        Assert.Equal(new JpegSize(3840, 2160), JpegSize.Read(file));
        Assert.Single(requests, uri => uri.AbsolutePath == "/th" && uri.Query.EndsWith("Bridge_EN-US2_UHD.jpg"));
        Assert.Equal(2, requests.Count);
    }

    [Fact]
    public async Task CancelledDownloadCreatesNoFilesAndMakesNoRequest()
    {
        using var http = new HttpClient(new Handler(_ => throw new InvalidOperationException()));
        var saver = new WallpaperSaver(http, new DownloadOptions { OutputDirectory = output });
        var photo = new Wallpaper([new BingImage { StartDate = "20240513", UrlBase = "/th?id=OHR.Lake_EN-US1" }]);
        await Assert.ThrowsAnyAsync<OperationCanceledException>(
            () => saver.SaveAsync(photo, new CancellationToken(canceled: true)));
        Assert.False(Directory.Exists(output));
    }

    [Fact]
    public async Task DownloadsAllDistinctPhotosForLocalDayAndRetriesAnotherMarket()
    {
        var day = Today.AddDays(-1);
        HttpResponseMessage Respond(Uri uri)
        {
            if (uri.AbsolutePath == "/th")
            {
                return uri.Query.Contains("EN-US") ? Jpeg(1920, 1080) : Jpeg(3840, 2160);
            }

            if (uri.Query.Contains("mkt=en-US"))
            {
                return Feed(Entry("Lake_EN-US123", day, "0800"), Entry("Other_EN-US4", day.AddDays(-1), "0800"));
            }
            if (uri.Query.Contains("mkt=en-IN"))
            {
                return Feed(Entry("Lake_EN-IN456", day.AddDays(-1), "1830"),
                    Entry("Mountain_EN-IN999", day.AddDays(-1), "1830"),
                    Entry("Unavailable_EN-IN0", day.AddDays(-1), "1830", false));
            }
            return Feed(Entry("Mountain_ROW789", day, "0800"));
        }

        string[] args = ["--date", day.ToString("yyyy-MM-dd"), "--metadata"];
        Assert.Equal(new RunResult(2, 1, 0), await RunAsync(Respond, args));
        Assert.Equal(BingSettings.LiveMarkets.Length, requests.Count(uri => uri.AbsolutePath != "/th"));
        Assert.Equal(3, requests.Count(uri => uri.AbsolutePath == "/th"));
        Assert.Equal(2, Directory.GetFiles(output, "*.jpg").Length);
        using var metadata = JsonDocument.Parse(File.ReadAllText(Path.Combine(output, $"{day:yyyy-MM-dd}_Lake_UHD.json")));
        Assert.Equal("en-IN", metadata.RootElement.GetProperty("Market").GetString());
        Assert.Equal(3840, metadata.RootElement.GetProperty("Width").GetInt32());
        Assert.Equal(2160, metadata.RootElement.GetProperty("Height").GetInt32());

        requests.Clear();
        Assert.Equal(new RunResult(0, 3, 0), await RunAsync(Respond, args));
        Assert.DoesNotContain(requests, uri => uri.AbsolutePath == "/th");
    }

    [Theory]
    [InlineData(1920, 1080, true)]
    [InlineData(3840, 2159, true)]
    [InlineData(3839, 2160, true)]
    [InlineData(3840, 2160, false)]
    public async Task StrictModeNeverSavesSmallOrTruncatedResponses(int width, int height, bool complete)
    {
        var result = await RunAsync(uri => uri.AbsolutePath == "/th"
            ? Jpeg(width, height, complete)
            : Feed(Entry("Test_EN-US123", Today, "0800")), "--market", "en-US", "--quality", "uhd");

        Assert.Equal(1, result.FailedCount);
        Assert.Empty(Directory.GetFiles(output));
        Assert.DoesNotContain(requests, uri => uri.Query.Contains("1920x1080"));
    }

    [Fact]
    public async Task ExistingSmallerImageAndSidecarDoNotBlock4K()
    {
        Directory.CreateDirectory(output);
        var stem = Path.Combine(output, $"{Today:yyyy-MM-dd}_en-US_Test");
        File.WriteAllText(stem + "_UHD.json", "{}");
        using var small = Jpeg(1920, 1080);
        File.WriteAllBytes(stem + "_1920x1080.jpg", await small.Content.ReadAsByteArrayAsync());
        var result = await RunAsync(uri => uri.AbsolutePath == "/th"
            ? Jpeg(4096, 2304)
            : Feed(Entry("Test_EN-US123", Today, "0800")), "--market", "en-US");

        Assert.Equal(1, result.DownloadedCount);
        Assert.Equal(new JpegSize(4096, 2304), JpegSize.Read(stem + "_UHD.jpg"));
        Assert.Equal(new JpegSize(1920, 1080), JpegSize.Read(stem + "_1920x1080.jpg"));
    }

    [Fact]
    public async Task RecognizesLegacyTitleWithoutDuplicatingThePhotoAcrossMarkets()
    {
        Directory.CreateDirectory(output);
        var legacy = Path.Combine(output, $"{Today:yyyy-MM-dd}_en-US_Lake at sunset_UHD.jpg");
        using var original = Jpeg(3840, 2160);
        File.WriteAllBytes(legacy, await original.Content.ReadAsByteArrayAsync());
        var result = await RunAsync(_ => Feed(new
        {
            startdate = Today.ToString("yyyyMMdd"),
            urlbase = "/th?id=OHR.Lake_EN-US123",
            title = "Lake at sunset"
        }));

        Assert.Equal(new RunResult(0, 1, 0), result);
        Assert.DoesNotContain(requests, uri => uri.AbsolutePath == "/th");
        Assert.Equal(legacy, Assert.Single(Directory.GetFiles(output)));
    }

    [Fact]
    public async Task WrongSizeUnderUhdNameIsPreservedAndReplacedByOneVerifiedCopy()
    {
        Directory.CreateDirectory(output);
        var stem = Path.Combine(output, $"{Today:yyyy-MM-dd}_en-US_Lake_UHD");
        using var small = Jpeg(1920, 1080);
        File.WriteAllBytes(stem + ".jpg", await small.Content.ReadAsByteArrayAsync());
        HttpResponseMessage Respond(Uri uri) => uri.AbsolutePath == "/th"
            ? Jpeg(3840, 2160) : Feed(Entry("Lake_EN-US123", Today, "0800"));

        Assert.Equal(new RunResult(1, 0, 0), await RunAsync(Respond, "-m", "en-US"));
        Assert.Equal(new RunResult(0, 1, 0), await RunAsync(Respond, "-m", "en-US"));
        Assert.Equal(new JpegSize(1920, 1080), JpegSize.Read(stem + ".jpg"));
        Assert.Equal(new JpegSize(3840, 2160), JpegSize.Read(stem + "_verified.jpg"));
    }

    [Fact]
    public async Task KeepsUsableEntriesInAFeedWithAnInvalidImageId()
    {
        var result = await RunAsync(uri => uri.AbsolutePath == "/th" ? Jpeg(3840, 2160) :
            Feed(Entry("Test_EN-US123", Today, "0800"), new { startdate = Today.ToString("yyyyMMdd") }),
            "--market", "en-US");
        Assert.Equal(new RunResult(1, 0, 1), result);
    }

    [Fact]
    public async Task HistoricalIndexMatchesExactDateAndDownloadsOnlyFromBing()
    {
        var entries = new[]
        {
            new { date = "2024-05-12", bing_url = "https://bing.com/th?id=OHR.Wrong_EN-US1_UHD.jpg" },
            new { date = "2024-05-13", bing_url = "https://bing.com/th?id=OHR.Right_EN-US2_UHD.jpg" }
        };
        var result = await RunAsync(uri => uri.Host == "bing.npanuhin.me"
            ? new HttpResponseMessage { Content = JsonContent.Create(entries) }
            : Jpeg(3840, 2160), "--date", "20240513", "-m", "en-US");

        Assert.Equal(1, result.DownloadedCount);
        Assert.Equal(2, requests.Count);
        Assert.Contains(requests, uri => uri.AbsoluteUri == "https://www.bing.com/th?id=OHR.Right_EN-US2_UHD.jpg");
    }

    [Fact]
    public async Task DoesNotReplaceTodaysMissingPhotoWithYesterdays()
    {
        var result = await RunAsync(_ => Feed(Entry("Yesterday_EN-US1", Today.AddDays(-1), "0800")), "-m", "en-US");
        Assert.Equal(1, result.FailedCount);
        Assert.Single(requests);
        Assert.Empty(Directory.GetFiles(output));
    }

    [Fact]
    public async Task DryRunShowsLastTwoDaysWithoutCreatingFilesOrFetchingImages()
    {
        var result = await RunAsync(_ => Feed(Entry("First_EN-US1", Today, "0800"),
            Entry("Second_EN-US2", Today.AddDays(-1), "0800"), Entry("Third_EN-US3", Today.AddDays(-2), "0800")),
            "--days", "2", "--market", "en-US", "--dry-run");

        Assert.Equal(new RunResult(0, 2, 0), result);
        Assert.Single(requests);
        Assert.False(Directory.Exists(output));
    }

    [Fact]
    public async Task OneFailedFeedDoesNotBlockTheOthers()
    {
        var result = await RunAsync(uri => uri.Query.Contains("mkt=en-US")
            ? new HttpResponseMessage(HttpStatusCode.ServiceUnavailable)
            : uri.AbsolutePath == "/th" ? Jpeg(3840, 2160) : Feed(Entry("Lake_ROW123", Today, "0800")));
        Assert.Equal(new RunResult(1, 0, 1), result);
    }

    private async Task<RunResult> RunAsync(Func<Uri, HttpResponseMessage> respond, params string[] args)
    {
        using var http = new HttpClient(new Handler(uri =>
        {
            requests.Add(uri);
            return respond(uri);
        }));
        var options = CommandLineOptions.Parse(["--output", output, .. args]);
        return await new BingWallpaperDownloader(http, options).RunAsync(CancellationToken.None);
    }

    private sealed class Handler(Func<Uri, HttpResponseMessage> respond) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken token) =>
            Task.FromResult(respond(request.RequestUri!));
    }

    private static object Entry(string id, DateOnly start, string hour, bool wp = true) => new
    {
        startdate = start.ToString("yyyyMMdd"),
        fullstartdate = $"{start:yyyyMMdd}{hour}",
        urlbase = $"/th?id=OHR.{id}",
        wp
    };

    private static HttpResponseMessage Feed(params object[] images) =>
        new() { Content = JsonContent.Create(new { images }) };

    // Minimal JPEG marker fixture for the frame-size reader, with a progressive frame.
    private static HttpResponseMessage Jpeg(int width, int height, bool complete = true)
    {
        var data = new byte[12_000];
        byte[] header = [0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xc2, 0, 11, 8,
            (byte)(height >> 8), (byte)height, (byte)(width >> 8), (byte)width, 1, 1, 0x11, 0];
        header.CopyTo(data, 0);
        data[^2] = 0xff;
        data[^1] = complete ? (byte)0xd9 : (byte)0;
        var content = new ByteArrayContent(data);
        content.Headers.ContentType = new("image/jpeg");
        return new HttpResponseMessage { Content = content };
    }

    public void Dispose()
    {
        if (Directory.Exists(output))
        {
            Directory.Delete(output, recursive: true);
        }
    }
}
