using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;

namespace BingWallpaper.Desktop;

public partial class MainWindow
{
    private readonly Dictionary<string, List<WallpaperSize>> sizeCache = [];
    private CancellationTokenSource? checkingSizes;
    private string selectedSize;

    internal static string SizeText(string quality) => quality switch
    {
        "4k" => "4K UHD",
        "original" => "Original",
        _ => quality.Replace("x", " × ")
    };

    private void SizesClosed(object? sender, EventArgs e) => checkingSizes?.Cancel();

    private async void SizesOpened(object? sender, EventArgs e)
    {
        checkingSizes?.Cancel();
        using var operation = new CancellationTokenSource();
        checkingSizes = operation;
        var photos = tiles.Where(tile => tile.Selected).Select(tile => tile.Photo).ToArray();
        var key = string.Join("|", photos.Select(photo => photo.Primary.AssetId));
        SizeList.Children.Clear();
        SizeHint.Text = "Checking sizes on Bing…";
        SizeProgress.IsVisible = true;
        try
        {
            if (!sizeCache.TryGetValue(key, out var sizes))
            {
                sizes = await new ResolutionCatalog(http).GetCommonAsync(photos, operation.Token);
                operation.Token.ThrowIfCancellationRequested();
                if (sizes.Count > 0) sizeCache[key] = sizes;
            }
            SizeHint.Text = photos.Length == 1 ? "Available for this photo" : $"Available for all {photos.Length} selected photos";
            if (sizes.Count == 0)
                SizeHint.Text = "No sizes could be verified. Reopen this menu to try again.";
            else if (sizes.All(size => size.Quality != selectedSize))
                SizeHint.Text = $"{SizeText(selectedSize)} wasn’t found for every selection. Choose a size below.";

            foreach (var group in sizes.GroupBy(size =>
                size.Dimensions is { } pixels && pixels.Width < pixels.Height ? "Portrait" : "Landscape"))
            {
                SizeList.Children.Add(new TextBlock
                {
                    Text = group.Key, Foreground = Brush.Parse("#FFA16F"), FontSize = 13,
                    Margin = new Thickness(6, 7, 0, 3), FontWeight = FontWeight.SemiBold
                });
                foreach (var size in group) AddSizeButton(size);
            }
        }
        catch (OperationCanceledException) when (operation.IsCancellationRequested) { }
        catch (Exception)
        {
            if (!operation.IsCancellationRequested)
                SizeHint.Text = "Couldn’t check sizes. Reopen this menu to try again.";
        }
        finally
        {
            if (checkingSizes == operation)
            {
                checkingSizes = null;
                SizeProgress.IsVisible = false;
            }
        }
    }

    private void AddSizeButton(WallpaperSize size)
    {
        var active = size.Quality == selectedSize;
        var title = SizeText(size.Quality);
        if (size.Quality is "4k" or "original" && size.Dimensions is { } dimensions)
            title += $"  ·  {dimensions.Width} × {dimensions.Height}";
        var button = new Button
        {
            Content = title,
            Height = 35, Padding = new Thickness(10, 0),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Left,
            Background = active ? Brush.Parse("#734026") : Brushes.Transparent
        };
        button.Click += (_, _) =>
        {
            selectedSize = size.Quality;
            QualityLabel.Text = SizeText(selectedSize);
            SavePreferences();
            Quality.Flyout?.Hide();
            Notice.IsVisible = false;
        };
        SizeList.Children.Add(button);
    }
}
