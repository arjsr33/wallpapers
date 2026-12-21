using System.Globalization;
using System.Text.RegularExpressions;

sealed class CommandLineOptions : DownloadOptions
{
    public int? Days { get; init; }
    public DateOnly? TargetDate { get; init; }
    public bool DryRun { get; init; }
    public bool ShowHelp { get; init; }

    public static string HelpText =>
        """
        Bing Wallpaper Downloader

        Downloads today's distinct Bing wallpapers across markets in 4K.

        Usage:
          BingWallpaperDownloader [options]
          dotnet run --project BingWallpaperDownloader -- [options]

        Options:
              --date <date>           Choose a calendar date, yyyy-MM-dd or yyyyMMdd
              --pick-date             Prompt for a date (Enter for today)
          -d, --days <number>         Latest 1-8 published days in each market
          -m, --market <code>         all (default) or one market, e.g. en-IN, en-US, ja-JP
          -o, --output <directory>    Output folder. Default: Pictures\Bing Wallpapers
          -q, --quality <mode>        4k (default), original, highest, or a size such as 1280x720 or 1080x1920
              --metadata              Save JSON attribution, source and dimensions
              --include-non-wallpaper Include images Bing marks as unavailable for wallpaper use
              --overwrite             Replace existing downloads
              --dry-run               Preview matches and URLs without saving anything
          -h, --help                  Show help

        Older dates use the Bing Wallpaper Archive index at bing.npanuhin.me.
        Images are downloaded from Bing. 4k and uhd require at least 3840x2160.

        Examples:
          BingWallpaperDownloader --date 2026-05-13 --metadata
          BingWallpaperDownloader --pick-date
          BingWallpaperDownloader --days 8 --market en-IN --dry-run
        """;

    public static CommandLineOptions Parse(string[] args)
    {
        int? days = null;
        var pickDate = false;
        DateOnly? targetDate = null;
        var market = "all";
        var outputDirectory = DefaultOutputDirectory();
        var quality = "4k";
        var includeNonWallpaper = false;
        var overwrite = false;
        var metadata = false;
        var dryRun = false;
        var help = false;

        for (var index = 0; index < args.Length; index++)
        {
            var arg = args[index];
            switch (arg)
            {
                case "-h":
                case "--help":
                    help = true;
                    break;
                case "-d":
                case "--days":
                    days = ParseInt(ReadValue(args, ref index, arg), arg);
                    break;
                case "--pick-date":
                    pickDate = true;
                    break;
                case "--date":
                    targetDate = ParseDate(ReadValue(args, ref index, arg), arg);
                    break;
                case "-m":
                case "--market":
                    market = ReadValue(args, ref index, arg).Trim();
                    break;
                case "-o":
                case "--output":
                    outputDirectory = Path.GetFullPath(ReadValue(args, ref index, arg));
                    break;
                case "-q":
                case "--quality":
                    quality = ReadValue(args, ref index, arg).ToLowerInvariant();
                    break;
                case "--include-non-wallpaper":
                    includeNonWallpaper = true;
                    break;
                case "--overwrite":
                    overwrite = true;
                    break;
                case "--metadata":
                    metadata = true;
                    break;
                case "--dry-run":
                    dryRun = true;
                    break;
                default:
                    throw new ArgumentException($"Unknown argument: {arg}{Environment.NewLine}{HelpText}");
            }
        }

        if (days is < 1 or > BingSettings.MaxDaysAvailable)
        {
            throw new ArgumentException($"--days must be between 1 and {BingSettings.MaxDaysAvailable}.");
        }

        if ((days.HasValue && targetDate.HasValue) || (pickDate && (days.HasValue || targetDate.HasValue)))
        {
            throw new ArgumentException("Choose just one of --date, --pick-date or --days.");
        }

        if (!WallpaperSize.IsSupported(quality))
        {
            throw new ArgumentException("--quality must be one of: 4k, uhd, highest, 1080p.");
        }

        if (market.Equals("all", StringComparison.OrdinalIgnoreCase))
        {
            market = "all";
        }
        else if (Regex.IsMatch(market, @"^[a-zA-Z]{2,3}-[a-zA-Z]{2}$"))
        {
            var parts = market.Split('-');
            market = $"{parts[0].ToLowerInvariant()}-{parts[1].ToUpperInvariant()}";
        }
        else
        {
            throw new ArgumentException("--market must be all or a market code such as en-IN.");
        }

        if (pickDate && !help)
        {
            Console.Write("Wallpaper date (yyyy-MM-dd, Enter for today): ");
            var input = Console.ReadLine()?.Trim();
            if (!string.IsNullOrEmpty(input))
            {
                targetDate = ParseDate(input, "--date");
            }
        }

        var today = DateOnly.FromDateTime(DateTime.Today);
        if (targetDate > today)
        {
            throw new ArgumentException("--date cannot be in the future.");
        }

        return new CommandLineOptions
        {
            Days = days,
            TargetDate = days.HasValue ? null : targetDate ?? today,
            Market = market,
            OutputDirectory = outputDirectory,
            Quality = quality,
            IncludeNonWallpaperImages = includeNonWallpaper,
            Overwrite = overwrite,
            SaveMetadata = metadata,
            DryRun = dryRun,
            ShowHelp = help
        };
    }

    private static string ReadValue(string[] args, ref int index, string optionName)
    {
        if (index + 1 >= args.Length)
        {
            throw new ArgumentException($"{optionName} requires a value.");
        }

        index++;
        return args[index];
    }

    private static int ParseInt(string value, string optionName)
    {
        if (!int.TryParse(value, out var result))
        {
            throw new ArgumentException($"{optionName} must be a whole number.");
        }

        return result;
    }

    private static DateOnly ParseDate(string value, string optionName)
    {
        string[] formats = ["yyyy-MM-dd", "yyyyMMdd"];
        if (!DateOnly.TryParseExact(
            value,
            formats,
            CultureInfo.InvariantCulture,
            DateTimeStyles.None,
            out var result))
        {
            throw new ArgumentException($"{optionName} must be a date in yyyy-MM-dd or yyyyMMdd format.");
        }

        return result;
    }
}
