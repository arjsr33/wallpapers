using System.Diagnostics;
using Avalonia.Controls;
using Avalonia.Interactivity;
using Avalonia.Platform.Storage;

namespace BingWallpaper.Desktop;

public partial class MainWindow
{
    private void SavePreferences() =>
        new Preferences(folder, selectedSize == "1920x1080", Metadata.IsChecked == true, selectedSize).Save();

    private void UpdateFolder()
    {
        var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        FolderPath.Text = OperatingSystem.IsLinux() && home.Length > 0 &&
            folder.StartsWith(home + "/", StringComparison.Ordinal) ? "~" + folder[home.Length..] : folder;
        ToolTip.SetTip(FolderButton, $"Choose download folder\n{folder}");
    }

    private async void ChooseFolderClick(object? sender, RoutedEventArgs e)
    {
        try
        {
            var start = Directory.Exists(folder) ? folder : Path.GetDirectoryName(folder);
            var selection = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions
            {
                Title = "Choose download folder",
                AllowMultiple = false,
                SuggestedStartLocation = start == null ? null : await StorageProvider.TryGetFolderFromPathAsync(start)
            });
            if (selection.Count == 0) return;
            if (selection[0].TryGetLocalPath() is not { } path)
            {
                ShowNotice("Choose a local folder to save your wallpapers.");
                return;
            }
            folder = path;
            UpdateFolder();
            SavePreferences();
            Notice.IsVisible = false;
        }
        catch (Exception ex)
        {
            ShowNotice($"Couldn’t open the folder picker. {ex.Message}");
        }
    }

    private void OpenFolderClick(object? sender, RoutedEventArgs e)
    {
        OptionsButton.Flyout?.Hide();
        try
        {
            Directory.CreateDirectory(folder);
            if (OperatingSystem.IsWindows())
                Process.Start(new ProcessStartInfo(folder) { UseShellExecute = true });
            else
                Process.Start(new ProcessStartInfo("xdg-open") { ArgumentList = { folder } });
        }
        catch (Exception ex)
        {
            ShowNotice($"Couldn’t open the folder. {ex.Message}");
        }
    }

    private void ShowNotice(string text, bool openFolder = false, bool progress = false)
    {
        NoticeText.Text = text;
        ToolTip.SetTip(NoticeText, text);
        OpenFolder.IsVisible = openFolder;
        Dismiss.IsVisible = !progress;
        SavingProgress.IsVisible = progress;
        Notice.IsVisible = true;
    }

    private void SetSaving(bool busy)
    {
        DailyButton.IsEnabled = Rotate.IsEnabled = Toolbar.IsEnabled = FolderButton.IsEnabled = Quality.IsEnabled = OptionsButton.IsEnabled =
            Selection.IsEnabled = ToggleAll.IsEnabled = Thumbnails.IsEnabled = DownloadIcon.IsVisible = !busy;
        if (busy)
            DownloadLabel.Text = "Cancel";
        else
            UpdateSelection();
    }

    private async void AboutClick(object? sender, RoutedEventArgs e)
    {
        OptionsButton.Flyout?.Hide();
        using var source = typeof(MainWindow).Assembly.GetManifestResourceStream(
            "BingWallpaper.Desktop.ThirdPartyNotices.txt")!;
        using var reader = new StreamReader(source);
        var about = new Window
        {
            Title = "About Bing Wallpapers", Icon = this.Icon, Width = 590, Height = 430,
            WindowStartupLocation = WindowStartupLocation.CenterOwner,
            Content = new TextBox
            {
                IsReadOnly = true, AcceptsReturn = true, TextWrapping = Avalonia.Media.TextWrapping.Wrap,
                Padding = new Avalonia.Thickness(20),
                Text = "Bing Wallpapers 1.2\n\nAn independent downloader for Bing homepage photos. " +
                    "Photo credits appear with each preview. For older dates the app looks up image IDs at bing.npanuhin.me.\n\n" +
                    "Avalonia is the open-source .NET framework used for the Windows and Linux interface. " +
                    "The notices below credit the teams who built the software components bundled with this app.\n\n" +
                    "Third-party notices\n\n" + reader.ReadToEnd()
            }
        };
        await about.ShowDialog(this);
    }

    private void UpdateDaily()
    {
        var active = DailyService.Load() is not null;
        DailyLabel.Text = active ? "Daily on" : "Daily";
        DailyIcon.Stroke = Avalonia.Media.Brush.Parse(active ? "#FFAB7C" : "#CDD1DB");
        ToolTip.SetTip(DailyButton, active ? "Manage daily downloads" : "Set up optional daily downloads");
    }

    private async void DailyClick(object? sender, RoutedEventArgs e)
    {
        var window = new DailyWindow(folder, selectedSize);
        var applied = await window.ShowDialog<bool>(this);
        UpdateDaily();
        if (applied) ShowNotice(DailyService.Load() is null ? "Daily downloads are off." : "Daily downloads are on. Checking for wallpapers…");
    }

    private async void RotateClick(object? sender, RoutedEventArgs e)
    {
        if (saving != null) return;
        using var operation = new CancellationTokenSource();
        saving = operation;
        SetSaving(true);
        Download.IsEnabled = true;
        var options = new DownloadOptions
        {
            OutputDirectory = folder, Quality = selectedSize, SaveMetadata = Metadata.IsChecked == true
        };
        var market = Regions.Keys.ElementAt(RegionBox.SelectedIndex);
        var start = DateOnly.FromDateTime(date);
        RotationResult? result = null;
        string message;
        try
        {
            ShowNotice("Finding your next wallpaper…", progress: true);
            result = await Task.Run(() => new WallpaperRotation(http, Preferences.DataDirectory)
                .NextAsync(options, start, market, operation.Token), operation.Token);
            operation.Token.ThrowIfCancellationRequested();
            var applied = await Task.Run(() => DesktopWallpaper.ApplyAsync(result.Path), operation.Token);
            message = applied ? $"Desktop updated · {result.Image.Identifier} · {result.Image.DisplayDate}"
                : "Photo saved. This desktop couldn’t apply it automatically.";
        }
        catch (OperationCanceledException) { message = "Next wallpaper cancelled."; }
        catch (Exception ex) { message = $"Couldn’t set the wallpaper. {ex.Message}"; }
        finally
        {
            saving = null;
            SetSaving(false);
        }
        if (closed) return;
        if (result != null)
        {
            var index = tiles.FindIndex(t => t.Photo.Primary.Identifier == result.Image.Identifier);
            if (result.Image.Day == start && index >= 0) ShowPhoto(index);
            else
            {
                date = result.Image.Day.ToDateTime(TimeOnly.MinValue);
                _ = LoadDayAsync(result.Image.Identifier);
            }
        }
        ShowNotice(message, result != null);
    }

    private async void DownloadClick(object? sender, RoutedEventArgs e)
    {
        if (saving != null)
        {
            saving.Cancel();
            return;
        }

        var photos = tiles.Where(tile => tile.Selected).Select(tile => tile.Photo).ToArray();
        if (photos.Length == 0) return;

        using var operation = new CancellationTokenSource();
        saving = operation;
        SetSaving(true);
        var options = new DownloadOptions
        {
            OutputDirectory = folder,
            Quality = selectedSize,
            SaveMetadata = Metadata.IsChecked == true
        };
        var saver = new WallpaperSaver(http, options);
        int saved = 0, skipped = 0;
        var failures = new List<string>();
        try
        {
            for (var i = 0; i < photos.Length; i++)
            {
                operation.Token.ThrowIfCancellationRequested();
                var photo = photos[i];
                ShowNotice($"Downloading {i + 1} of {photos.Length} · {photo.Primary.TitleOrIdentifier}", progress: true);
                var status = await Task.Run(() => saver.SaveAsync(photo, operation.Token), operation.Token);
                switch (status)
                {
                    case DownloadStatus.Downloaded: saved++; break;
                    case DownloadStatus.Skipped: skipped++; break;
                    default: failures.Add(photo.Primary.Identifier); break;
                }
            }

            var parts = new List<string>();
            if (saved > 0) parts.Add(saved == 1 ? "1 wallpaper saved" : $"{saved} wallpapers saved");
            if (skipped > 0) parts.Add($"{skipped} already in folder");
            if (failures.Count > 0)
                parts.Add($"Couldn’t get {options.Quality.ToUpperInvariant()} for {string.Join(", ", failures)}");
            ShowNotice(string.Join(" · ", parts), saved + skipped > 0);
        }
        catch (OperationCanceledException)
        {
            ShowNotice($"Download cancelled. Saved {saved} of {photos.Length}.", saved > 0);
        }
        catch (Exception ex)
        {
            ShowNotice($"Couldn’t complete the download. {ex.Message}", saved > 0);
        }
        finally
        {
            saving = null;
            SetSaving(false);
        }
    }
}
