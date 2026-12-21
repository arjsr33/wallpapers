<p align="center"><img src="assets/App.png" alt="" width="96"></p>
<h1 align="center">Bing Wallpapers</h1>

Browse daily Bing photos by date and region, download the sizes Bing offers, and optionally rotate your desktop wallpaper. **2.0.0 is a Rust rewrite** of the picker, downloader and background helper. The [1.x releases](https://github.com/arjsr33/bing-wallpapers/releases) remain available.

## Download 2.0.0

| System | x64 download | Get started |
| --- | --- | --- |
| Windows | [BingWallpapers.exe](https://github.com/arjsr33/bing-wallpapers/releases/download/v2.0.0/BingWallpapers.exe) | Double-click the standalone EXE. It is unsigned, so Windows may display a publisher warning. |
| Debian and Ubuntu | [Debian package](https://github.com/arjsr33/bing-wallpapers/releases/download/v2.0.0/bing-wallpapers_2.0.0_amd64.deb) | Install and open **Bing Wallpapers** from Applications. |
| Other Linux desktops | [Portable Linux archive](https://github.com/arjsr33/bing-wallpapers/releases/download/v2.0.0/BingWallpapers-linux-x64.tar.gz) | Extract and run **BingWallpapers**. Run `bash install.sh` in the extracted directory for a user launcher and icons. |

[SHA-256 checksums](https://github.com/arjsr33/bing-wallpapers/releases/download/v2.0.0/SHA256SUMS) cover all three downloads. The app needs no .NET installation. The Linux builds use glibc 2.35 or newer and a graphical desktop. For the Linux folder dialog, install Zenity or KDialog, or type an absolute path directly.

**Upgrading from 1.x** — Disable Daily in the old program before replacing or moving a portable copy. If you kept it enabled, exit the old helper by signing out and back in after upgrading. Version 2 reads the 1.4 folder, size and enabled daily settings. Open Daily and save to register the new executable path. Automatic deletion leaves files created before the upgrade alone.

![Bing Wallpapers showing a daily collection and download controls](docs/desktop.png)

## Browse and download

1. Select a date on the calendar or step through days with the arrows. Choose **All regions** or one regional feed.
2. Click a photo for a larger preview. Use checkboxes to select one or more. Choose **Favorite** to keep a photo or **Exclude** to skip it in automatic downloads and rotation.
3. Click the size button to check which sizes are available for every selected photo. Select one photo to see its own options. **4K UHD** requires at least 3840 × 2160 pixels. Other numbered sizes must match exactly. Bing provides the landscape and portrait crops.
4. Choose **Save to** or enter a path. The default is **Pictures/Bing Wallpapers**. **JSON** saves photo details next to new images.
5. Click **Download**. The app checks JPEG dimensions and skips existing copies in the requested size. Cancel leaves completed files in place.

**Next wallpaper** saves and applies one photo, starting from the displayed date and market. Repeated clicks continue through earlier photos. The app reuses existing copies. This also works with Daily off. The operating system's own slideshow controls remain separate.

### Why are there sometimes just a few photos?

Bing frequently reuses the same photograph in many regions with localized titles and file IDs. The picker groups results by date and photo ID and shows the regions sharing each photo. It checks up to 15 live feeds. There is no three-photo limit. Regions publish at different times, and some entries are unavailable as wallpapers. For older dates, the app uses up to 13 indexes from the [Bing Wallpaper Archive](https://github.com/npanuhin/Bing-Wallpaper-Archive) at `bing.npanuhin.me`. Availability varies. Images come from Bing.

## Daily and rotation

**Daily is off by default.** Opening the picker on a fresh profile registers no login entry. Enable **Daily → Run in the background at sign-in**, choose the folder and resolution, then **Save changes**. The picker and daily folder can differ. To stop the helper and remove its login entry, uncheck the option and save. Existing photos stay in place.

- Checks run immediately, at sign-in, around midnight and hourly while signed in. Each check looks for late regions and missed photos in Bing's recent feed, up to eight days including today, starting on the day you enabled Daily.
- Enable **Set wallpaper daily** to apply one photo per day. Enable **Rotate every** to switch at an interval of 1–1,440 minutes. Select newest first, oldest first or shuffle. The app remembers its position.
- Choose today's Bing downloads, the last 7 or 30 days, a custom 1–3,650 days, the entire folder or favorites only. Folder ranges use the date in a `YYYY-MM-DD_` filename or the local modification date. Ranges include today and use existing files. Personal photos in the folder can appear.
- Set morning and evening start hours in local time and choose a collection for each period. The evening collection runs until the next morning.
- **Pause on battery** suspends automatic work while discharging. Optional tray controls let you open the picker, move back or forward, pause or resume, or stop Daily. Linux requires a desktop supporting StatusNotifier items, such as Plasma or GNOME with an AppIndicator extension.
- With **Download verified app updates daily**, the helper checks GitHub for stable versions and downloads a matching package only after a new version appears. It checks the size and GitHub SHA-256 digest before saving the package. Installation stays manual. Use **System** to check on demand.

### Desktop support

Windows, GNOME, Cinnamon, MATE and KDE Plasma support changing wallpaper. Other desktops can still download photos. Plasma uses `plasma-apply-wallpaperimage` for a single image. GNOME, Cinnamon and MATE use `gsettings`.

**Different photo on each display** uses the Windows desktop wallpaper API, Plasma scripting via `qdbus6` or `qdbus`, or a spanned image on supported GNOME, Cinnamon and MATE desktops. Linux needs `xrandr --listmonitors` to report the display layout correctly. Scaling, mirroring and Wayland sessions can limit monitor detection. Photos repeat when there are fewer photos than displays. The app keeps display copies so removal of the source file won't break your current wallpaper.

### Library and storage

**Library** shows the photo count and total image size of either folder. Preview local files, set one as the wallpaper, mark favorites or remove exclusions. The scanner reads visible JPEG, PNG, BMP, GIF and WebP files directly in the selected folder. It skips subfolders and symbolic links. Conversion uses the first frame and limits decoded input to 64 megapixels.

**Stop saving at** sets a limit in MiB for images in the daily folder. When a new photo would exceed the limit, the helper skips it. Manual downloads can still add files. **Delete daily downloads after** is a separate opt-in rule for 1–3,650 days from download. It permanently deletes only unmodified files created by version 2's daily helper in that folder. Favorites, manual downloads, existing images and edited photos are protected. There is no archive.

## Memory and processes

Open **System** for current and peak resident memory in MiB. The picker, timer, tray and active job are listed separately. Shared pages may be counted twice in totals. Peaks cover each process's lifetime. A finished task disappears from the list.

Closing the picker releases its previews and window buffers. With Daily enabled, a small timer starts a separate process only for due work. When that process exits, the OS reclaims the network and image buffers. The optional tray runs separately. Converting large local images or composing multiple displays temporarily uses more memory than applying a downloaded JPEG.

## Command line

Use `bing-wallpapers` with the Debian package, `./BingWallpapers` in the portable Linux folder or `BingWallpapers.exe` on Windows. No arguments opens the picker.

```sh
bing-wallpapers --pick-date
bing-wallpapers --date 2026-05-13 --market en-IN --quality 1080x1920
bing-wallpapers --days 8 --quality 1280x720 --output ./downloads --metadata
bing-wallpapers --date 2026-12-21 --dry-run
bing-wallpapers --next
bing-wallpapers --previous
bing-wallpapers --toggle-pause
bing-wallpapers --disable
bing-wallpapers --check-update
```

Pick one of `--date`, `--pick-date` or `--days` (1–8). Use `4k`, `original`, `highest` (allows smaller fallbacks), an exact resolution or the aliases `uhd`, `1440p`, `1080p` and `720p`. Run `--help` for all download switches. When desktop rotation is enabled, Next and Previous use its active playlist. Linux desktop launchers supporting actions offer these shortcuts on right-click.

## Build

Use current stable Rust with Cargo. Linux builds need a system C toolchain and pkg-config. For cross-compilation, add the GNU Windows target and install MinGW-w64 including windres. The packaging script needs Bash, tar, sha256sum and dpkg-deb.

```sh
cargo test --release --locked
cargo run --release --locked
rustup target add x86_64-pc-windows-gnu
bash packaging/publish.sh
```

Packages land in `dist/`. The published builds use glibc 2.35. On newer hosts, set `BING_GLIBC_LIB` to the target library directory containing `libc.so` and `libm.so` when building for older Linux distributions. To regenerate the included icons from `assets/App.svg`, run `python3 packaging/render-icons.py` with PyGObject, librsvg and Pycairo installed. After dependency changes, fetch both targets and run `python3 packaging/notices.py`.

This is an independent project unaffiliated with Microsoft. Photo rights belong to their respective owners. See [third-party notices](ThirdPartyNotices.txt) for bundled components. The standalone EXE can export those notices with `--licenses`.
