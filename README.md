<p align="center"><img src="BingWallpaper.Desktop/Assets/App.png" alt="" width="96"></p>
<h1 align="center">Bing Wallpapers</h1>

Choose a date, preview Bing homepage photos from up to 15 regions, and download the ones you want. Pick **4K UHD** or another available size for a monitor, tablet, or phone.

## Download

These x64 desktop builds include the .NET runtime. All downloads are available on the [GitHub release page](https://github.com/arjsr33/bing-wallpapers/releases/latest).

| System | Download | Get started |
| --- | --- | --- |
| Windows | [BingWallpapers.exe](https://github.com/arjsr33/bing-wallpapers/releases/download/v1.1.0/BingWallpapers.exe) | Double-click the EXE. The build is unsigned, so Windows may show a publisher warning. |
| Ubuntu and Debian | [Debian package](https://github.com/arjsr33/bing-wallpapers/releases/download/v1.1.0/bing-wallpapers_1.1.0_amd64.deb) | Install the package and open **Bing Wallpapers** from Applications. |
| Other Linux desktops | [Portable archive](https://github.com/arjsr33/bing-wallpapers/releases/download/v1.1.0/BingWallpapers-linux-x64.tar.gz) | Extract the archive and run **BingWallpapers**. To add it to your application grid, run `bash install.sh` inside the extracted folder. |

[SHA-256 checksums](https://github.com/arjsr33/bing-wallpapers/releases/download/v1.1.0/SHA256SUMS) are available for all three files.

![Bing Wallpapers showing a daily collection, photo previews and the download controls](docs/desktop.png)

## Save a wallpaper

1. Click the date to open the calendar, or use the day arrows. **All regions** groups copies of the same photo together. Regions publish at different times, so refresh later if some are missing.
2. Click a thumbnail to preview the photo. All photos start selected. Toggle the check marks to choose a subset.
3. Click the resolution button to see sizes available for every selected photo. The app checks the JPEG headers from Bing. To see options specific to one photo, select just that photo.
4. Click **Save to** to change the destination. The default is **Pictures/Bing Wallpapers**. Use the sliders button to save photo details as JSON.
5. Click **Download**. The app verifies each JPEG before saving it and skips existing copies of the requested size. Cancelling leaves completed downloads in place.

**4K UHD** requires at least 3840 × 2160 pixels. Other numbered sizes must match exactly. Bing supplies the crops, so portrait and landscape options can differ between photos. The app remembers your resolution, folder, and metadata preferences.

For older dates the app looks up image IDs using the [Bing Wallpaper Archive](https://github.com/npanuhin/Bing-Wallpaper-Archive) at `bing.npanuhin.me`. Coverage varies by date and region. The photos come from Bing.

## Linux desktop integration

The Linux build runs on x64 glibc desktops with X11 or XWayland. Choose the Debian package or the portable version. To use the portable version from a terminal, run these commands from your downloads directory.

```sh
tar -xzf BingWallpapers-linux-x64.tar.gz
cd BingWallpapers-linux-x64
./BingWallpapers
```

The optional `bash install.sh` step copies the app, icon and desktop entry into your user data directory, usually `~/.local/share`. It requires no administrator privileges. Run it again from the next release to update the user installation.

## Build from source

The Avalonia desktop project uses the .NET 10 SDK. Running `bash packaging/publish.sh` on Linux with the SDK, Bash, tar and dpkg-deb builds the Windows and Linux packages in `dist/`.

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
