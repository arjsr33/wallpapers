using System.Diagnostics;
using System.Text.Json;

namespace BingWallpaper.Desktop;

internal sealed record MemoryUsage(long Current, long Peak)
{
    internal static string Format(long bytes) => $"{bytes / 1048576d:N1} MiB";

    private sealed record Worker(int Pid, DateTime StartedUtc);
    private static readonly string WorkerPath = Path.Combine(Preferences.DataDirectory, "daily-process.json");

    // Written only by the single worker holding daily.lock. Validate the start time
    // as well as the PID so a stale marker cannot report an unrelated process.
    internal static void RegisterWorker()
    {
        using var process = Process.GetCurrentProcess();
        StateFiles.Write(WorkerPath, new Worker(process.Id, process.StartTime.ToUniversalTime()));
    }

    internal static MemoryUsage App()
    {
        using var process = Process.GetCurrentProcess();
        return new(process.WorkingSet64, process.PeakWorkingSet64);
    }

    internal static MemoryUsage? Helper()
    {
        try
        {
            var worker = StateFiles.Read<Worker>(WorkerPath);
            if (worker == null) return null;
            using var process = Process.GetProcessById(worker.Pid);
            if (process.HasExited || (process.StartTime.ToUniversalTime() - worker.StartedUtc).Duration() >
                TimeSpan.FromSeconds(1)) return null;
            return new(process.WorkingSet64, process.PeakWorkingSet64);
        }
        catch (Exception ex) when (ex is IOException or InvalidOperationException or ArgumentException or
            UnauthorizedAccessException or System.ComponentModel.Win32Exception or JsonException)
        {
            return null;
        }
    }
}
