#!/usr/bin/env bash
# Build release packages from a Linux x86-64 host (with MinGW-w64 for Windows).
# Pass --linux-only to build only the Linux portable archive and Debian package.
set -euo pipefail
cd "$(dirname "$0")/.."
linux_only=false
if [[ "${1:-}" == "--linux-only" ]]; then
    linux_only=true
fi
build="$PWD/artifacts/desktop"
mkdir -p "$build/publish-win-x64" "$build/publish-linux-x64"
target="${CARGO_TARGET_DIR:-target}"
cargo test --locked --release
# Point BING_GLIBC_LIB at a target directory with libc.so and libm.so
# to target an older distribution from a newer Linux host.
linux_args=()
if [[ -n "${BING_GLIBC_LIB:-}" ]]; then
    linux_args+=(-L "native=$BING_GLIBC_LIB")
fi
if [[ ${#linux_args[@]} -gt 0 ]]; then
    cargo rustc --release --locked -- "${linux_args[@]}"
else
    cargo build --release --locked
fi
cp "$target/release/wallpapers" "$build/publish-linux-x64/Wallpapers"
if [[ "$linux_only" == true ]]; then
    bash packaging/package.sh "$build" --linux-only
else
    cargo build --locked --release --target x86_64-pc-windows-gnu
    cp "$target/x86_64-pc-windows-gnu/release/wallpapers.exe" "$build/publish-win-x64/Wallpapers.exe"
    bash packaging/package.sh "$build"
fi
