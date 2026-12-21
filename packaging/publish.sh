#!/usr/bin/env bash
# Run on Linux with the .NET 10 SDK, tar and dpkg-deb.
set -euo pipefail
cd "$(dirname "$0")/.."
build="$PWD/artifacts/desktop"
mkdir -p dist

for rid in win-x64 linux-x64; do
    dotnet publish BingWallpaper.Desktop -c Release -r "$rid" --self-contained true \
        -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true \
        -p:EnableCompressionInSingleFile=true -p:DebugType=None \
        --artifacts-path "$build/$rid" -o "$build/publish-$rid"
done
bash packaging/package.sh "$build"
