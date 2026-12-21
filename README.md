<p align="center"><img src="BingWallpaper.Desktop/Assets/App.png" alt="" width="96"></p>
<h1 align="center">Bing Wallpapers</h1>

Choose a date, preview Bing homepage photos from up to 15 regions, and download the ones you want. Pick **4K UHD** or another available size for a monitor, tablet, or phone.

## Download

These x64 desktop builds include the .NET runtime. All downloads are available on the [GitHub release page](https://github.com/arjsr33/bing-wallpapers/releases/latest).

| System | Download | Get started |
| --- | --- | --- |
| Windows | [BingWallpapers.exe](https://github.com/arjsr33/bing-wallpapers/releases/download/v1.4.0/BingWallpapers.exe) | Double-click the EXE. The build is unsigned, so Windows may show a publisher warning. |
| Ubuntu and Debian | [Debian package](https://github.com/arjsr33/bing-wallpapers/releases/download/v1.4.0/bing-wallpapers_1.4.0_amd64.deb) | Install the package and open **Bing Wallpapers** from Applications. |
| Other Linux desktops | [Portable archive](https://github.com/arjsr33/bing-wallpapers/releases/download/v1.4.0/BingWallpapers-linux-x64.tar.gz) | Extract the archive and run **BingWallpapers**. To add it to your application grid, run `bash install.sh` inside the extracted folder. |

[SHA-256 checksums](https://github.com/arjsr33/bing-wallpapers/releases/download/v1.4.0/SHA256SUMS) are available for all three files.

![Bing Wallpapers showing a daily collection, photo previews and the download controls](docs/desktop.png)

## Save a wallpaper

1. Click the date to open the calendar, or use the day arrows. **All regions** groups copies of the same photo together. Regions publish at different times, so refresh later if some are missing.
2. Click a thumbnail to preview the photo. All photos start selected. Toggle the check marks to choose a subset.
3. Click the resolution button to see sizes available for every selected photo. The app checks the JPEG headers from Bing. To see options specific to one photo, select just that photo.
4. Click **Save to** to change the destination. The default is **Pictures/Bing Wallpapers**. Use the sliders button to save photo details as JSON.
5. Click **Download**. The app verifies each JPEG before saving it and skips existing copies of the requested size. Cancelling leaves completed downloads in place.

**4K UHD** requires at least 3840 × 2160 pixels. Other numbered sizes must match exactly. Bing supplies the crops, so portrait and landscape options can differ between photos. The app remembers your resolution, folder, and metadata preferences.

For older dates the app looks up image IDs using the [Bing Wallpaper Archive](https://github.com/npanuhin/Bing-Wallpaper-Archive) at `bing.npanuhin.me`. Coverage varies by date and region. The photos come from Bing.

### Why can 15 regions show just one photo?

Bing often publishes the same photograph in many markets with different captions and localized file IDs. **All regions** groups these by Bing photo ID and calendar date. The badge shows how many feeds share the current photo. Hover over it to see their names, or over the region count below the preview to see the breakdown and any missing feeds. There is no limit of three per day. The app checks 15 live feeds, including the rest-of-world feed, and up to 13 historical indexes. Coverage depends on the date, region and wallpaper availability.

## Daily downloads

**Off by default.** Browsing wallpapers does not register a startup item. To enable daily saving, choose **Save to** and the resolution in the main window, open **Daily**, switch it on, and save. Daily downloads use that folder and size for all regions. To update them later, change the main window settings and choose **Daily → Downloads → Use main window settings**. A one-off download elsewhere leaves the daily folder alone.

- The per-user helper checks immediately, at sign-in, at local midnight, and hourly while signed in. It can run with the window closed. Hourly checks pick up late regions and retry failures. It catches up within Bing’s recent feed, up to eight days including today, starting on the day you enabled it.
- Each distinct photo is saved once per day and size as a JPEG. Desktop changes are off by default. **Daily** shows the last check and any errors.
- **Keep forever** is the default. **Downloads → Delete after** permanently removes only unchanged daily downloads in the configured folder after 1–3650 days from download. This includes earlier daily downloads in that folder. Manual downloads, pre-existing photos and edited files are excluded. There is no archive.
- Switch **Daily** off and save to stop checks and automatic deletion, remove the login entry and keep existing photos. Turn it off before moving or uninstalling a portable copy. Enabling it uses the current executable path in the Windows user’s Run key or a Linux XDG autostart entry.

### Automatic desktop wallpaper

1. Open **Daily**, enable daily downloads and go to **Rotation**. Switch on **Set desktop wallpaper daily** for one Bing photo per day.
2. To change photos during the day, select **Rotate photos every** and enter 1–1,440 minutes. Choose a collection and an order, then save.
3. Close the window if you like. Rotation works while you’re signed in. It uses files on your computer, independently of the hourly checks for new Bing photos.

| Photos | What appears |
| --- | --- |
| Today’s Bing photos | The default. Only today’s daily Bing photos at the selected size. Late regional photos join as they arrive. |
| Last 7 days | Today and the six previous days in the daily folder. |
| Last 30 days | Today and the 29 previous days in the daily folder. |
| Custom range | 1–3,650 days including today. |
| Entire folder | All supported images directly inside the daily folder, regardless of date or size. |

The folder options can show personal photos. Date ranges use the `yyyy-MM-dd_` filename prefix when present and the local last-modified date otherwise. They use existing files and do not download a backlog. The app skips hidden files, symbolic links and subfolders. It supports JPEG, PNG, WebP, BMP and GIF (first frame). Images requiring conversion are limited to 64 megapixels. Rotation never makes a personal photo eligible for deletion.

Choose **Newest first**, **Oldest first** or **Shuffle**. For today’s Bing photos the first two use the order in which the app collected them or its reverse. A fixed shuffled collection cycles through each file before repeating. With just one photo the desktop stays put. The helper remembers your place across restarts.

If you already have a helper running, turn **Daily** off before updating or sign out and back in after the update. Existing 1.3 settings default to today’s Bing photos.

### RAM usage

Open **Daily → RAM usage** even if daily downloads are off. The tab refreshes every two seconds and shows current and peak resident memory for this window’s process and the daily helper, in MiB. The combined total adds the two current working sets, so shared memory can be counted twice. Peak values cover the lifetime of each process. Readings vary with the desktop, graphics driver, images and activity. Closing the window releases the app process. Turning off **Daily** stops the helper.

## Next wallpaper

Click **Next wallpaper** to save and apply one photo, starting from the displayed date and region. Repeated clicks continue through earlier dates. Existing copies are reused. The preview arrows only browse. This button works with Daily off and never enables it.

Windows, GNOME, KDE Plasma with `plasma-apply-wallpaperimage`, Cinnamon and MATE support desktop changes. Other desktops can still save the files. The app keeps up to two local display copies so expiration won’t break your current wallpaper.

On Linux, right-click the installed launcher and choose **Next wallpaper** where desktop actions are supported. For a custom shortcut, run `BingWallpapers.exe --next` on Windows, `bing-wallpapers --next` with the Debian package or `./BingWallpapers --next` from the portable folder. Shortcuts use all regions from today and your last manual folder and size. The system slideshow’s own Next command remains separate.

## Linux desktop integration

The Linux build runs on x64 glibc desktops with X11 or XWayland. Choose the Debian package or the portable version. To use the portable version from a terminal, run these commands from your downloads directory.

```sh
tar -xzf BingWallpapers-linux-x64.tar.gz
cd BingWallpapers-linux-x64
./BingWallpapers
```

The optional `bash install.sh` step copies the app, icon and desktop entry into your user data directory, usually `~/.local/share`. It requires no administrator privileges. Run it again from the next release to update the user installation.

## Build from source

The app uses [Avalonia](https://github.com/AvaloniaUI/Avalonia), an open-source .NET framework for the desktop interface. Build it with the .NET 10 SDK. Running `bash packaging/publish.sh` on Linux with the SDK, Bash, tar and dpkg-deb builds the Windows and Linux packages in `dist/`.

```sh
dotnet run --project BingWallpaper.Desktop
```

To build just the standalone Windows EXE on Windows or Linux, run the following command.

```sh
dotnet publish BingWallpaper.Desktop -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true -p:DebugType=None -o dist
```

The icon files are included in the repository. To regenerate them from `Assets/App.svg`, run `python3 packaging/render-icons.py` with PyGObject, librsvg and Pycairo installed.

## Command line

The original console project and offline tests target .NET 9. Use the .NET 9 SDK or a newer SDK with the .NET 9 runtime.

```sh
dotnet run --project BingWallpaperDownloader -- --pick-date
dotnet run --project BingWallpaperDownloader -- --date 2026-05-13 --market en-IN --quality 1080x1920
dotnet run --project BingWallpaperDownloader -- --days 8 --quality 1280x720 --output ./downloads --metadata
dotnet run --project BingWallpaperDownloader -- --help
dotnet test BingWallpaperDownloader.Tests
```

Choose one of `--date`, `--pick-date`, or `--days`. Without these options the app uses today. Use `--quality` with a size such as `1920x1200` or `720x1280`, or choose `4k`, `original`, or `highest` (allows smaller fallbacks). The console accepts `uhd`, `1440p`, `1080p` and `720p` as aliases. Use `--dry-run` to list candidate URLs without fetching images.

This independent project is unaffiliated with Microsoft. Credits appear with the photos. [Third-party notices](BingWallpaper.Desktop/ThirdPartyNotices.txt) cover the bundled components.
