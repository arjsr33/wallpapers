#!/usr/bin/env bash
# Run the packaged installer against isolated profiles and inert timer commands.
set -euo pipefail
cd "$1"
sandbox=$(mktemp -d)
trap 'rm -rf -- "$sandbox"' EXIT
export HOME="$sandbox" XDG_DATA_HOME="$sandbox/data 10%" XDG_CONFIG_HOME="$sandbox/config"
export PATH="$sandbox:$PATH" USER=wallpapers-test
app="$XDG_DATA_HOME/wallpapers/Wallpapers"
launcher="$XDG_DATA_HOME/applications/io.github.arjsr33.Wallpapers.desktop"
icon="$XDG_DATA_HOME/icons/hicolor/256x256/apps/io.github.arjsr33.Wallpapers.png"
login="$XDG_CONFIG_HOME/autostart/bing-wallpapers-daily.desktop"
state="$XDG_DATA_HOME/BingWallpapers"
plan="$state/daily.json"
ticket="$state/next-wake.json"
mkdir -p "$state" "$(dirname "$login")"
cat >"$sandbox/systemctl" <<'MOCK'
#!/bin/sh
echo "$*" >> "$HOME/calls"
test ! -f "$HOME/fail"
MOCK
chmod +x "$sandbox/systemctl"
echo keep > "$state/preferences.json"
echo keep > "$HOME/photo.jpg"
entry() {
    printf 'Exec="%s" --background\n' "$1" > "$login"
    echo '{}' > "$plan"
}
bash install.sh
[[ -x "$app" && -s "$icon" && -s "$launcher" ]]
entry "/usr/bin/wallpapers"
echo '{"at":123,"token":40,"executable":"/usr/bin/wallpapers"}' > "$ticket"
echo 'Exec="/usr/bin/wallpapers"' > "$launcher"
echo unrelated > "$icon"
bash install.sh --uninstall
[[ -s "$login" && -s "$plan" && -s "$ticket" && ! -e "$app" ]]
grep -q unrelated "$icon"
grep -q /usr/bin "$launcher"
test ! -e "$sandbox/calls"

bash install.sh
entry "$(sed -n 's/^Exec="\(.*\)"$/\1/p' "$launcher" | head -1)"
# An older registration lacks the explicit executable field.
echo '{"at":123,"token":41}' > "$ticket"
touch "$sandbox/fail"
if bash install.sh --uninstall; then exit 1; fi
[[ -s "$ticket" && -s "$login" && -x "$app" ]]
rm "$sandbox/fail"
bash install.sh --uninstall
grep -Fxq -- '--user stop wallpapers-41.timer' "$sandbox/calls"
for path in "$ticket" "$login" "$plan" "$app" "$launcher" "$icon"; do
    test ! -e "$path"
done
bash install.sh
printf '{"at":123,"token":42,"executable":"%s"}\n' "$app" > "$ticket"
echo '{}' > "$plan"
bash install.sh --uninstall
grep -Fxq -- '--user stop wallpapers-42.timer' "$sandbox/calls"
[[ ! -e "$ticket" && ! -e "$plan" && ! -e "$app" ]]
grep -Fxq keep "$state/preferences.json"
grep -Fxq keep "$HOME/photo.jpg"
echo "Portable installation, isolated removal, cancellation retry and preservation passed."
