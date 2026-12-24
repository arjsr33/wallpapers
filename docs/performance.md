# Memory and response time

## 2.3.1

The picker now renders directly into the window surface, avoiding the renderer’s intermediate canvas and cached primitives. The default window is 960 × 680. This trades more work on each repaint for less retained memory. Downloads keep their original dimensions.

To reproduce the single-source measurement, use a fresh profile with only Library of Congress enabled at 1× scaling. Set `WALLPAPERS_BENCH=1` and verify that the thumbnail succeeded. Compare `VmRSS` and `VmHWM` from `/proc/<pid>/status` and PSS from `smaps_rollup` at 15 seconds. Repeat across three launches and use the median. A failed or empty preview does not qualify. The 30 MiB goal concerns settled Linux picker RSS in this workload. The all-source gallery, high DPI, Windows working sets and peak memory are separate measurements.

The [first 2.3.1 Linux candidate](https://github.com/arjsr33/wallpapers/actions/runs/51681520757) measured 17.08, 17.84 and 17.89 MiB in three such trials with a loaded Chicago preview. A fresh set of 2.3.0 runs measured 34.37, 33.40 and 33.40 MiB. The candidate’s all-source gallery reached 22.21 MiB RSS after 45 seconds with 10 thumbnails. File-backed residency varies with host memory pressure. These samples apply to this machine and workload.

The Windows picker also asks the allocator to release free heap blocks when a batch finishes using [HeapOptimizeResources](https://learn.microsoft.com/en-us/windows/win32/api/heapapi/nf-heapapi-heapsetinformation). The scheduler keeps no Wallpapers process running between jobs when the picker and tray are closed.

## 2.3.0 release candidate comparison

On 24 December 2026 we compared published Linux 2.2.0 (`66b8ed2`), the first 2.3.0 audit build (`e6974b9`) and the [optimized Linux candidate](https://github.com/arjsr33/wallpapers/actions/runs/51586670590) (`0bd2cbe`). The measurements below predate a small change to cancellation messages and discarding off-screen scans. Other workloads can exceed these measurements.

| Workload, MiB | 2.2.0 | First audit build | Optimized candidate |
| --- | ---: | ---: | ---: |
| Between scheduled jobs with picker and tray closed | 0 | 0 | 0 |
| Disabled sign-in invocation, peak RSS | 6.92 | 8.64 | 6.16 |
| No work due, peak RSS | 7.89 | 9.47 | 7.12 |
| One Library of Congress download, Daily peak RSS | 11.80 | 11.29 | 9.28 |
| One source at 15 seconds, RSS | 42.90 | 40.23 | 34.93 |
| One source at 15 seconds, PSS | 36.22 | 33.56 | 28.26 |
| All sources at 45 seconds, RSS | 71.80 | 48.24 | 39.71 |
| All sources at 45 seconds, PSS | 65.05 | 41.60 | 30.23 |
| All sources, peak RSS | 80.04 | 51.38 | 43.03 |
| Rapid selection of six 3840 × 2160 baseline JPEGs, peak RSS | Unmeasured | 88.05 | 35.05 |

RSS counts every resident page, including shared libraries. PSS divides the cost of shared pages between processes, so another program using the same pages can lower PSS. The 2.3.0 build exceeded the 30 MiB single-source RSS target. There is no Wallpapers process between scheduled jobs with the picker and optional tray closed. System scheduler and desktop memory are outside this measurement.

## Method

- Ubuntu 26.04.1 x86-64 host. The portable 2.3.0 distribution is built on Ubuntu 22.04. Each run uses a fresh profile.
- For the picker, run a headless GNOME Wayland session with a 1440 × 1000 virtual monitor and the default window size. Sample `VmRSS` and `VmHWM` from `/proc/PID/status` and `Pss` from `/proc/PID/smaps_rollup`. Divide KiB by 1,024. The Library selection test uses Xvfb with a 1100 × 800 display and six synthetic baseline JPEGs.
- For the worker, measure peak RSS using GNU time and a fresh Library of Congress Daily plan. Inert scheduling commands keep the benchmark isolated. Separate CI jobs exercise actual OS alarms.
- To see preview timings, launch with `WALLPAPERS_BENCH=1` and capture stderr. In the optimized candidate, the complete catalog arrived at 4.26 seconds, the focused preview reached the UI at 4.65 seconds, and all 14 thumbnails arrived by 10.93 seconds. Older builds have no preview instrumentation. Live providers can return different images and take different amounts of time.
- Interleave three live runs per build with `--providers all --date 2026-12-22 --quality highest --dry-run`. Every run reported 14 photos from 26 of 28 feeds. Median times were 3.14, 3.48 and 3.38 seconds respectively. These runs measure listing latency only. They do not establish that every provider offers an image on every date.

## Changes affecting memory

2.2.0 used two preview workers and up to four non-Bing workers, plus Bing batches. Version 2.3.0 uses sequential thumbnails, at most three non-Bing workers and separate Bing batches. A bounded cache and one focused texture replace a collection of full previews. The Library downsamples supported JPEGs during decode. Other image formats and multi-display composition can still need large temporary buffers. See [architecture](architecture.md) for the limits and scheduling model.
