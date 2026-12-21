public sealed partial class DownloaderTests
{
    private string State => Path.Combine(output, "state");
    private string Photos => Path.Combine(output, "photos");
    private DailySettings Plan => new(true, Photos, "4k", Today);
    private static DateTimeOffset Now => new(DateTime.Today.AddHours(12));

    private HttpClient TestClient(Func<Uri, HttpResponseMessage> feed) => new(new Handler(uri =>
    {
        requests.Add(uri);
        return uri.AbsolutePath == "/th" ? Jpeg(3840, 2160) : feed(uri);
    }));

    [Fact]
    public async Task DailyOffDoesNotFetchOrWriteAnything()
    {
        using var http = TestClient(_ => throw new Exception());
        var worker = new DailyDownloads(http, State);
        Assert.Equal("Off", await worker.RunAsync(Plan with { Enabled = false }, Now, default));
        Assert.Empty(requests);
        Assert.False(Directory.Exists(output));
    }

    [Fact]
    public async Task DailyFiltersDatesChecksLateRegionsAndCatchesUpAfterSleep()
    {
        var late = false;
        using var http = TestClient(uri => Feed(
            Entry("Future_ROW1", Today.AddDays(1), "0800"),
            Entry(late && uri.Query.Contains("mkt=pt-BR") ? "Brazil_PT-BR2" : "Shared_ROW1", Today, "0800"),
            Entry("Before_ROW1", Today.AddDays(-1), "0800"),
            Entry("Restricted_ROW1", Today, "0800", false)));
        var worker = new DailyDownloads(http, State);
        await worker.RunAsync(Plan, Now, default);
        Assert.EndsWith("Shared_UHD.jpg", Assert.Single(Directory.GetFiles(Photos)));
        late = true;
        await worker.RunAsync(Plan, Now.AddHours(1), default);
        Assert.Equal(2, Directory.GetFiles(Photos).Length);
        await worker.RunAsync(Plan, Now.AddDays(2), default);
        Assert.Equal(3, Directory.GetFiles(Photos).Length);
        Assert.Equal(3, requests.Count(uri => uri.AbsolutePath == "/th"));
    }

    [Fact]
    public async Task DailyCleanupOnlyDeletesUnchangedOwnedPhotosAfterExactAge()
    {
        using var http = TestClient(_ => Feed(
            Entry("First_ROW1", Today, "0800"), Entry("Edit_ROW1", Today, "0800"),
            Entry("Manual_ROW1", Today, "0800"), Entry("Replace_ROW1", Today, "0800")));
        Directory.CreateDirectory(Photos);
        string Photo(string name) => Path.Combine(Photos, $"{Today:yyyy-MM-dd}_{name}_UHD.jpg");
        using var response = Jpeg(3840, 2160);
        var jpeg = await response.Content.ReadAsByteArrayAsync();
        File.WriteAllBytes(Photo("Manual"), jpeg);
        File.WriteAllBytes(Photo("Unrelated"), jpeg);
        var plan = Plan with { DeleteAfterDays = 2 };
        var worker = new DailyDownloads(http, State);
        await worker.RunAsync(plan, Now, default);
        var modified = File.GetLastWriteTimeUtc(Photo("Edit"));
        jpeg[90] = 128;
        File.WriteAllBytes(Photo("Edit"), jpeg);
        File.SetLastWriteTimeUtc(Photo("Edit"), modified);
        File.SetLastWriteTimeUtc(Photo("Replace"), DateTime.UtcNow.AddMinutes(-10));
        await worker.RunAsync(plan, Now.AddHours(47), default);
        Assert.Equal(5, Directory.GetFiles(Photos).Length);
        await worker.RunAsync(plan with { Enabled = false }, Now.AddHours(48), default);
        Assert.True(File.Exists(Photo("First")));
        await worker.RunAsync(plan, Now.AddHours(48), default);
        await worker.RunAsync(plan, Now.AddHours(49), default);
        Assert.False(File.Exists(Photo("First")));
        Assert.Equal(4, Directory.GetFiles(Photos).Length);
        Assert.Equal(3, requests.Count(uri => uri.AbsolutePath == "/th"));
    }

    [Fact]
    public async Task DailyPreservesSymlinkAndItsTarget()
    {
        if (!OperatingSystem.IsLinux()) return;
        using var http = TestClient(_ => Feed(Entry("Lake_ROW1", Today, "0800")));
        var worker = new DailyDownloads(http, State);
        await worker.RunAsync(Plan, Now, default);
        var photo = Assert.Single(Directory.GetFiles(Photos));
        var target = Path.Combine(output, "personal.jpg");
        File.Move(photo, target);
        File.CreateSymbolicLink(photo, target);
        await worker.RunAsync(Plan with { DeleteAfterDays = 1 }, Now.AddDays(2), default);
        Assert.True(File.Exists(photo));
        Assert.True(File.Exists(target));
    }

    [Fact]
    public async Task KeepForeverIsDefaultAndInvalidRetentionCannotRun()
    {
        using var http = TestClient(_ => Feed(Entry("Lake_ROW1", Today, "0800")));
        var worker = new DailyDownloads(http, State);
        await worker.RunAsync(Plan, Now, default);
        await worker.RunAsync(Plan, Now.AddYears(2), default);
        await Assert.ThrowsAsync<InvalidDataException>(() =>
            worker.RunAsync(Plan with { DeleteAfterDays = 0 }, Now.AddYears(2), default));
        Assert.Single(Directory.GetFiles(Photos));
    }

    [Fact]
    public async Task DisablingDuringFeedLookupPreventsDownloadsAndExpiry()
    {
        var enabled = true;
        using var http = TestClient(_ =>
        {
            enabled = false;
            return Feed(Entry("Lake_ROW1", Today, "0800"));
        });
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            new DailyDownloads(http, State).RunAsync(Plan, Now, default, () => enabled));
        Assert.All(requests, uri => Assert.NotEqual("/th", uri.AbsolutePath));
        Assert.False(Directory.Exists(output));
    }

    [Fact]
    public async Task ManualRotationResumesAcrossSessionsAndFallsBackToPreviousDay()
    {
        using var http = TestClient(_ => Feed(Entry("Lake_ROW1", Today, "0800"),
            Entry("Hill_ROW1", Today, "0800"), Entry("Tree_ROW1", Today.AddDays(-1), "0800")));
        var options = new DownloadOptions { OutputDirectory = Photos };
        async Task<RotationResult> Next() => await new WallpaperRotation(http, State)
            .NextAsync(options, Today, "all", default);
        Assert.Equal("Lake", (await Next()).Image.Identifier);
        Assert.Equal("Hill", (await Next()).Image.Identifier);
        Assert.Equal(Today.AddDays(-1), (await Next()).Image.Day);
        Assert.Equal(3, Directory.GetFiles(Photos).Length);
        Assert.Empty(Directory.GetFiles(State, "daily*"));
    }
}
