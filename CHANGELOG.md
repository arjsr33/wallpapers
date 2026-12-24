# Changelog

All notable changes to Wallpapers are documented in this file.

## [2.3.1] — 2026-12-25

- Reduced picker memory with direct software rendering, a 960 × 680 default window, smaller preview textures and a 512 KiB compressed cache. Supported JPEGs are downsampled while decoding. Saved photos keep their source dimensions.
- Serialized manual and scheduled desktop changes and guarded picker navigation during downloads.
- Added native Wayland output detection and fixed multi-monitor assignments across XFCE workspaces, disconnected Plasma desktops and detached Windows displays.
- Updated the Windows folder dialog and tray resource handling.
- Added environment proxy support with per-host exclusions and offline retry tests. Fixed missing Library of Congress photos using their available viewing copies and validated JPEGs with large metadata.

## [2.3.0] — 2026-12-24

### Memory & Performance
- Separated Browse sidebar thumbnails (`128 × 84`, up to 42 KiB each) from a single on-demand focused hero preview (`840 × 480`) backed by a bounded 1 MiB compressed preview cache and a single prioritized sequential preview worker.
- Shared a single `ureq::Agent` across the desktop app lifecycle to reuse TLS root stores and HTTP keep-alive connections.
- Resized the in-app header logo texture from `256 × 256` to `80 × 80` and released local Library preview textures when leaving the Library tab.
- Replaced synchronous Library preview decoding on the UI thread with an asynchronous cancellable worker.
- Stream-filtered large historical Bing archive JSON arrays during deserialization instead of buffering thousands of entries in RAM.
- Switched release compilation to `opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, and removed the `-C opt-level=1 -C lto=off` override in `packaging/publish.sh`, reducing binary and package sizes substantially.
- Removed the unused direct `libloading` Linux dependency from `Cargo.toml`.

- Coalesced repeated requests, guarded results by catalog, photo and selection, and moved cleanup inspection off the UI thread. Navigation stays locked while a download is ending.
- Added reduced-resolution JPEG decoding for large Library previews, bounded glibc arenas and HTTP connection reuse, and streamed ledger I/O. Folder rotation skips unrelated download records.
- Required the glibc 2.35 baseline in Linux packaging, embedded icons on Windows MSVC and GNU builds, and added isolated installer and scheduler tests.
- Tied the portable Linux uninstaller to the executable owning the login command and timer. An unsuccessful timer removal leaves the executable available for a retry.

### Wallpaper Providers & Bing
- Distinguished official provider daily picks (`Provider daily pick`) from date-based collection selections (`Wallpapers date pick`) across the UI and sidecar metadata.
- Fixed NASA APOD fallback parsing for interactive/rollover pages (`dynamicimage` assets mapped back to `/content/dam/` originals) and added bounded transient retries.
- Fixed Open Art Archive returning HTTP 404 for dates without a published work (now handled cleanly as no image rather than a hard error).
- Fixed English Wikipedia POTD skipping non-photo assets (such as `.svg` icons) when MediaWiki returns template images alphabetically.
- Improved Bing multi-region grouping to deterministically sort region labels and prefer English-locale titles and credits when multiple markets share the same photograph.
- Expanded Cleveland Museum of Art and The Met adapters to browse thousands of live open-access paintings deterministically with per-date ID caching (`picks-Cleveland.json`, `picks-Met.json`) and curated reserve fallbacks.
- Improved iNaturalist titles by requesting `locale=en` and preferring `taxon.preferred_common_name`, plus in-memory monthly query caching across multi-day syncs.
- Hardened Openverse subject filtering (word-boundary matching, expanded historical print/landmark exclusions), expanded city search terms, and serialized Openverse requests and retry-file writes across channels.

### File Safety, Scheduling & Desktop Integration
- Hardened `Ledger::expire()` so read-only or unreadable files cannot abort sync, disconnected folders never drop ownership records, favorites are checked by both filename key and provider photo key, and valid 64-character SHA-256 hashes + non-zero modification stamps are required.
- Added a read-only **Preview eligible files** check in the Daily tab alongside a visually distinct warning frame when automatic deletion is enabled.
- Fixed a duplicate-worker lock race where a second concurrent `--background` launch could clobber `next-wake.json` while an active job held `job.lock`.
- Guaranteed unique non-zero wake tokens in `schedule::arm()`, canceled superseded Linux transient timers unconditionally across clock jumps, and forwarded `DBUS_SESSION_BUS_ADDRESS` and `DESKTOP_SESSION` when present.
- Ensured `--disable` cleans up orphaned login autostart entries even when `daily.json` and `next-wake.json` are already absent.
- Improved Shuffle rotation fairness so wrapped cycles re-seed and phase transitions avoid immediately repeating the previous wallpaper; recovered automatically when the current wallpaper file is deleted externally.
- Added optional **Include subfolders** support (disabled by default, depth-bounded, skips hidden directories and symlinks) for Library browsing and folder rotation.
- Added native **XFCE** desktop wallpaper support via `xfconf-query`.
- Added `--uninstall` and system-package precedence warnings to `packaging/install.sh`, plus per-user vs `/usr/bin/wallpapers` launcher conflict detection in the System tab.
- Added Windows RAII tray cleanup (`DestroyWindow`, `UnregisterClassW`, `Shell_NotifyIconW(NIM_DELETE)`), `PostMessageW(WM_NULL)` popup dismissal, and free disk space checks before downloads.

### Security, Updates & UI/UX
- Enforced HTTPS before and after redirects across all API, preview, image, and update downloads (`bing::get_retry`), plus upfront `Content-Length` bounds and truncation checks.
- Cross-verified GitHub release asset digests against the release `SHA256SUMS` manifest when published alongside the asset.
- Split `src/ui.rs` into modular `src/ui/{mod,widgets,browse,library,daily,system}.rs`.
- Added Browse List/Grid toggle, keyboard shortcuts (`Up`/`Down`/`Left`/`Right`, `Space`, `F`, `R`, `Alt+Left`/`Alt+Right`, `Esc`), mixed-resolution 4K breakdown popup with one-click fallback to **Best available**, live download progress, catalog generation cancellation, Library search & sort, and Dark/Light theme switching.
- Added a least-privilege GitHub Actions CI workflow (`.github/workflows/ci.yml`) covering Linux and Windows builds and tests.
- Eliminated hardcoded version strings in CLI `--help`, HTTP User-Agent, and `packaging/notices.py`.

## [2.2.0] — 2026-12-22
- Added four daily wallpaper categories (Nature, Wildlife, Cities, Art) and seven additional sources (English Wikipedia POTD, Openverse, iNaturalist, Library of Congress, The Met, Cleveland Museum of Art, Open Art Archive).
- Added Sigstore Cosign release checksum signing workflow and verification documentation.

## [2.1.0] — 2026-12-21
- Renamed application to Wallpapers with five daily photo sources (Bing, NASA APOD, Wikimedia Commons, AAPOD2, NASA Earth Observatory) and event-driven OS scheduling.

## [2.0.0] — 2026-12-21
- Complete port from .NET/Avalonia to standalone Rust with software-rendered `egui` and lightweight scheduling.
