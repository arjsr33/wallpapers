# Troubleshooting

## Linux

### Applications menu opens an older version after installing the `.deb`
Linux desktop environments prioritize per-user `.desktop` launchers in `~/.local/share/applications/` over system launchers in `/usr/share/applications/`.

If you previously ran `install.sh` from a portable archive (for example version 2.1.0), remove the portable launcher while keeping all settings and photos intact:

```sh
bash install.sh --uninstall
```

You can also check **System** inside Wallpapers — version 2.3.0 automatically detects and warns when a per-user launcher overrides `/usr/bin/wallpapers`.

### Daily scheduling fails on Linux
Wallpapers uses `systemd-run --user` and `systemctl --user` for event-driven scheduling. Confirm your systemd user session is active:

```sh
systemctl --user status
```

If you see an error under **System**, re-save your settings in **Daily** once your user systemd session is running.

### Desktop wallpaper does not change
Supported Linux desktops: **GNOME**, **Ubuntu**, **Unity**, **KDE Plasma**, **Cinnamon**, **MATE**, and **XFCE**.
- **GNOME / Cinnamon / MATE:** requires `gsettings` (`libglib2.0-bin`).
- **KDE Plasma:** requires `plasma-apply-wallpaperimage` (single monitor) or `qdbus6`/`qdbus` (multi-monitor).
- **XFCE:** requires `xfconf-query` (`xfce4-desktop`).
- **Multiple displays on GNOME/Cinnamon/MATE:** Wayland sessions use the compositor’s logical output geometry. X11 and compositors without xdg-output need `xrandr --listmonitors` (`x11-xserver-utils`). If neither is available, turn off **Different photo on each display**.

### Folder picker dialog does not open on Linux
Install `zenity` or `kdialog`, or type/paste an absolute path directly into the folder text box.

### System tray icon does not appear on GNOME
GNOME removed built-in StatusNotifier/AppIndicator support. Install the **AppIndicator and KStatusNotifierItem Support** GNOME Shell extension, or leave **Keep tray icon running** unchecked (recommended for zero idle RAM).

## Windows

### Windows SmartScreen publisher warning
`Wallpapers.exe` is an independent open-source binary without a paid EV/OV Authenticode certificate. Always verify your download using `SHA256SUMS` and `SHA256SUMS.sigstore.json` as documented in [docs/verification.md](verification.md).

### Scheduled task stops working after moving `Wallpapers.exe`
If you move `Wallpapers.exe` to a new folder, open **Daily** and click **Save changes** once so both the login entry (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\BingWallpapersDaily`) and Task Scheduler task update to the new path.

## Providers & Downloads

### "4K UHD" is unavailable for some selected photos
Strict **4K UHD** requires at least `3840 × 2160` pixels and never upscales smaller photos. Click **Size** in Browse to see exactly which selected photos meet 4K and their native dimensions, or switch to **Best available** to save each source's highest native quality.

### Openverse rate limits (HTTP 429)
Anonymous Openverse API searches share an hourly quota. When limited, Wallpapers automatically records the `Retry-After` interval locally in `openverse-retry.json` and falls back to verified public-domain Wikimedia Commons reserve images until the quota resets.

### Checking logs
Background worker errors are written locally to:
- Linux: `~/.local/share/BingWallpapers/last-error.txt` and `schedule-error.txt`
- Windows: `%LOCALAPPDATA%\BingWallpapers\last-error.txt` and `schedule-error.txt`

## Connections and image sizes

- Set `HTTPS_PROXY` to an HTTP CONNECT proxy such as `http://localhost:8080`. The lookup order is `https_proxy`, `HTTPS_PROXY`, `all_proxy`, `ALL_PROXY`, `http_proxy`, `HTTP_PROXY`. The last two are ignored in a CGI environment. SOCKS and TLS connections to the proxy itself are unsupported. Requests to photo and update services still require HTTPS.
- `no_proxy` or `NO_PROXY` accepts comma-separated hostnames, domain suffixes, IP addresses, optional ports and `*`. List domains by name, without CIDR ranges. OS jobs use the environment of the scheduler, which may differ from your terminal.
- Some Library of Congress entries offer only a viewing copy. **Best available** can save that copy. **4K** skips a photo below 3840 × 2160.
