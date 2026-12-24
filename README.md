<p align="center"><img src="assets/App.png" alt="" width="96"></p>
<h1 align="center">Wallpapers</h1>

Find a wallpaper by date, source or subject. Explore **Nature**, **Wildlife**, **Cities** and **Art** alongside daily photography from Bing, NASA, Wikimedia and more. Preview photos, save originals or set up automatic downloads and desktop rotation. Built in pure Rust for Windows and Linux — no .NET, Electron, Node.js, or Python runtime required.

Made using the [Openverse API](https://docs.openverse.org/terms_of_service). Openverse does not endorse or certify Wallpapers.

## Download 2.3.1

[Release notes and earlier versions](https://github.com/arjsr33/wallpapers/releases)

| System | x64 download | Get started |
| --- | --- | --- |
| Windows | [Wallpapers.exe](https://github.com/arjsr33/wallpapers/releases/download/v2.3.1/Wallpapers.exe) | Double-click the standalone EXE. Windows may show a publisher warning because the EXE lacks an Authenticode certificate. |
| Debian and Ubuntu | [Debian package](https://github.com/arjsr33/wallpapers/releases/download/v2.3.1/wallpapers_2.3.1_amd64.deb) | Install and open **Wallpapers** from Applications. |
| Other Linux desktops | [Portable Linux archive](https://github.com/arjsr33/wallpapers/releases/download/v2.3.1/Wallpapers-linux-x64.tar.gz) | Extract and run **Wallpapers**. Run `bash install.sh` for a per-user launcher and icons, or `bash install.sh --uninstall` to remove the portable installation and its Daily registration. Your photos and picker preferences stay on disk. |

[Verify your download](docs/verification.md) using the release `SHA256SUMS` and its `SHA256SUMS.sigstore.json` Sigstore bundle.

The Linux builds target glibc 2.35 or newer and a graphical desktop. For the Linux folder dialog, install `zenity` or `kdialog`, or enter an absolute path directly.

**Upgrading from earlier versions** — Existing preferences, schedules, download ledgers, favorites and exclusions use the same `BingWallpapers` data directory and survive upgrades. Version 2.0 schedules remain Bing-only; version 2.1 and 2.2 schedules keep their saved sources without subscribing to new channels automatically. On Linux, if you previously ran `install.sh` from a portable archive and later install the `.deb` package, run `bash install.sh --uninstall` so the per-user launcher no longer overrides `/usr/bin/wallpapers`. The **System** tab warns automatically if both are detected.

![Wallpapers showing a daily collection and download controls](docs/desktop.png)

## Photo sources

Wallpapers offers 12 providers across 14 selectable channels and clearly distinguishes **Provider daily picks** (officially selected by the publisher for that date) from **Wallpapers date picks** (deterministically chosen from open-access collections by calendar date). See [docs/providers.md](docs/providers.md) for the full compatibility, resolution and rights matrix.

### Daily categories (date-based & curated)

| Category | Selection type | How each day’s wallpapers are chosen |
| --- | --- | --- |
| Nature | Wallpapers date pick | Wide 4K+ CC0 / public-domain landscapes found via [Openverse](https://openverse.org/) and verified on Wikimedia Commons |
| Wildlife | Wallpapers date pick | Openverse wildlife plus research-grade CC0 bird/mammal observations from [iNaturalist](https://www.inaturalist.org/) (English taxon names) |
| Cities | Wallpapers date pick | Openverse cityscapes/architecture plus 28 Carol M. Highsmith photographs from the [Library of Congress](https://www.loc.gov/free-to-use/) via IIIF |
| Art | Wallpapers date pick & Provider daily pick | Thousands of live CC0 paintings from [The Met](https://www.metmuseum.org/hubs/open-access) and the [Cleveland Museum of Art](https://www.clevelandart.org/open-access), plus [Open Art Archive](https://openartarchive.com/werk-des-tages/) daily picks resolved on Commons |

Selections from Openverse, iNaturalist, The Met and Cleveland are cached locally by date and source ID (up to 400 dates per channel) so revisiting historical dates returns the same artwork. No API key or account is required.

### Publisher-selected daily feeds

| Source | What appears in the gallery |
| --- | --- |
| [Bing](https://www.bing.com/) | Distinct homepage photos across up to 15 live regional feeds (13 historical archive indexes via `bing.npanuhin.me`), with English-preferred titles and sorted region labels |
| [NASA](https://science.nasa.gov/apod/) | Astronomy Picture of the Day, supporting both RSS HD originals and historical/rollover HTML pages, skipping video-only entries |
| [Wikimedia Commons](https://commons.wikimedia.org/wiki/Commons:Picture_of_the_day) | Picture of the Day with creator and license metadata |
| [English Wikipedia](https://en.wikipedia.org/wiki/Wikipedia:Picture_of_the_day) | English Wikipedia Picture of the Day resolved on Wikimedia Commons (skipping non-photo icons) |
| [AAPOD2](https://www.aapod2.com/blog) | Amateur Astronomy Picture of the Day indexed by publication date |
| [NASA Earth](https://science.nasa.gov/earth/earth-observatory/image-of-the-day/) | Lead `_lrg` photograph matching the date in the rolling Earth Observatory feed |

## Browse and download

1. Choose a date with the calendar or arrows (`Alt+Left` / `Alt+Right`), switch between **List** and **Grid** views, and filter by category, individual sources or Bing region.
2. Browse previews with the mouse or keyboard (`Up`/`Down`/`Left`/`Right`, `Space` to toggle download selection, `F` to favorite, `R` to refresh, `Esc` to close popups).
3. Click **Size** to inspect available resolutions. **Best available** prefers Bing 4K UHD and saves native originals from other sources without upscaling. When mixed-resolution photos are selected, the size dialog reports exactly how many qualify for **4K UHD**, explains which photos have smaller native dimensions, and offers a one-click switch to **Best available**.
4. Choose **Save to…** or enter an absolute path (default `Pictures/Wallpapers`). Check **JSON** to write attribution, provider, selection kind, dimensions and source URL next to each downloaded image.
5. Click **Download**. Progress updates per photo and **Cancel** stops safely while leaving completed files intact. Downloads enforce HTTPS across redirects, check free disk space, `Content-Length`, file headers/EOF markers and exact dimensions, and save atomically.

## Daily automation, rotation & file safety

**Daily automation is disabled by default.** Opening Wallpapers on a fresh profile creates no scheduled tasks, timers, startup entries, or background processes.

- **Event-driven zero-idle scheduling:** Enable **Daily → Schedule daily downloads** and click **Save changes**. Wallpapers registers a per-user login entry and a single OS alarm (Windows Task Scheduler `LeastPrivilege` interactive task or Linux `systemd-run --user` transient timer). Each wake job performs due downloads/rotations, schedules the next earliest event, and exits — leaving **0 MiB resident app RAM** between jobs when the picker and optional tray are closed.
- **Desktop rotation:** Rotate **Today’s photos**, **Last 7 days**, **Last 30 days**, **Custom range** (1–3,650 days), **Entire folder**, or **Favorites only** in newest, oldest, or re-seeded shuffle order, with optional morning/evening schedules, multi-monitor support, optional subfolder inclusion (off by default), and pause-on-battery deferral.
- **Supported desktop environments:** Windows 10/11 (single & multi-monitor via `IDesktopWallpaper`), GNOME, Ubuntu, Unity, KDE Plasma, Cinnamon, MATE, and **XFCE** (`xfconf-query`).
- **Opt-in file cleanup:** Automatic deletion is **disabled by default** and visually highlighted when enabled. Only unmodified files owned by Daily in the active folder matching their recorded 64-char SHA-256 hash and modification timestamp can expire. Personal photos, manual downloads, edited files, symlinks and favorites are protected. Use **Preview eligible files** in **Daily** to inspect qualifying files before or after enabling cleanup.
- **Optional updates:** Checks stable GitHub releases, cross-verifies exact size, GitHub SHA-256 digest and the release `SHA256SUMS` manifest over HTTPS, and stages the file for manual installation. Updates are never executed automatically.

## Library, System & Appearance

- **Library:** Switch between Picker and Daily folders, toggle optional subfolder scanning, search by filename/date/source, sort by Newest/Oldest/Largest/Name, preview images asynchronously with dimensions and file sizes, open containing folders, mark favorites/exclusions, and apply wallpapers directly.
- **System:** Monitor live and peak RAM per process (Picker, optional Tray, Active task), view OS/desktop info, next scheduled job, last sync status, last background error, tracked download count, switch between **Dark** and **Light** themes, open the data folder, export `ThirdPartyNotices.txt`, and see warnings if a portable Linux launcher overrides `/usr/bin/wallpapers`.

## Command line

Use `wallpapers` (Debian package), `./Wallpapers` (portable Linux), or `Wallpapers.exe` (Windows). Running with no arguments opens the desktop picker.

```sh
wallpapers --version
wallpapers --help
wallpapers --pick-date
wallpapers --categories nature,wildlife --quality highest --metadata
wallpapers --categories cities --providers openverse --dry-run
wallpapers --providers all --date 2026-12-24 --quality highest --dry-run
wallpapers --providers bing --days 8 --quality 1920x1080 --output ./downloads --metadata
wallpapers --next
wallpapers --previous
wallpapers --toggle-pause
wallpapers --disable
wallpapers --check-update
wallpapers --licenses
```

## Build from source

Requires stable Rust (2024 edition). Use Ubuntu 22.04 or a glibc 2.35 sysroot for distribution. Packaging checks both extracted binaries with `readelf` and rejects newer glibc requirements. Linux builds need a C toolchain, `pkg-config`, Bash, `tar`, `sha256sum` and `dpkg-deb`. Native MSVC builds use the Windows SDK resource compiler to embed the application icon. Cross-compiling Windows executables from Linux requires `rustup target add x86_64-pc-windows-gnu` and `mingw-w64` (`x86_64-w64-mingw32-gcc` and `x86_64-w64-mingw32-windres`).

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked
cargo run --release --locked

# Build Linux + Windows packages (requires mingw-w64)
bash packaging/publish.sh

# Build Linux packages only
bash packaging/publish.sh --linux-only
```

To regenerate icons from `assets/App.svg`, run `python3 packaging/render-icons.py` (requires PyGObject, `librsvg`, Pycairo). After dependency changes, fetch both targets and run `python3 packaging/notices.py`.

## Documentation

- [Architecture](docs/architecture.md)
- [Providers & Licensing](docs/providers.md)
- [Performance & Memory Benchmarks](docs/performance.md)
- [Download Verification](docs/verification.md)
- [Troubleshooting](docs/troubleshooting.md)
- [Privacy Notice](PRIVACY.md)
- [Security Policy](SECURITY.md)
- [Changelog](CHANGELOG.md)
- [Contributing](CONTRIBUTING.md)
- [Third-Party Notices](ThirdPartyNotices.txt)

This project is independent of all photo providers. Photo rights belong to their respective owners.
