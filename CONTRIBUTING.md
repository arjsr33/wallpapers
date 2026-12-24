# Contributing to Wallpapers

Thank you for your interest in contributing to Wallpapers. The project prioritizes simplicity, low memory usage, strict user consent, file safety, and long-term maintainability.

## Core Design Principles

1. **Lightweight & standalone:** Pure Rust binary with no external language runtimes (`.NET`, Electron, Node.js, Python) required by end users.
2. **Zero idle resident processes by default:** Daily automation must remain disabled by default and rely on native OS schedulers (Windows Task Scheduler / Linux `systemd-run` user timers) rather than background sleep loops.
3. **File safety first:** Automatic deletion is opt-in and must never touch personal photos, manual downloads, edited files, symlinks, or favorites.
4. **Provider compliance:** Only integrate photo providers whose public terms explicitly permit desktop wallpaper downloading without requiring user API keys. Always preserve photographer credits and source links.
5. **Backward compatibility:** Preserve existing profile paths (`BingWallpapers`), configuration fields, favorites, exclusions, and download ledgers across upgrades.

## Development Setup

### Prerequisites
- Stable Rust toolchain (Rust 2024 edition) with `rustfmt` and `clippy`.
- On Linux: system C compiler, `pkg-config`, `dpkg-deb`, `tar`, `sha256sum`.
- For cross-compiling Windows binaries from Linux: `rustup target add x86_64-pc-windows-gnu` and `mingw-w64` (`x86_64-w64-mingw32-gcc` and `x86_64-w64-mingw32-windres`).
- For regenerating icons from `assets/App.svg`: Python 3 with PyGObject, `librsvg`, and Pycairo.

### Verification Before Opening a Pull Request

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --release --locked
```

Always test background scheduling, file cleanup, and upgrades in **isolated temporary directories** with `XDG_DATA_HOME` / `XDG_CONFIG_HOME` overrides. Never run destructive tests against a real wallpaper folder or live OS schedule.

### Dependency & Notice Hygiene

Avoid adding new dependencies unless they provide a clear, measurable engineering benefit. After any dependency change:

```sh
cargo fetch --locked --target x86_64-unknown-linux-gnu
cargo fetch --locked --target x86_64-pc-windows-gnu
python3 packaging/notices.py
```

Ensure `ThirdPartyNotices.txt` and `Cargo.lock` are committed cleanly alongside your change.
