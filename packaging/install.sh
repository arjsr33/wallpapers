#!/usr/bin/env bash
# Optional per-user desktop integration for the portable Linux package.
set -euo pipefail
cd "$(dirname "$0")"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
app="$data/bing-wallpapers/BingWallpapers"
launcher="$data/applications/bing-wallpapers.desktop"

install -Dm755 BingWallpapers "$app"
install -Dm644 ThirdPartyNotices.txt "$data/bing-wallpapers/ThirdPartyNotices.txt"
install -Dm644 share/bing-wallpapers.svg "$data/icons/hicolor/scalable/apps/bing-wallpapers.svg"
install -Dm644 share/bing-wallpapers.png "$data/icons/hicolor/256x256/apps/bing-wallpapers.png"
mkdir -p "$data/applications"
# Quote the executable so spaces in a user's home directory remain valid.
exec_path="${app//%/%%}"
exec_path="${exec_path//\\/\\\\\\\\}"
exec_path="${exec_path//\"/\\\\\"}"
exec_path="${exec_path//\$/\\\\\$}"
exec_path="${exec_path//\`/\\\\\`}"
while IFS= read -r line; do
    if [[ $line == Exec=/usr/bin/bing-wallpapers* ]]; then
        printf 'Exec="%s"%s\n' "$exec_path" "${line#Exec=/usr/bin/bing-wallpapers}"
    elif [[ $line == StartupWMClass=* ]]; then
        # On X11 winit uses the executable basename for WM_CLASS.
        printf 'StartupWMClass=BingWallpapers\n'
    else
        printf '%s\n' "$line"
    fi
done < share/bing-wallpapers.desktop > "$launcher"
chmod 644 "$launcher"
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$data/applications" || true
fi
if command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache --ignore-theme-index --force --quiet "$data/icons/hicolor" || true
fi
printf 'Installed Bing Wallpapers in the applications menu for %s.\n' "$USER"
