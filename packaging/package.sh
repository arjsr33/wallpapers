#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
build="${1:?Supply the directory containing the publish folders}"
linux_only=false
if [[ "${2:-}" == "--linux-only" ]]; then
    linux_only=true
fi
version="$(awk -F'"' '/^version = /{print $2; exit}' Cargo.toml)"
test -n "$version"
glibc=2.35
check_abi() {
    local required
    required="$(LC_ALL=C readelf -W --version-info "$1" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -n1)"
    echo "$1 requires $required"
    dpkg --compare-versions "${required#GLIBC_}" le "$glibc" || {
        echo "Build on Ubuntu 22.04 or with a glibc $glibc sysroot." >&2
        exit 1
    }
}
check_abi "$build/publish-linux-x64/Wallpapers"
out_dir="${WALLPAPERS_DIST_DIR:-dist}"
mkdir -p "$out_dir"
if [[ "$linux_only" == false ]]; then
    cp "$build/publish-win-x64/Wallpapers.exe" "$out_dir/Wallpapers.exe"
fi
portable="Wallpapers-linux-x64.tar.gz"

# Stage on a Unix filesystem so that package permissions also work from NTFS checkouts.
stage="$(mktemp -d)"
trap 'rm -r -- "$stage"' EXIT
folder="Wallpapers-linux-x64"
mkdir -p "$stage/$folder/share"
install -m755 "$build/publish-linux-x64/Wallpapers" packaging/install.sh "$stage/$folder/"
install -m644 ThirdPartyNotices.txt "$stage/$folder/"
install -m644 packaging/io.github.arjsr33.Wallpapers.desktop "$stage/$folder/share/"
for ext in png svg; do
    install -m644 "assets/App.$ext" "$stage/$folder/share/io.github.arjsr33.Wallpapers.$ext"
done
tar --owner=0 --group=0 -C "$stage" -czf "$out_dir/$portable" "$folder"

pkg="$stage/deb"
mkdir "$pkg"
chmod 755 "$pkg"
install -Dm755 "$build/publish-linux-x64/Wallpapers" "$pkg/usr/bin/wallpapers"
install -Dm644 packaging/io.github.arjsr33.Wallpapers.desktop "$pkg/usr/share/applications/io.github.arjsr33.Wallpapers.desktop"
install -Dm644 assets/App.png "$pkg/usr/share/icons/hicolor/256x256/apps/io.github.arjsr33.Wallpapers.png"
install -Dm644 assets/App.svg "$pkg/usr/share/icons/hicolor/scalable/apps/io.github.arjsr33.Wallpapers.svg"
install -Dm644 ThirdPartyNotices.txt "$pkg/usr/share/doc/wallpapers/copyright"
mkdir -m755 "$pkg/DEBIAN"
cat > "$pkg/DEBIAN/control" <<EOF
Package: wallpapers
Replaces: bing-wallpapers
Conflicts: bing-wallpapers
Version: $version
Section: graphics
Priority: optional
Architecture: amd64
Maintainer: Wallpapers <164520688+arjsr33@users.noreply.github.com>
Homepage: https://github.com/arjsr33/wallpapers
Depends: libc6 (>= $glibc), libgcc-s1, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libxcursor1, libxrandr2, libxi6, xdg-utils
Recommends: systemd, zenity | kdialog, x11-xserver-utils, libwayland-client0, libglib2.0-bin
Description: Browse and download daily photos from multiple sources
 Select a day, browse landscapes, wildlife, cities, art and astronomy,
 and save wallpapers in 4K or other available sizes.
EOF
deb="wallpapers_${version}_amd64.deb"
dpkg-deb --build --root-owner-group -Zgzip -z3 "$pkg" "$out_dir/$deb"
mkdir "$stage/check"
tar -C "$stage/check" -xzf "$out_dir/$portable"
dpkg-deb -x "$out_dir/$deb" "$stage/check"
for exe in "$stage/check/$folder/Wallpapers" "$stage/check/usr/bin/wallpapers"; do
    cmp "$build/publish-linux-x64/Wallpapers" "$exe"
    check_abi "$exe"
    [[ "$("$exe" --version)" == "$version" ]]
done
if [[ "$linux_only" == false ]]; then
    (cd "$out_dir" && sha256sum Wallpapers.exe "$portable" "$deb" > SHA256SUMS)
else
    (cd "$out_dir" && sha256sum "$portable" "$deb" > SHA256SUMS)
fi
