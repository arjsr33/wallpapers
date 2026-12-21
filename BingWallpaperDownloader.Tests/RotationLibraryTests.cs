public sealed partial class DownloaderTests
{
    private string AddPhoto(string name, int modifiedDaysAgo = 0)
    {
        Directory.CreateDirectory(Photos);
        var path = Path.Combine(Photos, name);
        File.WriteAllBytes(path, [1, 2, 3]);
        File.SetLastWriteTime(path, Now.DateTime.AddDays(-modifiedDaysAgo));
        return path;
    }

    [Theory]
    [InlineData(RotationSource.Week, 7)]
    [InlineData(RotationSource.Month, 30)]
    [InlineData(RotationSource.Custom, 12)]
    public void RangesIncludeTodayAndUsePublishedDateBeforeModifiedDate(RotationSource source, int days)
    {
        var latest = AddPhoto($"{Today:yyyy-MM-dd}_Today_UHD.jpg", 200);
        var earliest = AddPhoto($"{Today.AddDays(1-days):yyyy-MM-dd}_Older_UHD.jpg");
        var local = AddPhoto("local.PNG", 2);
        AddPhoto($"{Today.AddDays(-days):yyyy-MM-dd}_Outside_UHD.jpg");
        AddPhoto($"{Today.AddDays(1):yyyy-MM-dd}_Tomorrow_UHD.jpg");
        AddPhoto("too-old.jpeg", days);
        var plan = Plan with { Source = source, CustomDays = days };
        Assert.Equal([latest, local, earliest], RotationLibrary.ListFiles(plan, Today));
        Assert.Equal([earliest, local, latest], RotationLibrary.ListFiles(plan with { Order = RotationOrder.Oldest }, Today));
    }

    [Fact]
    public void EntireFolderIncludesPersonalImagesAndIgnoresSidecarsSubfoldersAndLinks()
    {
        var expected = new[] { "JPEG", "jpg", "png", "webp", "bmp", "gif", "jfif" }
            .Select((extension, i) => AddPhoto($"sample.{extension}", i * 500)).ToList();
        AddPhoto("notes.json");
        AddPhoto(".private.jpg");
        File.Create(Path.Combine(Photos, "empty.png")).Dispose();
        Directory.CreateDirectory(Path.Combine(Photos, "other"));
        AddPhoto("other/nested.jpg");
        if (OperatingSystem.IsLinux())
            File.CreateSymbolicLink(Path.Combine(Photos, "link.jpg"), expected[0]);
        Assert.Equal(expected, RotationLibrary.ListFiles(Plan with { Source = RotationSource.Folder }, Today));
    }

    [Fact]
    public async Task ShuffleResumesAcrossRestartsAndVisitsAllFilesBeforeRepeating()
    {
        var plan = Plan with { SetDesktop = true, RotationMinutes = 10,
            Source = RotationSource.Folder, Order = RotationOrder.Shuffle };
        for (int i = 0; i < 10; i++) AddPhoto($"image{i}.jpg", i);
        for (int i = 0; i <= 10; i++)
            await Desktop().UpdateAsync(plan, Now.AddMinutes(i * 10), () => true);
        Assert.Equal(11, displayed.Count);
        Assert.Equal(10, displayed.Take(10).Distinct().Count());
        Assert.Equal(displayed[0], displayed[^1]);
    }

    [Fact]
    public async Task EmptyFolderPicksUpNewFilesAndSkipsInvalidPhotosWithoutApplyingOlderDailyPhotos()
    {
        var plan = Plan with { SetDesktop = true, RotationMinutes = 5, Source = RotationSource.Week };
        var desktop = new DailyDesktop(State, path =>
        {
            if (path.EndsWith("broken.jpg")) throw new InvalidDataException();
            displayed.Add(Path.GetFileName(path));
            return Task.FromResult(true);
        });
        Assert.Equal(Now.AddMinutes(5), await desktop.UpdateAsync(plan, Now, () => true));
        AddPhoto("broken.jpg");
        AddPhoto("valid.png", 1);
        AddPhoto("old.jpg", 9);
        await desktop.UpdateAsync(plan, Now.AddMinutes(5), () => true);
        await desktop.UpdateAsync(plan, Now.AddMinutes(10), () => true);
        Assert.Equal("valid.png", Assert.Single(displayed));
    }

    [Fact]
    public async Task FolderAccessDoesNotGrantDeletionRightsOrOverrideTheRotationSwitch()
    {
        var path = AddPhoto("personal.jpg");
        var plan = Plan with { SetDesktop = true, Source = RotationSource.Folder, DeleteAfterDays = 1 };
        await Desktop().UpdateAsync(plan, Now, () => true);
        Assert.Empty(displayed);
        await Desktop().UpdateAsync(plan with { RotationMinutes = 1 }, Now, () => true);
        Assert.Equal("personal.jpg", Assert.Single(displayed));
        using var http = TestClient(_ => Feed(Entry("Lake_ROW1", Today, "0800")));
        var downloads = new DailyDownloads(http, State);
        await downloads.RunAsync(plan, Now, default);
        await downloads.RunAsync(plan, Now.AddDays(2), default);
        Assert.Equal(path, Assert.Single(Directory.GetFiles(Photos)));
    }

    [Fact]
    public void PreviousVersionsDefaultToTodayAndInvalidLookbackCannotRun()
    {
        var settings = System.Text.Json.JsonSerializer.Deserialize<DailySettings>(
            System.Text.Json.JsonSerializer.Serialize(new { Enabled = true, Folder = Photos, Quality = "4k",
                Since = Today, SetDesktop = true, RotationMinutes = 60 }))!;
        Assert.True(settings.Valid);
        Assert.Equal(RotationSource.Today, settings.Source);
        Assert.False((settings with { CustomDays = 0 }).Valid);
        Assert.False((settings with { CustomDays = 3651 }).Valid);
    }
}
