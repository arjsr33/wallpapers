using System.Globalization;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Interactivity;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using System.Text.RegularExpressions;

namespace BingWallpaper.Desktop;

public partial class MainWindow : Window
{
    private static readonly Dictionary<string, string> Regions = new()
    {
        ["all"] = "All regions", ["pt-BR"] = "Brazil", ["en-CA"] = "Canada (EN)", ["fr-CA"] = "Canada (FR)",
        ["zh-CN"] = "China", ["fr-FR"] = "France", ["de-DE"] = "Germany", ["en-IN"] = "India",
        ["it-IT"] = "Italy", ["ja-JP"] = "Japan", ["nb-NO"] = "Norway", ["ko-KR"] = "South Korea",
        ["es-ES"] = "Spain", ["en-GB"] = "United Kingdom", ["en-US"] = "United States", ["en-AU"] = "Rest of world"
    };
    private readonly HttpClient http = WallpaperCatalog.CreateHttpClient();
    private readonly List<PhotoTile> tiles = [];
    private CancellationTokenSource? loading;
    private CancellationTokenSource? saving;
    private DateTime date = DateTime.Today;
    private int current;
    private string folder;
    private bool closed;

    public MainWindow()
    {
        InitializeComponent();
        var prefs = Preferences.Load();
        folder = prefs.Folder;
        UpdateDaily();
        UpdateFolder();
        Metadata.IsChecked = prefs.SaveMetadata;
        selectedSize = prefs.Resolution is { } value && WallpaperSize.IsSupported(value)
            ? WallpaperSize.Normalize(value) : prefs.FullHD ? "1920x1080" : "4k";
        QualityLabel.Text = SizeText(selectedSize);
        RegionBox.ItemsSource = Regions.Values.ToArray();
        RegionBox.SelectedIndex = 0;
        RegionBox.SelectionChanged += (_, _) => _ = LoadDayAsync();
        DateCalendar.SelectedDatesChanged += (_, _) =>
        {
            if (DateCalendar.SelectedDate is { } picked && picked.Date != date)
                SelectDay(picked.Date);
        };
        Metadata.IsCheckedChanged += (_, _) => SavePreferences();
        Opened += (_, _) => _ = LoadDayAsync();
        Closed += (_, _) =>
        {
            closed = true;
            loading?.Cancel();
            saving?.Cancel();
            checkingSizes?.Cancel();
            ClearTiles();
            http.Dispose();
        };
        if (Screens.Primary is { } screen)
        {
            Width = Math.Min(Width, screen.WorkingArea.Width / screen.Scaling - 24);
            Height = Math.Min(Height, screen.WorkingArea.Height / screen.Scaling - 56);
        }
    }

    private void DateButtonClick(object? sender, RoutedEventArgs e)
    {
        DateCalendar.DisplayDateEnd = DateTime.Today;
        DateCalendar.SelectedDate = date;
        DateCalendar.DisplayDate = date;
    }

    private void EarlierClick(object? sender, RoutedEventArgs e) => SelectDay(date.AddDays(-1));
    private void LaterClick(object? sender, RoutedEventArgs e) => SelectDay(date.AddDays(1));
    private void TodayClick(object? sender, RoutedEventArgs e) => SelectDay(DateTime.Today);
    private void RefreshClick(object? sender, RoutedEventArgs e) => _ = LoadDayAsync();
    private void DismissClick(object? sender, RoutedEventArgs e) => Notice.IsVisible = false;

    private void SelectDay(DateTime day)
    {
        DateButton.Flyout?.Hide();
        if (day > DateTime.Today || day == date) return;
        date = day;
        _ = LoadDayAsync();
    }

    private async Task LoadDayAsync(string? focus = null)
    {
        if (closed || saving != null || RegionBox.SelectedIndex < 0) return;
        loading?.Cancel();
        using var operation = new CancellationTokenSource();
        loading = operation;
        var token = operation.Token;
        ClearTiles();
        Notice.IsVisible = false;
        DateLabel.Text = date.ToString("ddd, MMM d, yyyy", CultureInfo.InvariantCulture);
        Earlier.IsEnabled = date > DateTime.MinValue;
        Later.IsEnabled = date < DateTime.Today;
        var market = Regions.Keys.ElementAt(RegionBox.SelectedIndex);
        var historical = date < DateTime.Today.AddDays(-BingSettings.MaxDaysAvailable);
        SetPlaceholder("Finding wallpapers…", historical
            ? "Checking the historical index at bing.npanuhin.me"
            : "Checking Bing for this date", busy: true);

        try
        {
            // Keep historical JSON parsing and preview decoding off the UI thread.
            var target = DateOnly.FromDateTime(date);
            var collection = await Task.Run(() => new WallpaperCatalog(http)
                .LoadAsync(target, null, market, false, token), token);
            token.ThrowIfCancellationRequested();

            UpdateRegions(collection);
            if (collection.Photos.Count == 0)
            {
                var unavailable = collection.Errors.Count > 0;
                var detail = unavailable ? "Check your internet connection or try again later."
                    : date == DateTime.Today ? "Some regions publish later. Try yesterday or check back soon."
                    : "Choose another date or region. Historical coverage varies.";
                if (historical && market != "all" && !BingSettings.ArchiveMarkets.Contains(market))
                    detail = "The archive does not cover this region. Try All regions or a recent date.";
                SetPlaceholder(unavailable ? "Couldn’t load this collection" : "No wallpapers for this date",
                    detail, busy: false, retry: true);
                return;
            }

            foreach (var photo in collection.Photos)
            {
                var tile = new PhotoTile(photo, tiles.Count);
                tile.Click += (_, _) => ShowPhoto(tiles.IndexOf(tile));
                tile.SelectionChanged += UpdateSelection;
                tiles.Add(tile);
                Thumbnails.Children.Add(tile);
            }
            PhotoScroll.Offset = default;
            ShowPhoto(Math.Max(0, tiles.FindIndex(t => t.Photo.Primary.Identifier == focus)));
            if (collection.Errors.Count > 0)
                ShowNotice("Some regions could not be reached. Refresh to try again.");
            using var slots = new SemaphoreSlim(4);
            await Task.WhenAll(tiles.Select(tile => LoadPreviewAsync(tile, slots, token)));
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { }
        catch (Exception ex)
        {
            if (token.IsCancellationRequested) return;
            ClearTiles();
            SetPlaceholder("Couldn’t load the wallpapers", ex.Message, busy: false, retry: true);
        }
        finally
        {
            if (loading == operation) loading = null;
        }
    }

    private void UpdateRegions(CollectionResult result)
    {
        var published = result.Markets.Length - result.Missing.Count - result.Errors.Count;
        RegionStatus.Text = result.Markets.Length == 1 ? Regions[result.Markets[0]]
            : $"{published} of {result.Markets.Length} regions available";
        var details = new List<string>();
        foreach (var photo in result.Photos)
            details.Add($"{photo.Primary.Identifier} · {string.Join(", ", photo.Sources.Select(s => s.Market).Distinct())}");
        if (result.Unavailable > 0) details.Add($"{result.Unavailable} unavailable as wallpapers");
        if (result.Missing.Count > 0)
            details.Add("No entry for this date in " + string.Join(", ", result.Missing.Select(code => Regions[code])));
        details.AddRange(result.Errors);
        ToolTip.SetTip(RegionStatus, details.Count == 0 ? null : string.Join("\n", details));
    }

    private async Task LoadPreviewAsync(PhotoTile tile, SemaphoreSlim slots, CancellationToken token)
    {
        await slots.WaitAsync(token);
        try
        {
            foreach (var url in tile.Photo.PreviewUrls.Take(3))
            {
                try
                {
                    using var timeout = CancellationTokenSource.CreateLinkedTokenSource(token);
                    timeout.CancelAfter(TimeSpan.FromSeconds(15));
                    var bytes = await http.GetByteArrayAsync(url, timeout.Token);
                    var bitmap = await Task.Run(() =>
                    {
                        using var stream = new MemoryStream(bytes);
                        return new Bitmap(stream);
                    }, token);
                    if (token.IsCancellationRequested)
                    {
                        bitmap.Dispose();
                        return;
                    }
                    tile.SetPreview(bitmap);
                    break;
                }
                catch (Exception ex) when (ex is HttpRequestException or InvalidOperationException or ArgumentException
                    or IOException or OperationCanceledException)
                {
                    token.ThrowIfCancellationRequested();
                }
            }
            if (!tile.PreviewLoaded) tile.SetPreview(null);
            if (tiles[current] == tile) RenderPhoto(tile);
        }
        finally
        {
            slots.Release();
        }
    }

    private void SetPlaceholder(string title, string detail, bool busy, bool retry = false)
    {
        Placeholder.IsVisible = true;
        EmptyTitle.Text = title;
        EmptyDetail.Text = detail;
        Loading.IsVisible = busy;
        Retry.IsVisible = retry;
    }

    private void ClearTiles()
    {
        checkingSizes?.Cancel();
        sizeCache.Clear();
        Hero.Source = null;
        PhotoOverlay.IsVisible = false;
        Thumbnails.Children.Clear();
        foreach (var tile in tiles) tile.ClearPreview();
        tiles.Clear();
        PhotoCount.Text = RegionStatus.Text = "";
        ToggleAll.IsVisible = false;
        UpdateSelection();
    }

    private void PrevPhotoClick(object? sender, RoutedEventArgs e) => ShowPhoto(current - 1);
    private void NextPhotoClick(object? sender, RoutedEventArgs e) => ShowPhoto(current + 1);

    private void ShowPhoto(int index)
    {
        if (tiles.Count == 0) return;
        current = (index + tiles.Count) % tiles.Count;
        for (var i = 0; i < tiles.Count; i++) tiles[i].Highlight(i == current);
        RenderPhoto(tiles[current]);
        UpdateSelection();
    }

    private void RenderPhoto(PhotoTile tile)
    {
        var image = tile.Photo.Primary;
        Hero.Source = tile.Preview;
        PhotoOverlay.IsVisible = true;
        Placeholder.IsVisible = false;
        if (tile.Preview == null)
            SetPlaceholder(tile.PreviewLoaded ? "Preview unavailable" : "Loading preview…",
                tile.PreviewLoaded ? "You can still try downloading this wallpaper." : "", !tile.PreviewLoaded);
        PhotoTitle.Text = image.TitleOrIdentifier == "Info" || string.IsNullOrWhiteSpace(image.Title)
            ? Regex.Replace(image.Identifier, "(?<=[a-z])(?=[A-Z])", " ") : image.Title;
        PhotoCredit.Text = image.Copyright;
        ToolTip.SetTip(PhotoTitle, PhotoTitle.Text);
        ToolTip.SetTip(PhotoCredit, image.Copyright);
        var feeds = tile.Photo.Sources.Select(s => s.Market).Distinct().Count();
        Counter.Text = $"{current + 1} / {tiles.Count}  ·  {feeds} {(feeds == 1 ? "region" : "regions")}";
        ToolTip.SetTip(Counter, string.Join(", ", tile.Photo.Sources.Select(s => Regions[s.Market])));
        PrevPhoto.IsVisible = NextPhoto.IsVisible = tiles.Count > 1;
    }

    private void ToggleSelection(object? sender, RoutedEventArgs e)
    {
        if (tiles.Count == 0) return;
        tiles[current].Selected = !tiles[current].Selected;
        UpdateSelection();
    }

    private void ToggleAllClick(object? sender, RoutedEventArgs e)
    {
        var select = tiles.Any(tile => !tile.Selected);
        foreach (var tile in tiles) tile.Selected = select;
        UpdateSelection();
    }

    private void UpdateSelection()
    {
        var count = tiles.Count(tile => tile.Selected);
        if (saving is null)
        {
            Quality.IsEnabled = Download.IsEnabled = count > 0;
            DownloadLabel.Text = count == 0 ? "Download" : count == tiles.Count && count > 1
                ? $"Download all ({count})" : $"Download ({count})";
        }
        if (tiles.Count == 0) return;
        var selected = tiles[current].Selected;
        SelectionLabel.Text = selected ? "Selected" : "Select";
        CheckCircle.Background = selected ? Brush.Parse("#FF945C") : Brushes.Transparent;
        CheckCircle.BorderBrush = Brushes.White;
        CheckCircle.BorderThickness = new Thickness(selected ? 0 : 1.5);
        CheckMark.IsVisible = selected;
        PhotoCount.Text = tiles.Count == 1 ? "1 wallpaper" : $"{count} of {tiles.Count} selected";
        ToggleAll.IsVisible = tiles.Count > 1;
        ToggleAll.Content = count == tiles.Count ? "Clear selection" : "Select all";
    }
}
