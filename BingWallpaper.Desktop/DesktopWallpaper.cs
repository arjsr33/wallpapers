using System.Diagnostics;
using SkiaSharp;
using System.Runtime.InteropServices;

namespace BingWallpaper.Desktop;

internal static class DesktopWallpaper
{
    // A shortcut can request one wallpaper even when daily downloads are off.
    public static async Task<int> NextAsync()
    {
        try
        {
            var prefs = Preferences.Load();
            using var http = WallpaperCatalog.CreateHttpClient();
            var options = new DownloadOptions
            {
                OutputDirectory = prefs.Folder, SaveMetadata = prefs.SaveMetadata,
                Quality = prefs.Resolution ?? (prefs.FullHD ? "1920x1080" : "4k")
            };
            var result = await new WallpaperRotation(http, Preferences.DataDirectory)
                .NextAsync(options, DateOnly.FromDateTime(DateTime.Today), "all", CancellationToken.None);
            return await ApplyAsync(result.Path) ? 0 : 2;
        }
        catch { return 1; }
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool SystemParametersInfo(uint action, uint param, string path, uint flags);

    public static async Task<bool> ApplyAsync(string file)
    {
        var desktop = Environment.GetEnvironmentVariable("XDG_CURRENT_DESKTOP")?.ToLowerInvariant() ?? "";
        if (!OperatingSystem.IsWindows() && !desktop.Contains("gnome") && !desktop.Contains("kde")
            && !desktop.Contains("cinnamon") && !desktop.Contains("mate")) return false;

        // Keep the active desktop independent of expiry in the download folder.
        // Alternate paths so desktops also reload a new image with the same filename.
        var first = Path.Combine(Preferences.DataDirectory, "background-1.jpg");
        var second = Path.Combine(Preferences.DataDirectory, "background-2.jpg");
        var target = File.GetLastWriteTimeUtc(first) <= File.GetLastWriteTimeUtc(second) ? first : second;
        PrepareDisplayCopy(file, target);
        File.SetLastWriteTimeUtc(target, DateTime.UtcNow);
        if (OperatingSystem.IsWindows())
            return SystemParametersInfo(0x0014, 0, target, 0x0001 | 0x0002);
        if (desktop.Contains("kde"))
            return await RunAsync("plasma-apply-wallpaperimage", target);
        if (desktop.Contains("mate"))
            return await RunAsync("gsettings", "set", "org.mate.background", "picture-filename", target);

        var uri = new Uri(target).AbsoluteUri.Replace("'", "%27");
        if (desktop.Contains("cinnamon"))
            return await RunAsync("gsettings", "set", "org.cinnamon.desktop.background", "picture-uri", uri);
        const string schema = "org.gnome.desktop.background";
        if (!await RunAsync("gsettings", "set", schema, "picture-uri", uri)) return false;
        // Older GNOME versions have no separate dark-mode key.
        await RunAsync("gsettings", "set", schema, "picture-uri-dark", uri);
        return true;
    }

    private static void PrepareDisplayCopy(string file, string target)
    {
        // Daily Bing JPEGs can be copied without decoding a full 4K image.
        if (JpegSize.Read(file) is { Width: > 0, Height: > 0 })
        {
            File.Copy(file, target, overwrite: true);
            return;
        }

        // Convert only the chosen file for desktops expecting JPEG, leaving originals intact.
        using var codec = SKCodec.Create(file) ?? throw new InvalidDataException("Unsupported image.");
        if (codec.Info.Width <= 0 || codec.Info.Height <= 0 ||
            (long)codec.Info.Width * codec.Info.Height > 64_000_000)
            throw new InvalidDataException("Image dimensions are outside the supported range.");
        using var pixels = SKBitmap.Decode(codec) ?? throw new InvalidDataException("Unreadable image.");
        using var image = SKImage.FromBitmap(pixels);
        using var jpeg = image.Encode(SKEncodedImageFormat.Jpeg, 95)
            ?? throw new InvalidDataException("Couldn’t prepare the desktop image.");
        using var output = File.Create(target);
        jpeg.SaveTo(output);
    }

    private static async Task<bool> RunAsync(string command, params string[] args)
    {
        var info = new ProcessStartInfo(command) { UseShellExecute = false, CreateNoWindow = true };
        foreach (var arg in args) info.ArgumentList.Add(arg);
        try
        {
            using var process = Process.Start(info);
            if (process == null) return false;
            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(10));
            await process.WaitForExitAsync(timeout.Token);
            return process.ExitCode == 0;
        }
        catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or OperationCanceledException)
        {
            return false;
        }
    }
}
