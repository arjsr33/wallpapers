# Performance & Memory Benchmarks

All measurements below compare the published **Wallpapers 2.2.0** Linux x86-64 executable against **Wallpapers 2.3.0** built on the same machine under identical isolated workloads.

## Test Environment

- **OS:** Ubuntu 26.04.1 LTS (`x86_64`), glibc 2.43
- **Compiler:** `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1`
- **Release profile (2.3.0):** `opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`
- **GUI Display Server:** Isolated headless `gnome-shell --headless --no-x11 --virtual-monitor 1440x1000` (Wayland)
- **Measurement tools:** GNU `/usr/bin/time -f '%M %e'` for CLI/worker peak RSS; `/proc/<pid>/status` (`VmRSS`, `VmHWM`, `RssAnon`, `RssFile`, `RssShmem`), `/proc/<pid>/smaps_rollup` (`Pss`, `Private_Clean+Private_Dirty`, `Shared_Clean+Shared_Dirty`), and `/proc/<pid>/stat` (`utime + stime`) for GUI workloads. All MiB figures use 1,024 KiB per MiB.

## Summary Comparison (2.2.0 vs 2.3.0)

| Metric | Wallpapers 2.2.0 | Wallpapers 2.3.0 | Improvement |
| --- | --- | --- | --- |
| Idle background RAM (picker & tray closed) | 0.0 MiB (0 processes) | 0.0 MiB (0 processes) | Preserved |
| Daily off (`--background`, peak RSS) | 6.96 MiB (7,132 KiB) | 6.04 MiB (6,184 KiB) | -13.3% |
| No work due (`--background`, peak RSS) | 7.90 MiB (8,092 KiB) | 7.11 MiB (7,280 KiB) | -10.0% |
| Daily sync, 1 photo (`--job`, peak RSS) | 11.53 MiB (11,808 KiB) | 9.43 MiB (9,656 KiB) | -18.2% (<10 MiB goal met) |
| 4K+ single download (`loc` 4725×6021, peak RSS) | 10.98 MiB (11,244 KiB) | 9.05 MiB (9,268 KiB) | -17.6% |
| All providers listing (`--providers all --dry-run`, peak RSS) | 16.94 MiB (17,348 KiB) | 13.36 MiB (13,680 KiB) | -21.1% |
| Historical Bing 13-market archive (peak RSS) | 13.59 MiB (13,916 KiB) | 8.96 MiB (9,176 KiB) | -34.1% |
| Wallpaper rotation (2-file folder, peak RSS) | 9.90 MiB (10,140 KiB) | 8.36 MiB (8,556 KiB) | -15.6% |
| Wallpaper rotation (2,000-file folder, peak RSS / time) | 10.36 MiB / 0.09 s | 8.61 MiB / 0.05 s | -16.9% RAM / -44% time |
| Picker, 1 source (`loc`, 15s settled RSS / Peak RSS) | 42.25 / 43.81 MiB | 35.84 / 36.50 MiB | -15.2% / -16.7% |
| Picker, 1 source (`loc`, 15s PSS / Private) | 35.48 / 31.91 MiB | 26.44 / 20.26 MiB | -25.5% / -36.5% |
| Picker, all 14 sources (45s settled RSS / Peak RSS) | 70.79 / 76.99 MiB | 46.11 / 47.46 MiB | -34.9% / -38.4% |
| Picker, all 14 sources (45s settled PSS / Private) | 63.99 / 60.42 MiB | 36.63 / 30.41 MiB | -42.8% / -49.7% |
| Picker, all 14 sources (45s settled `RssAnon`) | 47.33 MiB (48,464 KiB) | 26.88 MiB (27,520 KiB) | -43.2% |
| Picker CPU time to load all 14 sources (0–45s) | 1.77 s | 0.71 s | -59.9% |
| Picker idle CPU usage (30–45s after settling) | 0.00% | 0.00% | Preserved |
| CLI startup (`--version`) | ~50 ms | 50.8 ms | Equivalent |
| Linux executable size (uncompressed) | 22.93 MiB (24,046,032 B) | 13.11 MiB (13,748,800 B) | -42.8% |
| Portable Linux archive (`.tar.gz`) | 7.99 MiB (8,374,612 B) | 5.64 MiB (5,915,975 B) | -29.4% |
| Debian package (`.deb`) | 8.52 MiB (8,934,164 B) | 5.94 MiB (6,231,366 B) | -30.3% |
| Windows `Wallpapers.exe` size & native RAM | 21.68 MiB (22,736,896 B) / Untested | Untested (requires MinGW or native Windows runner) | — |

## Understanding the Memory Breakdown

Linux `VmRSS` includes shared OS libraries (`RssFile`, ~12.3 MiB) and Wayland shared framebuffer mappings (`RssShmem`, ~6.9 MiB). Looking at the private application footprint on the full 14-channel gallery:
- **Private memory (`Private_Clean + Private_Dirty`)** dropped from **60.42 MiB** to **30.41 MiB** (-49.7%).
- **PSS (Proportional Set Size)** dropped from **63.99 MiB** to **36.63 MiB** (-42.8%, below the 40 MiB full-gallery target).
- **Single-source PSS** dropped from **35.48 MiB** to **26.44 MiB** (-25.5%, below the 30 MiB minimal-picker target).
- **Daily single-photo background sync peak RSS** dropped from **11.53 MiB** to **9.43 MiB** (-18.2%, below the 10 MiB background target).

## Why the Optimizations Worked

1. **Separated thumbnails from the hero preview (`src/ui/mod.rs`):** Version 2.2.0 decoded and kept up to 14 simultaneous `1000 × 565` RGBA textures (~2.26 MiB each = ~31 MiB) in RAM even though 13 were only drawn at `78 × 50`. Version 2.3.0 keeps `160 × 104` thumbnails (~66 KiB each), **one** focused `960 × 540` hero texture (~2 MiB), and a 4 MiB bounded compressed-JPEG cache.
2. **Single sequential preview decoder:** Eliminated the ~6 MiB dual-decoder transient spike while prioritizing the focused hero image first.
3. **Shared `ureq::Agent`:** Reuses one `rustls::ClientConfig` root certificate store and HTTP keep-alive connection pool across catalog, probe, preview, and download operations.
4. **Stream-filtered historical Bing archive (`src/bing.rs`):** Filters entries during JSON array deserialization instead of buffering thousands of historical records, cutting 13-market historical peak RSS by 34.1%.
5. **Release profile tuning (`Cargo.toml`, `packaging/publish.sh`):** Enabled `opt-level = "s"`, `lto = "thin"`, and `codegen-units = 1` instead of `-C opt-level=1 -C lto=off`, reducing executable size by 42.8% and cutting cold mapped code/page footprint.

## Remaining Untested Environments

- Native Windows 10/11 x64 working set, Task Scheduler wake/resume, multi-monitor `IDesktopWallpaper`, and `Wallpapers.exe` binary size (build host lacked `mingw-w64` and native Windows).
- Real systemd user timer firing across suspend/resume and login/logout on live Linux desktop sessions (tested via isolated stubs in `tests/scheduler.rs`).
- Multi-display mixed-DPI scaling under live X11 and Wayland compositors.
