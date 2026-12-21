#!/usr/bin/env bash
# Build both packages from a Linux x86-64 host with GNU MinGW-w64 installed.
set -euo pipefail
cd "$(dirname "$0")/.."
build="$PWD/artifacts/desktop"
mkdir -p "$build/publish-win-x64" "$build/publish-linux-x64"
target="${CARGO_TARGET_DIR:-target}"
cargo test --locked --release
# Point BING_GLIBC_LIB at a target directory with libc.so and libm.so
# to target an older distribution from a newer Linux host.
linux_args=(-C opt-level=1 -C lto=off)
if [[ -n "${BING_GLIBC_LIB:-}" ]]; then
    linux_args+=(-L "native=$BING_GLIBC_LIB")
fi
cargo rustc --release --locked -- "${linux_args[@]}"
cp "$target/release/bing-wallpapers" "$build/publish-linux-x64/BingWallpapers"
CARGO_PROFILE_RELEASE_OPT_LEVEL=1 cargo build --locked --release --target x86_64-pc-windows-gnu
cp "$target/x86_64-pc-windows-gnu/release/bing-wallpapers.exe" "$build/publish-win-x64/BingWallpapers.exe"
bash packaging/package.sh "$build"
