using System.Text.Json;

public sealed partial class DownloaderTests
{
    private readonly List<string> displayed = [];

    private DailyDesktop Desktop() => new(State, path =>
    {
        displayed.Add(Path.GetFileName(path));
        return Task.FromResult(true);
    });

    private async Task PrepareTodayAsync(DailySettings plan)
    {
        using var http = TestClient(_ => Feed(
            Entry("Lake_ROW1", Today, "0800"), Entry("Hill_ROW2", Today, "0800"),
            Entry("Yesterday_ROW3", Today.AddDays(-1), "0800")));
        await new DailyDownloads(http, State).RunAsync(plan, Now, default);
    }

    [Fact]
    public async Task UpgradeAndDisabledSettingsCannotChangeTheDesktop()
    {
        var old = JsonSerializer.Serialize(new { Enabled = true, Folder = Photos, Quality = "4k", Since = Today });
        var plan = JsonSerializer.Deserialize<DailySettings>(old)!;
        Assert.True(plan.Valid);
        Assert.False(plan.SetDesktop);
        Assert.Null(plan.RotationMinutes);
        await PrepareTodayAsync(plan);
        var desktop = Desktop();
        await desktop.UpdateAsync(plan, Now, () => true);
        await desktop.UpdateAsync(plan with { Enabled = false, SetDesktop = true }, Now, () => true);
        await desktop.UpdateAsync(plan with { SetDesktop = true }, Now, () => false);
        Assert.Empty(displayed);
        Assert.False(File.Exists(Path.Combine(State, "daily-desktop.json")));
    }

    [Fact]
    public async Task RotationWrapsAtTheSelectedIntervalAndSurvivesRestart()
    {
        var plan = Plan with { Since = Today.AddDays(-1), SetDesktop = true, RotationMinutes = 7 };
        await PrepareTodayAsync(plan);
        var calls = requests.Count;
        Assert.Equal(Now.AddMinutes(7), await Desktop().UpdateAsync(plan, Now, () => true));
        Assert.Equal(Now.AddMinutes(7), await Desktop().UpdateAsync(plan, Now.AddMinutes(6), () => true));
        Assert.Single(displayed);
        Assert.Equal(Now.AddMinutes(14), await Desktop().UpdateAsync(plan, Now.AddMinutes(7), () => true));
        Assert.Equal(Now.AddMinutes(21), await Desktop().UpdateAsync(plan, Now.AddMinutes(14), () => true));
        Assert.Equal(3, displayed.Count);
        Assert.Contains("Lake", displayed[0]);
        Assert.Contains("Hill", displayed[1]);
        Assert.Equal(displayed[0], displayed[2]);
        Assert.Equal(calls, requests.Count);
        Assert.Null(await Desktop().UpdateAsync(plan, Now.AddDays(1), () => true));
        Assert.Equal(3, displayed.Count);
    }

    [Fact]
    public async Task DailyOnlySetsOnceThenStartsOverOnTheNextDay()
    {
        var plan = Plan with { SetDesktop = true };
        await PrepareTodayAsync(plan);
        Assert.Null(await Desktop().UpdateAsync(plan, Now, () => true));
        Assert.Null(await Desktop().UpdateAsync(plan, Now.AddHours(2), () => true));
        Assert.Single(displayed);
        using var http = TestClient(_ => Feed(Entry("Cloud_ROW1", Today.AddDays(1), "0800")));
        await new DailyDownloads(http, State).RunAsync(plan, Now.AddDays(1), default);
        await Desktop().UpdateAsync(plan, Now.AddDays(1), () => true);
        Assert.Equal(2, displayed.Count);
        Assert.Contains("Cloud", displayed.Last());
    }

    [Fact]
    public async Task LateRegionsJoinTheRotationAndMissingFilesAreSkipped()
    {
        var plan = Plan with { SetDesktop = true, RotationMinutes = 15 };
        using var http = TestClient(_ => Feed(Entry("Lake_ROW1", Today, "0800")));
        await new DailyDownloads(http, State).RunAsync(plan, Now, default);
        Assert.Null(await Desktop().UpdateAsync(plan, Now, () => true));
        Assert.Null(await Desktop().UpdateAsync(plan, Now.AddHours(1), () => true));
        Assert.Single(displayed);
        await PrepareTodayAsync(plan);
        await Desktop().UpdateAsync(plan, Now.AddHours(1), () => true);
        Assert.Equal(2, displayed.Count);
        Assert.Contains("Hill", displayed[1]);
        File.Delete(Path.Combine(Photos, displayed[0]));
        Assert.Null(await Desktop().UpdateAsync(plan, Now.AddHours(2), () => true));
        Assert.Equal(2, displayed.Count);
    }

    [Fact]
    public async Task AlreadyDownloadedPhotosCanBeDisplayedWithoutAcquiringDeletionRights()
    {
        Directory.CreateDirectory(Photos);
        var file = Path.Combine(Photos, $"{Today:yyyy-MM-dd}_Lake_UHD.jpg");
        using var jpeg = Jpeg(3840, 2160);
        File.WriteAllBytes(file, await jpeg.Content.ReadAsByteArrayAsync());
        var plan = Plan with { SetDesktop = true, DeleteAfterDays = 1 };
        await PrepareTodayAsync(plan);
        await Desktop().UpdateAsync(plan, Now, () => true);
        Assert.Equal(Path.GetFileName(file), Assert.Single(displayed));
        using var http = TestClient(_ => Feed(Entry("Lake_ROW1", Today, "0800")));
        await new DailyDownloads(http, State).RunAsync(plan, Now.AddDays(2), default);
        Assert.True(File.Exists(file));
    }

    [Fact]
    public async Task FailureIsRetryableAndChangingSizeDoesNotApplyTheWrongPhoto()
    {
        var plan = Plan with { SetDesktop = true };
        await PrepareTodayAsync(plan);
        await Assert.ThrowsAsync<IOException>(() =>
            new DailyDesktop(State, _ => Task.FromResult(false)).UpdateAsync(plan, Now, () => true));
        await Desktop().UpdateAsync(plan with { Quality = "1920x1080" }, Now, () => true);
        Assert.Empty(displayed);
        await Desktop().UpdateAsync(plan, Now, () => true);
        Assert.Single(displayed);
    }

    [Theory]
    [InlineData(0, false)]
    [InlineData(1, true)]
    [InlineData(1440, true)]
    [InlineData(1441, false)]
    public void RotationIntervalMustBeBetweenOneMinuteAndOneDay(int minutes, bool valid) =>
        Assert.Equal(valid, (Plan with { SetDesktop = true, RotationMinutes = minutes }).Valid);
}
