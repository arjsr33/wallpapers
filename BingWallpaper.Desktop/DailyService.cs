using System.Diagnostics;
using Microsoft.Win32;

namespace BingWallpaper.Desktop;

internal static class DailyService
{
    private static readonly string Root = Preferences.DataDirectory;
    private static readonly string Config = Path.Combine(Root, "daily.json");
    private static readonly string Status = Path.Combine(Root, "last-check.json");

    private static readonly DailyDesktop Desktop = new(Root, DesktopWallpaper.ApplyAsync);

    public static DailySettings? Load()
    {
        try
        {
            var plan = StateFiles.Read<DailySettings>(Config);
            return plan is { Enabled: true, Valid: true } ? plan : null;
        }
        catch { return null; } // Missing or invalid consent always means off.
    }

    public static string LastCheck()
    {
        try { return StateFiles.Read<string>(Status) ?? "Waiting for the first check"; }
        catch { return "No check recorded"; }
    }

    public static void Apply(DailySettings? settings)
    {
        var previous = Load();
        if (settings is not { Enabled: true })
        {
            if (!File.Exists(Config)) return;
            // Disable first. A stale login entry cannot start a download.
            File.Delete(Config);
            Register(null);
            Desktop.Reset();
            return;
        }

        if (!settings.Valid) throw new InvalidDataException("Check the folder, resolution and number of days.");
        var app = Environment.ProcessPath ?? throw new IOException("Cannot find this application.");
        if (Path.GetFileNameWithoutExtension(app).Equals("dotnet", StringComparison.OrdinalIgnoreCase))
            throw new IOException("Run the standalone app to enable daily downloads.");
        Directory.CreateDirectory(settings.Folder);
        Register(app);
        try
        {
            StateFiles.Write(Status, "Waiting for the first check");
            if (settings.SetDesktop && previous?.SetDesktop != true) Desktop.Reset();
            StateFiles.Write(Config, settings);
            using var process = Process.Start(new ProcessStartInfo(app)
            {
                UseShellExecute = false, CreateNoWindow = true, ArgumentList = { "--background" }
            }) ?? throw new IOException("Couldn’t start the daily downloader.");
        }
        catch
        {
            if (previous is not null) StateFiles.Write(Config, previous);
            else
            {
                File.Delete(Config);
                Register(null);
            }
            throw;
        }
    }

    private static void Register(string? app)
    {
        if (OperatingSystem.IsWindows())
        {
            const string name = "BingWallpapersDaily";
            using var key = Registry.CurrentUser.CreateSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run");
            if (app == null) key.DeleteValue(name, throwOnMissingValue: false);
            else
            {
                var command = $"\"{app}\" --background";
                if (command.Length > 260) throw new IOException("Move the app to a shorter path and try again.");
                key.SetValue(name, command);
            }
            return;
        }
        var config = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData,
            Environment.SpecialFolderOption.DoNotVerify);
        if (!Path.IsPathFullyQualified(config)) throw new IOException("Cannot find your login settings.");
        var path = Path.Combine(config, "autostart", "bing-wallpapers-daily.desktop");
        if (app == null) { File.Delete(path); return; }
        if (app.Contains('\n') || app.Contains('\r')) throw new IOException("Invalid app path.");
        // Escape the Exec argument, then escape backslashes for the desktop entry string.
        var quoted = app.Replace("%", "%%").Replace("\\", "\\\\").Replace("\"", "\\\"")
            .Replace("$", "\\$").Replace("`", "\\`").Replace("\\", "\\\\");
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, $"[Desktop Entry]\nType=Application\nName=Bing Wallpapers daily downloads\n" +
            $"Exec=\"{quoted}\" --background\nIcon=bing-wallpapers\nTerminal=false\n");
    }

    public static async Task<int> RunAsync()
    {
        // No registration, directory creation, network or cleanup without explicit opt-in.
        if (Load() is null) return 0;
        try
        {
            using var lease = new FileStream(Path.Combine(Root, "daily.lock"), FileMode.OpenOrCreate,
                FileAccess.ReadWrite, FileShare.None);
            MemoryUsage.RegisterWorker();
            using var http = WallpaperCatalog.CreateHttpClient();
            var downloads = new DailyDownloads(http, Root);
            while (Load() is { } settings)
            {
                // React immediately to disable/reconfigure without polling throughout the hour.
                var changed = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
                using var watcher = new FileSystemWatcher(Root, Path.GetFileName(Config));
                watcher.Deleted += (_, _) => changed.TrySetResult();
                watcher.Created += (_, _) => changed.TrySetResult();
                watcher.Renamed += (_, _) => changed.TrySetResult();
                watcher.Changed += (_, _) => changed.TrySetResult();
                watcher.EnableRaisingEvents = true;
                bool Active() => !changed.Task.IsCompleted && Load() == settings;
                if (!Active()) continue;

                await RunHourAsync(downloads, settings, changed.Task, Active);
            }
            return 0;
        }
        catch (IOException) { return 1; } // Includes a second worker competing for the same lease.
        catch (UnauthorizedAccessException) { return 1; }
    }

    private static async Task RunHourAsync(DailyDownloads downloads, DailySettings settings,
        Task changed, Func<bool> active)
    {
        var start = DateTimeOffset.Now;
        var refresh = start.AddHours(1);
        bool Current() => active() && DateTime.Today == start.Date;

        using var cancel = new CancellationTokenSource();
        Task<string>? fetch = downloads.RunAsync(settings, start, cancel.Token, Current);
        string? report = null;
        string? displayError = null;
        DateTimeOffset? rotate = start;
        try
        {
            while (Current())
            {
                var now = DateTimeOffset.Now;
                var writeStatus = false;
                if (fetch is { IsCompleted: true })
                {
                    try { report = await fetch; }
                    catch (OperationCanceledException) when (!Current()) { return; }
                    catch (Exception ex) { report = $"Check failed · {ex.Message}"; }
                    fetch = null;
                    report = $"{DateTime.Now:g} · {report}";
                    rotate = now; // New regional photos may be available.
                    writeStatus = true;
                }

                // A slow feed must not pause rotation of photos already on disk.
                if (rotate <= now)
                {
                    var previousError = displayError;
                    try
                    {
                        rotate = await Desktop.UpdateAsync(settings, now, Current);
                        displayError = null;
                    }
                    catch (Exception ex)
                    {
                        displayError = $" · Desktop update failed · {ex.Message}";
                        rotate = now.AddMinutes(Math.Min(5, settings.RotationMinutes ?? 5));
                    }
                    writeStatus |= displayError != previousError;
                }
                if (!Current()) return;
                if (writeStatus && report != null) StateFiles.Write(Status, report + displayError);

                // Recheck the wall clock after suspend or a time zone change.
                now = DateTimeOffset.Now;
                var wake = rotate < refresh ? rotate.Value : refresh;
                var wait = wake - now;
                var midnight = start.Date.AddDays(1) - DateTime.Now;
                if (midnight < wait) wait = midnight;
                if (wait <= TimeSpan.Zero && now >= refresh) return;
                if (wait <= TimeSpan.Zero) continue;
                if (wait > TimeSpan.FromMinutes(2)) wait = TimeSpan.FromMinutes(2);
                var delay = Task.Delay(wait, cancel.Token);
                if (fetch == null) await Task.WhenAny(changed, delay);
                else await Task.WhenAny(changed, delay, fetch);
            }
        }
        finally
        {
            cancel.Cancel();
            if (fetch != null)
            {
                try { await fetch; }
                catch (Exception) when (cancel.IsCancellationRequested) { }
            }
        }
    }
}
