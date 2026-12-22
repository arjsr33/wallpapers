<p align="center"><img src="assets/App.png" alt="" width="96"></p>
<h1 align="center">Wallpapers</h1>

Find a wallpaper by date, source or subject. Explore **Nature**, **Wildlife**, **Cities** and **Art** alongside daily photography from Bing, NASA, Wikimedia and more. Preview photos, save originals or set up automatic downloads and desktop rotation. Built in Rust for Windows and Linux.

Made using the [Openverse API](https://docs.openverse.org/terms_of_service). Openverse does not endorse or certify Wallpapers.

## Download 2.2.0

| System | x64 download | Get started |
| --- | --- | --- |
| Windows | [Wallpapers.exe](https://github.com/arjsr33/wallpapers/releases/download/v2.2.0/Wallpapers.exe) | Double-click the standalone EXE. Windows may show a publisher warning because the EXE lacks an Authenticode certificate. |
| Debian and Ubuntu | [Debian package](https://github.com/arjsr33/wallpapers/releases/download/v2.2.0/wallpapers_2.2.0_amd64.deb) | Install and open **Wallpapers** from Applications. |
| Other Linux desktops | [Portable Linux archive](https://github.com/arjsr33/wallpapers/releases/download/v2.2.0/Wallpapers-linux-x64.tar.gz) | Extract and run **Wallpapers**. Run `bash install.sh` in the extracted directory for a user launcher and icons. |

[Verify your download](docs/verification.md) using the [SHA-256 checksums](https://github.com/arjsr33/wallpapers/releases/download/v2.2.0/SHA256SUMS) and their [Sigstore signature](https://github.com/arjsr33/wallpapers/releases/download/v2.2.0/SHA256SUMS.sigstore.json). The signed checksums cover all three packages.

The app needs no .NET installation. The Linux builds use glibc 2.35 or newer and a graphical desktop. For the Linux folder dialog, install Zenity or KDialog, or type an absolute path directly.

**Upgrading from Bing Wallpapers** — Turn off Daily in the old copy before replacing it so the old timer exits. Install the new version, open **Daily**, check your folder and sources and save to register its new location. Existing preferences and favorites use the same data directory. Version 2.0 schedules stay Bing-only. Version 2.1 schedules and saved picker selections keep their existing sources. Choose **All photos** to include the new ones. [Previous releases](https://github.com/arjsr33/wallpapers/releases) are still available.

On Linux, launch from Applications after installing the Debian package or running the portable installer. Both register the same icon and desktop ID for Wayland and X11. If you pinned an older copy, unpin it and pin **Wallpapers**.

![Wallpapers showing a daily collection and download controls](docs/desktop.png)

## Photo sources

Choose a category to see its daily picks, or **All photos** for the combined gallery. To mix individual sources, open the source menu beside the date, select any combination and click **Apply sources**. Each thumbnail identifies its source. **Daily** has independent controls. **Use picker settings** copies the current folder, size and sources into the unsaved schedule.

### Daily categories

| Category | How each day’s wallpapers are chosen |
| --- | --- |
| Nature | Landscapes found through [Openverse](https://openverse.org/), including mountains, forests and coastlines |
| Wildlife | Openverse wildlife and a bird or mammal observation from [iNaturalist](https://www.inaturalist.org/). Only individual CC0 photos from research-grade observations in the preceding month qualify. |
| Cities | Openverse skylines and cityscapes, plus a rotation of 28 Carol M. Highsmith photographs from the [Library of Congress](https://www.loc.gov/free-to-use/) |
| Art | Rotating open-access selections from [The Met](https://www.metmuseum.org/hubs/open-access) and the [Cleveland Museum of Art](https://www.clevelandart.org/open-access), plus the [Open Art Archive](https://openartarchive.com/werk-des-tages/) daily work when Commons provides a qualifying original |

Wallpapers picks from these collections by calendar date. The date can differ from when the photograph was taken or published. The Met and Cleveland rotations currently cover 40 and 50 works, respectively. Selections can repeat. Open Art Archive supplies its own dated pick.

Openverse searches use wide Wikimedia Commons images. Wallpapers checks the original file record for CC0 or public-domain status and dimensions of at least 3840 × 2160. When anonymous searches reach their limit or return no usable result, the app checks a smaller set of previously selected Commons images. The app remembers Openverse and iNaturalist selections locally by ID for up to 400 dates per feed. No API key or account is needed.

### Publisher-selected daily feeds

| Source | What appears in the gallery |
| --- | --- |
| [Bing](https://www.bing.com/) | Distinct homepage photos across up to 15 regional feeds, with landscape and portrait sizes |
| [NASA](https://science.nasa.gov/apod/) | Astronomy Picture of the Day, skipping video-only entries |
| [Wikimedia Commons](https://commons.wikimedia.org/wiki/Commons:Picture_of_the_day) | Picture of the Day, with creator and license when available |
| [English Wikipedia](https://en.wikipedia.org/wiki/Wikipedia:Picture_of_the_day) | The English edition’s own Picture of the Day when a compatible still image is available on Commons |
| [AAPOD2](https://www.aapod2.com/blog) | Amateur Astronomy Picture of the Day, indexed by publication date |
| [NASA Earth](https://science.nasa.gov/earth/earth-observatory/image-of-the-day/) | The lead photograph from a matching entry in the [recent Earth Observatory feed](https://science.nasa.gov/earth/earth-observatory/subscribe/feeds/) |

Photos come directly from the providers. Availability depends on the date, local time, feed history and image format. A source may publish late or skip a date. Empty days and unavailable sources do not block the other results. Hover over the feed count for details. Use **Source & credits** for the original article and photographer information where available. Check the rights on each image before sharing it.

## Browse and download

1. Select a date on the calendar or step through days with the arrows. For Bing, choose **All regions** or one regional feed.
2. Click a photo for a larger preview. Use checkboxes to select one or more. Choose **Favorite** to keep a photo or **Exclude** to skip it in automatic downloads and rotation.
3. **Best available** prefers Bing UHD and saves the originals from the other sources. Click the size button to check options for the selection. Choose only Bing photos to see extra crops. **4K UHD** requires at least 3840 × 2160 pixels. Other numbered sizes must match exactly. Smaller photos are never upscaled.
4. Choose **Save to** or enter a path. The default is **Pictures/Wallpapers**. **JSON** saves the provider, category where applicable, source URL, credit and dimensions next to each new image.
5. Click **Download**. The app checks JPEG or PNG dimensions and file endings and skips existing copies in the requested size. Cancel leaves completed files in place.

**Next wallpaper** saves and applies one photo, starting from the displayed date, sources and Bing region. Repeated clicks continue through earlier photos. The app reuses existing copies. This also works with Daily off. The operating system's own slideshow controls remain separate.

### Why are there sometimes just a few photos?

Bing frequently reuses the same photograph in many regions with localized titles and file IDs. The picker groups results by date and photo ID and shows the regions sharing each photo. It checks up to 15 live feeds. There is no three-photo limit. Regions publish at different times, and some entries are unavailable as wallpapers. For older dates, the app uses up to 13 indexes from the [Bing Wallpaper Archive](https://github.com/npanuhin/Bing-Wallpaper-Archive) at `bing.npanuhin.me`. Availability varies. The Bing images themselves come from Bing.

## Daily and rotation

**Daily is off by default.** Opening the picker on a fresh profile registers no login entry. Enable **Daily → Schedule daily downloads**, choose the sources, folder and resolution, then **Save changes**. The picker and daily folder can differ. To cancel the pending job and remove its login entry, uncheck the option and save. Existing photos stay in place.

- Saving Daily settings starts a job within a few seconds. The app downloads new photos at local midnight and checks for missed work at sign-in. It retries incomplete feeds or failed downloads hourly. If the Earth Observatory photo is missing, the scheduler can check again at 06:15 and 18:15 UTC before local midnight. Catch-up covers up to eight days including today, starting on the day Daily was enabled.
- Enable **Set wallpaper daily** to apply one photo per day. Enable **Rotate every** to switch at an interval of 1–1,440 minutes. Select newest first, oldest first or shuffle. The app remembers its position.
- Choose today's downloads from the chosen sources, the last 7 or 30 days, a custom 1–3,650 days, the entire folder or favorites only. Folder ranges use the date in a `YYYY-MM-DD_` filename or the local modification date. Ranges include today and use existing files. Personal photos in the folder can appear.
- Set morning and evening start hours in local time and choose a collection for each period. The evening collection runs until the next morning.
- **Pause on battery** defers automatic work while discharging. If a job was deferred, the app checks for power again in up to 30 minutes. Manual pause cancels the pending job until you resume. Optional tray controls let you open the picker, move back or forward, pause or resume, or stop Daily. Linux requires a desktop supporting StatusNotifier items, such as Plasma or GNOME with an AppIndicator extension.
- With **Download verified app updates daily**, the helper checks GitHub for stable versions and downloads a matching package only after a new version appears. It checks the size and GitHub SHA-256 digest before saving the package. Installation stays manual. Use **System** to check on demand.

### Desktop support

Windows, GNOME, Cinnamon, MATE and KDE Plasma support changing wallpaper. Other desktops can still download photos. Plasma uses `plasma-apply-wallpaperimage` for a single image. GNOME, Cinnamon and MATE use `gsettings`.

**Different photo on each display** uses the Windows desktop wallpaper API, Plasma scripting via `qdbus6` or `qdbus`, or a spanned image on supported GNOME, Cinnamon and MATE desktops. Linux needs `xrandr --listmonitors` to report the display layout correctly. Scaling, mirroring and Wayland sessions can limit monitor detection. Photos repeat when there are fewer photos than displays. The app keeps display copies so removal of the source file won't break your current wallpaper.

### Library and storage

**Library** shows the photo count and total image size of either folder. Preview local files, set one as the wallpaper, mark favorites or remove exclusions. The scanner reads visible JPEG, PNG, BMP, GIF and WebP files directly in the selected folder. It skips subfolders and symbolic links. Conversion uses the first frame and limits decoded input to 64 megapixels.

**Stop saving at** sets a limit in MiB for images in the daily folder. When a new photo would exceed the limit, the helper skips it. Manual downloads can still add files. **Delete daily downloads after** is a separate opt-in rule for 1–3,650 days from download. It permanently deletes only unmodified files created by version 2's daily helper in that folder. Favorites, manual downloads, existing images and edited photos are protected. There is no archive.

## Memory and processes

Open **System** for current and peak resident memory in MiB. The picker, optional tray and active job are listed separately. The next scheduled time appears above the memory readings. Shared pages may be counted twice in totals. Peaks cover each process's lifetime. A finished task disappears from the list.

**For zero idle app processes**, close the picker and leave **Keep tray icon running** off. Daily can stay enabled. Windows Task Scheduler or a Linux systemd user timer starts one job at the earliest download, rotation, schedule boundary or optional update. That job sets the next alarm and exits. The existing OS scheduler handles the wait. A scheduled rotation reads local files and only contacts the selected providers when a feed check is due. The tray, if explicitly enabled, stays in memory for its menu.

Linux automation requires `systemd-run`, `systemctl` and a working systemd user session. Windows automation requires Task Scheduler and runs with the signed-in user's privileges. Jobs do not wake a sleeping machine. Missed jobs can run after resume, and signing in restores the schedule. On Linux the timer is transient. Daily installs a per-user login entry so it can restore the timer after logout or reboot. Manual browsing and downloading work without automation.

Converting large local images or composing multiple displays temporarily uses more memory than applying a downloaded JPEG.

## Command line

Use `wallpapers` with the Debian package, `./Wallpapers` in the portable Linux folder or `Wallpapers.exe` on Windows. No arguments opens the picker.

```sh
wallpapers --pick-date
wallpapers --categories nature,wildlife --quality highest --metadata
wallpapers --categories cities --providers openverse --dry-run
wallpapers --providers wikipedia,inaturalist,loc,met,cleveland,openart --dry-run
wallpapers --date 2026-05-13 --market en-IN --quality 1080x1920
wallpapers --providers nasa,earth,wikimedia,aapod2 --quality highest --dry-run
wallpapers --providers bing --days 8 --quality 1280x720 --output ./downloads --metadata
wallpapers --date 2026-12-21 --dry-run
wallpapers --next
wallpapers --previous
wallpapers --toggle-pause
wallpapers --disable
wallpapers --check-update
```

Use `--categories all` for the four subject categories or list any of `nature,wildlife,cities,art`. Choose `--providers all` for every source including the publisher feeds. Combining both filters gives their intersection. For example, `--providers openverse --categories cities` selects only the Openverse city pick.

Specifying `--market` by itself selects Bing. Pick one of `--date`, `--pick-date` or `--days` (1–8). Use `4k`, `original`, `highest` (allows smaller fallbacks), an exact resolution or the aliases `uhd`, `1440p`, `1080p` and `720p`. Run `--help` for all download switches. When desktop rotation is enabled, Next and Previous use its active playlist. Linux desktop launchers supporting actions offer these shortcuts on right-click.

## Build

Use current stable Rust with Cargo. Linux builds need a system C toolchain and pkg-config. For cross-compilation, add the GNU Windows target and install MinGW-w64 including windres. The packaging script needs Bash, tar, sha256sum and dpkg-deb.

```sh
cargo test --release --locked
cargo run --release --locked
rustup target add x86_64-pc-windows-gnu
bash packaging/publish.sh
```

Packages land in `dist/`. The published builds use glibc 2.35. On newer hosts, set `BING_GLIBC_LIB` to the target library directory containing `libc.so` and `libm.so` when building for older Linux distributions. To regenerate the included icons from `assets/App.svg`, run `python3 packaging/render-icons.py` with PyGObject, librsvg and Pycairo installed. After dependency changes, fetch both targets and run `python3 packaging/notices.py`.

This project is independent of all photo providers. Photo rights belong to their respective owners. See [third-party notices](ThirdPartyNotices.txt) for bundled components. The standalone EXE can export those notices with `--licenses`.
