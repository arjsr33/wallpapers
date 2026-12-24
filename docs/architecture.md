# Architecture Overview

Wallpapers is distributed as a single standalone Rust binary that serves four roles depending on command-line arguments: interactive GUI picker (no arguments), one-shot CLI downloader, event-driven scheduled background worker (`--background` / `--wake` / `--job`), and optional system tray (`--tray`).

## Module Map

| Module | Responsibility |
| --- | --- |
| `src/main.rs` | Entry point, argument dispatch, CLI download workflow, `--version` / `--licenses`, and worker error logging. |
| `src/config.rs` | Profile paths (`BingWallpapers`), atomic JSON I/O (`tempfile` + `persist`), advisory file locking (`try_lock`/`lock`), `Preferences`, `Plan`, `Picks`, and schedule consent persistence. |
| `src/bing.rs` | Shared `ureq::Agent` builder, HTTPS-enforced `get_retry` with exponential backoff, Bing regional catalog & stream-filtered historical archive reader, resolution/size analysis (`SizeReport`), preview fetching/scaling, and verified atomic image writer (`Save`). |
| `src/providers.rs` | Channel registry (`channels!` macro), `Provider` metadata (including `is_editorial` / `selection_kind`), `Feeds` bitmask & CLI parsing, bounded 3-worker catalog aggregation, and NASA/Wikimedia/AAPOD2/Earth adapters. |
| `src/providers/collections.rs` | Wikipedia POTD, Open Art Archive, Openverse (serialized with rate-limit backoff), iNaturalist (English taxon names + per-run monthly cache), Library of Congress IIIF, The Met, and Cleveland Museum of Art adapters, plus 400-date ID caches (`picks-*.json`). |
| `src/library.rs` | Local folder scanner (`scan_opts` with optional depth-bounded subfolder support), filename-to-key mapping, `Ledger` download tracking, hardened opt-in expiration + read-only preview (`eligible_for_expiry`), playlist filtering/sorting, desktop `rotate()` with shuffle re-seeding, and manual `next_photo()`. |
| `src/worker.rs` | Scheduled job coordinator (`scheduled` / `run_once`), non-clobbering `job.lock` concurrency control, battery deferral, pause/resume, PID markers, and CLI/tray `--next` / `--previous` stepping. |
| `src/schedule.rs` | Pure local-timeline boundary calculation (`next_boundary` / `next`), unique wake-token generation, Linux transient `systemd-run` timers, and Windows least-privilege Task Scheduler XML generation. |
| `src/platform/` | Cross-platform desktop staging (`screen-<n>-a/b.jpg`), image decode limits (64 MP), OS adapters for Linux (`gsettings`, KDE `plasma-apply-wallpaperimage`/`qdbus`, XFCE `xfconf-query`, `xrandr`, `ksni` tray, `libc::statvfs`) and Windows (`SystemParametersInfoW`, `IDesktopWallpaper`, Win32 tray with RAII cleanup, `GetDiskFreeSpaceExW`). |
| `src/update.rs` | Stable GitHub Releases semver check, HTTPS download, size + GitHub SHA-256 + `SHA256SUMS` manifest cross-verification, and manual staging. |
| `src/ui/` | Modular software-rendered `egui` desktop UI: `mod.rs` (app loop, 4 MiB bounded compressed preview cache, single prioritized preview worker, async hero & local image decoding, shortcuts, popups), `widgets.rs` (Dark/Light themes & shared controls), `browse.rs` (List/Grid gallery), `library.rs` (search/sort/preview), `daily.rs` (schedule & cleanup preview), `system.rs` (memory, status, launcher conflict check). |

## Data Flow

```text
User / OS Timer
   │
   ├─► GUI Picker (src/ui/)
   │     ├─► providers::catalog() ──► bing.rs + providers/collections.rs (shared ureq::Agent)
   │     ├─► Sequential Preview Worker ──► 160x104 thumbs + 4 MiB compressed JPEG cache ──► single 960x540 hero
   │     └─► Save::run() ──► HTTPS + Content-Length + header/EOF verify ──► atomic persist
   │
   └─► Scheduled Worker (--background / --wake)
         ├─► schedule::guard() + try_lock("job.lock") (exits cleanly if already busy)
         ├─► Ledger::expire() (opt-in, hash + mtime + favorite + ownership verified)
         ├─► Ledger::sync() ──► providers::catalog() ──► Save::run()
         ├─► library::rotate() ──► platform::apply()
         └─► schedule::arm(next_local) ──► process exits (0 MiB idle RAM)
```

## Memory Architecture

The desktop UI uses `egui_software_backend` (CPU rendering, no GPU driver requirement). To keep settled RAM low across all 14 channels:
- Every sidebar item holds only a `160 × 104` RGBA thumbnail (~66 KiB).
- Only **one** large hero preview texture (`<= 960 × 540`, ~2 MiB) exists at a time.
- Compressed preview JPEG bytes are held in a 4 MiB FIFO/LRU cache so clicking between photos decodes the focused hero locally without re-downloading.
- A single sequential preview thread decodes the focused image first, preventing overlapping multi-megapixel decoder peaks.
- On GNU/Linux, `libc::malloc_trim(0)` returns freed decoder arenas to the OS after batches complete or when leaving the Library tab.
