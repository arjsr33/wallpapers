use super::*;
use anyhow::{Context, bail};
use std::{ffi::CString, os::unix::ffi::OsStrExt, sync::OnceLock};

fn autostart_file() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|f| f.is_absolute())
        .unwrap_or_else(|| home().join(".config"))
        .join("autostart/bing-wallpapers-daily.desktop")
}
pub fn autostart_exists() -> bool {
    autostart_file().exists()
}
pub fn detach_portable(path: &Path) -> Result<()> {
    use crate::schedule;
    ensure!(path.is_absolute(), "Expected absolute installation path");
    let login = autostart_file();
    let ticket = root().join("next-wake.json");
    if !login.try_exists()? && !ticket.try_exists()? {
        return Ok(());
    }
    let _guard = schedule::guard()?;
    // current_exe resolves parent symlinks, including a symlinked data directory.
    let target = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let expected = format!(
        "Exec=\"{}\" --background",
        escape_desktop_exec(&target.to_string_lossy())
    );
    let owns_login = login.try_exists()?
        && fs::symlink_metadata(&login)?.is_file()
        && fs::read_to_string(&login)?
            .lines()
            .find(|l| l.starts_with("Exec="))
            == Some(expected.as_str());
    let has_timer = ticket.try_exists()?;
    let owns_timer = has_timer
        && read::<schedule::Registration>(&ticket)?
            .executable
            .map_or(owns_login, |owner| owner == target);
    // Keep both ownership markers for a retry if systemd is unavailable.
    if owns_timer {
        schedule::clear()?;
    }
    if owns_login {
        autostart(false)?;
    }
    if (owns_login || owns_timer) && !login.try_exists()? && !ticket.try_exists()? {
        for name in ["daily.json", "paused"] {
            let file = root().join(name);
            if file.try_exists()? {
                fs::remove_file(file)?;
            }
        }
    }
    Ok(())
}
pub(crate) fn escape_desktop_exec(exe: &str) -> String {
    // Freedesktop Desktop Entry spec requires two levels of unescaping:
    // string-value unescaping (\ -> \\) and quoted-argument unescaping (", $, `, \).
    exe.replace('%', "%%")
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('`', "\\`")
        .replace('\\', "\\\\")
}
pub fn autostart(on: bool) -> Result<()> {
    let file = autostart_file();
    if !on {
        if file.exists() {
            fs::remove_file(file)?;
        }
        return Ok(());
    }
    let exe = env::current_exe()?.display().to_string();
    ensure!(!exe.contains(['\n', '\r']), "Invalid executable path");
    let exe = escape_desktop_exec(&exe);
    write(
        &file,
        format!(
            "[Desktop Entry]\nType=Application\nName=Wallpapers daily downloads\nExec=\"{exe}\" --background\nIcon=io.github.arjsr33.Wallpapers\nTerminal=false\n"
        )
        .as_bytes(),
    )
}
pub fn free_space(path: &Path) -> Option<u64> {
    let cpath = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: cpath is a valid NUL-terminated path and stat points to valid writable storage.
    let rc = unsafe { libc::statvfs(cpath.as_ptr(), &mut stat) };
    if rc == 0 {
        Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
    } else {
        None
    }
}
pub fn launcher_conflict() -> Option<String> {
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(".local/share"));
    let user_desktop = data.join("applications/io.github.arjsr33.Wallpapers.desktop");
    let sys_exe = Path::new("/usr/bin/wallpapers");
    if user_desktop.is_file() && sys_exe.is_file() {
        let content = fs::read_to_string(&user_desktop).ok()?;
        let exec = content
            .lines()
            .find_map(|l| l.strip_prefix("Exec="))
            .unwrap_or("");
        if !exec.contains("/usr/bin/wallpapers") {
            return Some(format!(
                "Per-user launcher ({}) overrides system package (/usr/bin/wallpapers). Run `bash install.sh --uninstall` from a portable folder to use the Debian package.",
                user_desktop.display()
            ));
        }
    }
    None
}
pub fn pick(folder: &Path) -> Result<Option<PathBuf>> {
    let result = command("zenity")
        .args([
            "--file-selection",
            "--directory",
            "--title=Choose wallpaper folder",
            "--filename",
        ])
        .arg(folder)
        .output()
        .or_else(|_| {
            command("kdialog")
                .arg("--getexistingdirectory")
                .arg(folder)
                .output()
        })
        .context("Enter the folder path or install zenity or kdialog")?;
    Ok(result
        .status
        .success()
        .then(|| PathBuf::from(String::from_utf8_lossy(&result.stdout).trim_end_matches('\n'))))
}
pub fn battery() -> bool {
    let Ok(devices) = fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    devices.flatten().any(|entry| {
        let p = entry.path();
        fs::read_to_string(p.join("type")).is_ok_and(|t| t.trim() == "Battery")
            && fs::read_to_string(p.join("status")).is_ok_and(|s| s.trim() == "Discharging")
    })
}
pub fn memory(pid: u32) -> Option<(u64, u64)> {
    let text = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let value = |k| {
        text.lines()
            .find(|l| l.starts_with(k))?
            .split_whitespace()
            .nth(1)?
            .parse::<u64>()
            .ok()
            .map(|v| v * 1024)
    };
    Some((value("VmRSS:")?, value("VmHWM:")?))
}
pub fn same_process(pid: u32) -> bool {
    fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .is_some_and(|p| Some(p) == env::current_exe().ok())
}
fn screen(s: &str) -> Option<Screen> {
    // xrandr --listmonitors reports width/mm x height/mm + left + top.
    let (w, rest) = s.split_once('x')?;
    let start = rest.find(['+', '-'])?;
    let xy = &rest[start..];
    let separator = xy[1..].find(['+', '-'])? + 1;
    Some(Screen {
        connector: None,
        width: w.split('/').next()?.parse().ok()?,
        height: rest[..start].split('/').next()?.parse().ok()?,
        x: xy[..separator].parse().ok()?,
        y: xy[separator..].parse().ok()?,
    })
}
pub fn screens() -> Result<Vec<Screen>> {
    if env::var_os("WAYLAND_DISPLAY").is_some()
        && let Ok(layout) = outputs::query()
    {
        return Ok(layout);
    }
    let output = command("xrandr")
        .arg("--listmonitors")
        .output()
        .context("No Wayland output geometry available. Install xrandr for the X11 fallback")?;
    let screens = String::from_utf8_lossy(&output.stdout)
        .lines()
        .skip(1)
        .filter_map(|l| {
            let mut fields = l.split_whitespace();
            let mut output = screen(fields.nth(2)?)?;
            output.connector = fields.next().map(str::to_owned);
            Some(output)
        })
        .filter(|s| s.width > 0 && s.height > 0)
        .collect::<Vec<_>>();
    ensure!(!screens.is_empty(), "No monitors reported by xrandr");
    Ok(screens)
}
fn span(paths: &[PathBuf], screens: &[Screen]) -> Result<PathBuf> {
    let x = screens.iter().map(|s| s.x).min().unwrap_or(0);
    let y = screens.iter().map(|s| s.y).min().unwrap_or(0);
    let w = screens
        .iter()
        .map(|s| s.x.abs_diff(x).saturating_add(s.width))
        .max()
        .unwrap_or(0);
    let h = screens
        .iter()
        .map(|s| s.y.abs_diff(y).saturating_add(s.height))
        .max()
        .unwrap_or(0);
    ensure!(
        w > 0 && h > 0 && w as u64 * h as u64 <= 64_000_000,
        "Unsupported combined monitor size"
    );
    let mut canvas = image::RgbImage::new(w, h);
    for (i, s) in screens.iter().enumerate() {
        let path = &paths[i % paths.len()];
        let source = match crate::imaging::jpeg_file(path, s.width, s.height, true) {
            Ok((img, _)) => img,
            Err(_) => decode(path)?,
        };
        // Crop before resizing to avoid an oversized intermediate for a
        // panorama on a portrait display.
        let (iw, ih) = (source.width(), source.height());
        let cw =
            (u64::from(ih) * u64::from(s.width) / u64::from(s.height)).clamp(1, iw.into()) as u32;
        let ch =
            (u64::from(iw) * u64::from(s.height) / u64::from(s.width)).clamp(1, ih.into()) as u32;
        let cropped = if (iw, ih) == (cw, ch) {
            source
        } else {
            source.crop_imm((iw - cw) / 2, (ih - ch) / 2, cw, ch)
        };
        let img = cropped
            .resize_exact(s.width, s.height, image::imageops::FilterType::Triangle)
            .into_rgb8();
        image::imageops::replace(&mut canvas, &img, (s.x - x) as i64, (s.y - y) as i64);
    }
    let dest = stage_slot(99)?;
    let mut tmp = tempfile::NamedTempFile::new_in(root())?;
    image::codecs::jpeg::JpegEncoder::new_with_quality(
        std::io::BufWriter::new(tmp.as_file_mut()),
        93,
    )
    .encode_image(&canvas)?;
    tmp.persist(&dest)?;
    Ok(dest)
}
fn setting(schema: &str, name: &str, value: &str) -> Result<()> {
    let output = command("gsettings")
        .args(["set", schema, name, value])
        .output()?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}
fn xfce_targets<'a>(properties: &'a str, active: &[&str]) -> Vec<(&'a str, usize)> {
    let mut monitors = std::collections::BTreeMap::<_, Vec<_>>::new();
    for prop in properties.lines() {
        let Some(base) = prop
            .strip_suffix("/last-image")
            .or_else(|| prop.strip_suffix("/image-path"))
        else {
            continue;
        };
        let key = base
            .rsplit_once("/workspace")
            .map_or(base, |(monitor, _)| monitor);
        if key.starts_with("/backdrop/screen") && key.contains("/monitor") {
            monitors.entry(key).or_default().push(prop);
        }
    }
    // Ignore remembered, disconnected connectors only if we can match
    // every active output. Older XFCE installations use numeric keys.
    let matches = |key: &str, name: &str| {
        key.rsplit_once("/monitor")
            .is_some_and(|(_, id)| id == name)
    };
    if !active.is_empty()
        && active
            .iter()
            .all(|name| monitors.keys().any(|key| matches(key, name)))
    {
        monitors.retain(|key, _| active.iter().any(|name| matches(key, name)));
    }
    monitors
        .into_values()
        .enumerate()
        .flat_map(|(i, props)| props.into_iter().map(move |prop| (prop, i)))
        .collect()
}

#[cfg(test)]
#[test]
fn workspaces_share_a_monitor_image() {
    let rows = xfce_targets(
        "/backdrop/screen0/monitorB/workspace1/last-image\n/backdrop/screen0/monitorA/workspace0/last-image\n/backdrop/screen0/monitorB/workspace0/last-image\n/backdrop/screen0/monitorA/workspace1/last-image\n/backdrop/screen1/monitorA/image-path\n/backdrop/screen1/monitorA/image-style",
        &[],
    );
    assert_eq!(
        rows.iter().map(|row| row.1).collect::<Vec<_>>(),
        [0, 0, 1, 1, 2]
    );
    assert!(rows[0].0.contains("monitorA"));
    let live = xfce_targets(
        "/backdrop/screen0/monitorA/last-image\n/backdrop/screen0/monitorB/last-image",
        &["B"],
    );
    assert_eq!(live, [("/backdrop/screen0/monitorB/last-image", 0)]);
}

fn set_xfce(paths: &[PathBuf], screens: &[Screen]) -> Result<()> {
    let list = command("xfconf-query")
        .args(["-c", "xfce4-desktop", "-l"])
        .output()
        .context("XFCE wallpaper changes require xfconf-query")?;
    ensure!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    let raw = String::from_utf8_lossy(&list.stdout);
    let active: Option<Vec<_>> = screens.iter().map(|s| s.connector.as_deref()).collect();
    let props = xfce_targets(&raw, active.as_deref().unwrap_or_default());
    ensure!(
        !props.is_empty(),
        "No XFCE desktop backdrop properties found"
    );
    for (prop, i) in props {
        let file = &paths[i % paths.len()];
        let out = command("xfconf-query")
            .args(["-c", "xfce4-desktop", "-p", prop, "-s"])
            .arg(file)
            .output()?;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(())
}
pub fn set_desktop(paths: &[PathBuf], screens: &[Screen]) -> Result<()> {
    let desktop = env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();
    if desktop.contains("kde") {
        if paths.len() == 1 {
            ensure!(
                command("plasma-apply-wallpaperimage")
                    .arg(&paths[0])
                    .status()?
                    .success(),
                "Plasma rejected the file"
            );
        } else {
            let uris = paths
                .iter()
                .map(|p| {
                    url::Url::from_file_path(p)
                        .map(|u| u.to_string())
                        .map_err(|_| anyhow::anyhow!("Invalid file path"))
                })
                .collect::<Result<Vec<_>>>()?;
            let js = format!(
                "var urls={}; var ds=desktops(); for(var i=0;i<ds.length;i++) {{var d=ds[i];if(typeof d.screen!=='number'||!(d.screen>=0)||d.screen%1!==0)continue;d.wallpaperPlugin='org.kde.image';d.currentConfigGroup=['Wallpaper','org.kde.image','General'];d.writeConfig('Image',urls[d.screen%urls.length]);}}",
                serde_json::to_string(&uris)?
            );
            let call = |app: &str| {
                command(app)
                    .args([
                        "org.kde.plasmashell",
                        "/PlasmaShell",
                        "org.kde.PlasmaShell.evaluateScript",
                        &js,
                    ])
                    .status()
            };
            ensure!(
                call("qdbus6").or_else(|_| call("qdbus"))?.success(),
                "Plasma could not set the monitors"
            );
        }
        return Ok(());
    }
    if desktop.contains("xfce") {
        return set_xfce(paths, screens);
    }
    let mate = desktop.contains("mate");
    let schema = if desktop.contains("cinnamon") {
        "org.cinnamon.desktop.background"
    } else if mate {
        "org.mate.background"
    } else if desktop.contains("gnome") || desktop.contains("unity") {
        "org.gnome.desktop.background"
    } else {
        bail!("Unsupported desktop. The wallpaper is saved in your folder.")
    };
    let mut file = paths[0].clone();
    let state = root().join("previous-fit.txt");
    if paths.len() > 1 {
        file = span(paths, screens)?;
        if !state.exists() {
            let mode = command("gsettings")
                .args(["get", schema, "picture-options"])
                .output()?;
            if mode.status.success() {
                write(&state, &mode.stdout)?;
            }
        }
        setting(schema, "picture-options", "spanned")?;
    } else if let Ok(mode) = fs::read_to_string(&state) {
        setting(schema, "picture-options", mode.trim())?;
        let _ = fs::remove_file(state);
    }
    if mate {
        return setting(schema, "picture-filename", &file.to_string_lossy());
    }
    let uri = url::Url::from_file_path(file).map_err(|_| anyhow::anyhow!("Invalid file path"))?;
    setting(schema, "picture-uri", uri.as_str())?;
    if schema.contains("gnome") {
        let _ = setting(schema, "picture-uri-dark", uri.as_str());
    }
    Ok(())
}

static TRAY_ICON: OnceLock<Vec<ksni::Icon>> = OnceLock::new();
fn cached_tray_icon() -> Vec<ksni::Icon> {
    TRAY_ICON
        .get_or_init(|| {
            let icon = image::load_from_memory(include_bytes!("../../assets/App.png"))
                .expect("Bundled PNG icon is valid")
                .thumbnail(32, 32)
                .into_rgba8();
            let mut data = icon.into_raw();
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel.rotate_right(1);
            }
            vec![ksni::Icon {
                width: 32,
                height: 32,
                data,
            }]
        })
        .clone()
}

struct Tray;
impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "wallpapers".into()
    }
    fn title(&self) -> String {
        "Wallpapers".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        cached_tray_icon()
    }
    fn activate(&mut self, _: i32, _: i32) {
        let _ = launch("");
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        TRAY_MENU
            .iter()
            .map(|&(name, arg)| {
                ksni::menu::StandardItem {
                    label: name.into(),
                    activate: Box::new(move |_| {
                        let _ = launch(arg);
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect()
    }
}
pub fn tray() -> Result<()> {
    use ksni::blocking::TrayMethods;
    let _handle = Tray.spawn()?;
    while Plan::load().is_some_and(|p| p.tray) {
        std::thread::park_timeout(std::time::Duration::from_secs(3));
    }
    Ok(())
}
#[test]
fn parse_screen() {
    let s = screen("1920/500x1080/280-1920+0").unwrap();
    assert_eq!((s.width, s.height, s.x, s.y), (1920, 1080, -1920, 0));
}
#[test]
fn desktop_exec_escaping_handles_spaces_and_special_chars() {
    assert_eq!(
        escape_desktop_exec(r#"/home/a b/$dir/100%/"app"`\x"#),
        r#"/home/a b/\\$dir/100%%/\\"app\\"\\`\\\\x"#
    );
}
