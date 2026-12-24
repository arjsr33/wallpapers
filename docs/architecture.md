# Architecture Overview

Wallpapers is distributed as a single standalone Rust binary that serves four roles depending on command-line arguments: interactive GUI picker (no arguments), one-shot CLI downloader, event-driven scheduled background worker (`--background` / `--wake` / `--job`), and optional system tray (`--tray`).

## Module Map

| Module | Responsibility |
| --- | --- |
| `src/main.rs` | Entry point, argument dispatch, CLI download workflow, `--version` / `--licenses`, and worker error logging. |
| `src/config.rs` | Profile paths (`BingWallpapers`), atomic JSON I/O (`tempfile` + `persist`), advisory file locking (`try_lock`/`lock`), `Preferences`, `Plan`, `Picks`, and schedule consent persistence. |
| `src/net.rs` | Shared HTTP connection pools, environment proxy selection, direct exclusions and HTTPS validation for each redirect. |
| `src/imaging.rs` | JPEG downsampling for fitting previews and filling display rectangles. |
| `src/bing.rs` | HTTPS-enforced `get_retry` with exponential backoff, Bing regional catalog & stream-filtered historical archive reader, resolution/size analysis (`SizeReport`), preview fetching/scaling, and verified atomic image writer (`Save`). |
| `src/providers.rs` | Channel registry (`channels!` macro), `Provider` metadata (including `is_editorial` / `selection_kind`), `Feeds` bitmask & CLI parsing, bounded 3-worker catalog aggregation, and NASA/Wikimedia/AAPOD2/Earth adapters. |
| `src/providers/collections.rs` | Wikipedia POTD, Open Art Archive, Openverse (serialized with rate-limit backoff), iNaturalist (English taxon names + per-run monthly cache), Library of Congress IIIF, The Met, and Cleveland Museum of Art adapters, plus 400-date ID caches (`picks-*.json`). |
| `src/library.rs` | Local folder scanner (`scan_opts` with optional depth-bounded subfolder support), filename-to-key mapping, `Ledger` download tracking, hardened opt-in expiration + read-only preview (`eligible_for_expiry`), playlist filtering/sorting, desktop `rotate()` with shuffle re-seeding, and manual `next_photo()`. |
| `src/worker.rs` | Scheduled job coordinator (`scheduled` / `run_once`), non-clobbering `job.lock` concurrency control, battery deferral, pause/resume, PID markers, and CLI/tray `--next` / `--previous` stepping. |
| `src/schedule.rs` | Pure local-timeline boundary calculation (`next_boundary` / `next`), unique wake-token generation, Linux transient `systemd-run` timers, and Windows least-privilege Task Scheduler XML generation. |
| `src/platform/` | Cross-platform desktop staging (`screen-<n>-a/b.jpg`), image decode limits (64 MP), OS adapters for Linux (`gsettings`, KDE `plasma-apply-wallpaperimage`/`qdbus`, XFCE `xfconf-query`, Wayland xdg-output with `xrandr` fallback, `ksni` tray, `libc::statvfs`) and Windows (`SystemParametersInfoW`, `IDesktopWallpaper`, `IFileOpenDialog`, Win32 tray with RAII cleanup, `GetDiskFreeSpaceExW`). |
| `src/update.rs` | Stable GitHub Releases semver check, HTTPS download, size + GitHub SHA-256 + `SHA256SUMS` manifest cross-verification, and manual staging. |
| `src/ui/` | Modular software-rendered `egui` desktop UI: `jobs.rs` (one active and one pending request per operation), `mod.rs` (app loop, 512 KiB bounded compressed preview cache, single prioritized preview worker, async hero & local image decoding, shortcuts, popups), `widgets.rs` (Dark/Light themes & shared controls), `browse.rs` (List/Grid gallery), `library.rs` (search/sort/preview), `daily.rs` (schedule & cleanup preview), `system.rs` (memory, status, launcher conflict check). |

## Data Flow

```text
User / OS Timer
   │
   ├─► GUI Picker (src/ui/)
   │     ├─► providers::catalog() ──► bing.rs + providers/collections.rs (shared ureq::Agent)
   │     ├─► Sequential Preview Worker ──► 112x74 thumbs + 512 KiB compressed JPEG cache ──► single 704x400 hero
   │     └─► Save::run() ──► HTTPS + Content-Length + header/EOF verify ──► atomic persist
   │
   └─► Scheduled Worker (--background / --wake)
         ├─► job.lock then schedule::guard() to validate the ticket
         ├─► Ledger::expire() (opt-in, hash + mtime + favorite + ownership verified)
         ├─► Ledger::sync() ──► providers::catalog() ──► Save::run()
         ├─► library::rotate() ──► platform::apply()
         └─► schedule::arm(next_local) ──► process exits (0 MiB idle RAM)
```

## Memory Architecture

The picker uses `egui_software_backend` for CPU rendering. Application windows, drawing buffers and the operating system also consume memory.

- Each sidebar item keeps a thumbnail of at most 112 × 74 pixels. The focused image uses one texture of at most 704 × 400 pixels.
- The compressed preview cache shares up to 512 KiB of image bytes with the detail decoder. An evicted entry can require another fetch.
- A sequential thumbnail worker loads the focused photo first. The catalog, thumbnails, focused photo, local preview and cleanup inspection each have their own transient worker with one replaceable pending request. An in-flight network call or decode may finish after a selection changes. A stale result cannot replace the current photo.
- Compatible baseline JPEGs use a smaller inverse DCT for Browse and Library previews and, when both axes allow, Linux spans. Other formats use the standard decoder with the existing pixel limit. Downloads keep their original resolution.
- The cleanup preview counts bytes and files without collecting a second list of paths. It can stop between hash blocks. Deletion rechecks ownership, favorites, timestamps and the file digest.
- On Windows, the picker asks the process heaps to release unused blocks after a batch finishes.
- On glibc, the app limits allocator arenas to two, uses 128 KiB mapping and trimming thresholds, and asks glibc to release unused pages after GUI work.
- A folder-only rotation skips loading the Daily ledger. A sync reads and writes JSON through buffers, so a large download history does not require an extra serialized copy.

## Desktop coordination

Manual changes and scheduled jobs acquire `job.lock` before selecting and staging images. The worker holds it through the status write and alarm registration. If the lock is busy, a manual request returns an error and an OS wake waits without owning the schedule lock. The wake then checks that its ticket still applies. A background job rechecks the saved plan after network work.

The picker draws directly into its display surface at a default size of 960 × 680. This saves the intermediate canvas and raster cache. It can cost more CPU during redraws. High DPI, larger windows, gallery contents and desktop composition affect memory use.
