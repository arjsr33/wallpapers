using System.Globalization;
using System.Text.Json.Serialization;

[JsonConverter(typeof(JsonStringEnumConverter<RotationSource>))]
public enum RotationSource { Today, Week, Month, Custom, Folder }

[JsonConverter(typeof(JsonStringEnumConverter<RotationOrder>))]
public enum RotationOrder { Newest, Oldest, Shuffle }

public static class RotationLibrary
{
    private static readonly HashSet<string> Extensions = new(StringComparer.OrdinalIgnoreCase)
    {
        ".jpg", ".jpeg", ".jfif", ".png", ".webp", ".bmp", ".gif"
    };

    // Only inspect metadata here. Decode at most one candidate at a time when applying.
    public static List<string> ListFiles(DailySettings settings, DateOnly today, Func<bool>? active = null)
    {
        int days = settings.Source switch
        {
            RotationSource.Week => 7,
            RotationSource.Month => 30,
            RotationSource.Custom => settings.CustomDays,
            RotationSource.Folder => 0,
            _ => throw new ArgumentException("Today uses the daily download history.")
        };
        var directory = new DirectoryInfo(settings.Folder);
        if (!directory.Exists) return [];
        var options = new EnumerationOptions
        {
            RecurseSubdirectories = false, IgnoreInaccessible = true,
            AttributesToSkip = FileAttributes.Hidden | FileAttributes.ReparsePoint | FileAttributes.System
        };
        var photos = new List<(string Path, DateOnly Day, DateTime Modified)>();
        int count = 0;
        foreach (var file in directory.EnumerateFiles("*", options))
        {
            if (++count % 256 == 0 && active?.Invoke() == false) return [];
            if (!Extensions.Contains(file.Extension) || file.Name.StartsWith('.')) continue;
            try
            {
                if (file.Length == 0) continue;
                var modified = file.LastWriteTime;
                var name = file.Name;
                var day = name.Length > 10 && name[10] == '_' &&
                    DateOnly.TryParseExact(name.AsSpan(0, 10), "yyyy-MM-dd", CultureInfo.InvariantCulture,
                        DateTimeStyles.None, out var published) ? published : DateOnly.FromDateTime(modified);
                if (days > 0 && (day > today || today.DayNumber - day.DayNumber >= days)) continue;
                photos.Add((file.FullName, day, modified));
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
        }
        photos.Sort((a, b) =>
        {
            int order = a.Day.CompareTo(b.Day);
            if (order == 0) order = a.Modified.CompareTo(b.Modified);
            if (order == 0) return string.CompareOrdinal(a.Path, b.Path);
            return settings.Order == RotationOrder.Oldest ? order : -order;
        });
        return photos.ConvertAll(item => item.Path);
    }
}
