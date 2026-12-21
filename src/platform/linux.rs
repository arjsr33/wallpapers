use super::*;
use anyhow::{Context, bail};
pub fn autostart(on: bool) -> Result<()> {
    let file = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|f| f.is_absolute())
        .unwrap_or_else(|| home().join(".config"))
        .join("autostart/bing-wallpapers-daily.desktop");
    if !on {
        if file.exists() {
            fs::remove_file(file)?;
        }
        return Ok(());
    }
    let exe = env::current_exe()?.display().to_string();
    ensure!(!exe.contains(['\n', '\r']), "Invalid executable path");
    let exe = exe
        .replace('%', "%%")
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('`', "\\`")
        .replace('\\', "\\\\");
    write(&file,format!("[Desktop Entry]\nType=Application\nName=Wallpapers daily downloads\nExec=\"{exe}\" --background\nIcon=io.github.arjsr33.Wallpapers\nTerminal=false\n").as_bytes())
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
        width: w.split('/').next()?.parse().ok()?,
        height: rest[..start].split('/').next()?.parse().ok()?,
        x: xy[..separator].parse().ok()?,
        y: xy[separator..].parse().ok()?,
    })
}
pub fn screens() -> Result<Vec<Screen>> {
    let output = command("xrandr")
        .arg("--listmonitors")
        .output()
        .context("Install xrandr for multiple monitors")?;
    let screens = String::from_utf8_lossy(&output.stdout)
        .lines()
        .skip(1)
        .filter_map(|l| l.split_whitespace().nth(2).and_then(screen))
        .collect::<Vec<_>>();
    ensure!(!screens.is_empty(), "No monitors reported by xrandr");
    Ok(screens)
}
fn span(paths: &[PathBuf], screens: &[Screen]) -> Result<PathBuf> {
    let x = screens.iter().map(|s| s.x).min().unwrap_or(0);
    let y = screens.iter().map(|s| s.y).min().unwrap_or(0);
    let w = screens
        .iter()
        .map(|s| (s.x - x) as u32 + s.width)
        .max()
        .unwrap_or(0);
    let h = screens
        .iter()
        .map(|s| (s.y - y) as u32 + s.height)
        .max()
        .unwrap_or(0);
    ensure!(
        w > 0 && h > 0 && w as u64 * h as u64 <= 64_000_000,
        "Unsupported combined monitor size"
    );
    let mut canvas = image::RgbImage::new(w, h);
    for (i, s) in screens.iter().enumerate() {
        let img = decode(&paths[i % paths.len()])?
            .resize_to_fill(s.width, s.height, image::imageops::FilterType::Triangle)
            .into_rgb8();
        image::imageops::replace(&mut canvas, &img, (s.x - x) as i64, (s.y - y) as i64);
    }
    let file = root().join("span.jpg");
    image::codecs::jpeg::JpegEncoder::new_with_quality(
        std::io::BufWriter::new(fs::File::create(&file)?),
        93,
    )
    .encode_image(&canvas)?;
    let staged = stage(&file, 99);
    let _ = fs::remove_file(file);
    staged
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
pub fn set_desktop(paths: &[PathBuf]) -> Result<()> {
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
                .map(|p| url::Url::from_file_path(p).unwrap().to_string())
                .collect::<Vec<_>>();
            let js = format!(
                "var urls={}; var ds=desktops(); for(var i=0;i<ds.length;i++) {{var d=ds[i];d.wallpaperPlugin='org.kde.image';d.currentConfigGroup=['Wallpaper','org.kde.image','General'];d.writeConfig('Image',urls[d.screen%urls.length]);}}",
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
        file = span(paths, &screens()?)?;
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

struct Tray;
impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "wallpapers".into()
    }
    fn title(&self) -> String {
        "Wallpapers".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let icon = image::load_from_memory(include_bytes!("../../assets/App.png"))
            .unwrap()
            .thumbnail(32, 32)
            .into_rgba8();
        let mut data = icon.into_raw();
        for pixel in data.chunks_exact_mut(4) {
            pixel.rotate_right(1)
        }
        vec![ksni::Icon {
            width: 32,
            height: 32,
            data,
        }]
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
