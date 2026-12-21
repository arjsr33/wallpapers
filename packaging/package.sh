#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
build="${1:?Supply the directory containing the two publish folders}"
version="$(awk -F'"' '/^version = /{print $2; exit}' Cargo.toml)"
test -n "$version"
mkdir -p dist
cp "$build/publish-win-x64/BingWallpapers.exe" dist/BingWallpapers.exe
portable="BingWallpapers-linux-x64.tar.gz"

# Stage on a Unix filesystem so that package permissions also work from NTFS checkouts.
stage="$(mktemp -d)"
trap 'rm -r -- "$stage"' EXIT
folder="BingWallpapers-linux-x64"
mkdir -p "$stage/$folder/share"
install -m755 "$build/publish-linux-x64/BingWallpapers" packaging/install.sh "$stage/$folder/"
install -m644 ThirdPartyNotices.txt "$stage/$folder/"
install -m644 packaging/bing-wallpapers.desktop "$stage/$folder/share/"
for ext in png svg; do
    install -m644 "assets/App.$ext" "$stage/$folder/share/bing-wallpapers.$ext"
done
tar --owner=0 --group=0 -C "$stage" -czf "dist/$portable" "$folder"

pkg="$stage/deb"
mkdir "$pkg"
chmod 755 "$pkg"
install -Dm755 "$build/publish-linux-x64/BingWallpapers" "$pkg/usr/bin/bing-wallpapers"
install -Dm644 packaging/bing-wallpapers.desktop "$pkg/usr/share/applications/bing-wallpapers.desktop"
install -Dm644 assets/App.png "$pkg/usr/share/icons/hicolor/256x256/apps/bing-wallpapers.png"
install -Dm644 assets/App.svg "$pkg/usr/share/icons/hicolor/scalable/apps/bing-wallpapers.svg"
install -Dm644 ThirdPartyNotices.txt "$pkg/usr/share/doc/bing-wallpapers/copyright"
mkdir -m755 "$pkg/DEBIAN"
cat > "$pkg/DEBIAN/control" <<EOF
Package: bing-wallpapers
Version: $version
Section: graphics
Priority: optional
Architecture: amd64
Maintainer: Bing Wallpapers <164520688+arjsr33@users.noreply.github.com>
Homepage: https://github.com/arjsr33/bing-wallpapers
Depends: libc6 (>= 2.35), libgcc-s1, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libxcursor1, libxrandr2, libxi6, xdg-utils
Recommends: zenity | kdialog, x11-xserver-utils, libwayland-client0, libglib2.0-bin
Description: Browse and download daily Bing homepage wallpapers
 Select a day, review regional photos and save selected wallpapers in 4K or other available sizes.
EOF
deb="bing-wallpapers_${version}_amd64.deb"
dpkg-deb --build --root-owner-group -Zgzip -z3 "$pkg" "dist/$deb"
(cd dist && sha256sum BingWallpapers.exe "$portable" "$deb" > SHA256SUMS)
