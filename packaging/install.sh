#!/usr/bin/env bash
# Optional per-user desktop integration for the portable Linux package.
set -euo pipefail
cd "$(dirname "$0")"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
app="$data/wallpapers/Wallpapers"
launcher="$data/applications/io.github.arjsr33.Wallpapers.desktop"

install -Dm755 Wallpapers "$app"
install -Dm644 ThirdPartyNotices.txt "$data/wallpapers/ThirdPartyNotices.txt"
install -Dm644 share/io.github.arjsr33.Wallpapers.svg "$data/icons/hicolor/scalable/apps/io.github.arjsr33.Wallpapers.svg"
install -Dm644 share/io.github.arjsr33.Wallpapers.png "$data/icons/hicolor/256x256/apps/io.github.arjsr33.Wallpapers.png"
mkdir -p "$data/applications"
# Quote the executable so spaces in a user's home directory remain valid.
exec_path="${app//%/%%}"
exec_path="${exec_path//\\/\\\\\\\\}"
exec_path="${exec_path//\"/\\\\\"}"
exec_path="${exec_path//\$/\\\\\$}"
exec_path="${exec_path//\`/\\\\\`}"
while IFS= read -r line; do
    if [[ $line == Exec=/usr/bin/wallpapers* ]]; then
        printf 'Exec="%s"%s\n' "$exec_path" "${line#Exec=/usr/bin/wallpapers}"
    else
        printf '%s\n' "$line"
    fi
done < share/io.github.arjsr33.Wallpapers.desktop > "$launcher"
chmod 644 "$launcher"
# Retire only the old portable launcher's exact executable path.
legacy="$data/applications/bing-wallpapers.desktop"
if [[ -f "$legacy" && ! -L "$legacy" ]] &&
   grep -Fqx "Exec=\"$data/bing-wallpapers/BingWallpapers\"" "$legacy" &&
   grep -Fqx 'Name=Bing Wallpapers' "$legacy"; then
    rm -- "$legacy"
fi
if command -v update-desktop-database >/dev/null; then
    update-desktop-database "$data/applications" || true
fi
if command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache --ignore-theme-index --force --quiet "$data/icons/hicolor" || true
fi
printf 'Installed Wallpapers in the applications menu for %s.\n' "$USER"
