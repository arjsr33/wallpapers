use crate::config::*;
use anyhow::{Result, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod outputs;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}
pub fn launch(arg: &str) -> Result<()> {
    let mut cmd = command(env::current_exe()?);
    if !arg.is_empty() {
        cmd.arg(arg);
    }
    cmd.spawn()?;
    Ok(())
}
pub fn open_page(page: &str) -> Result<()> {
    let parsed = url::Url::parse(page).map_err(|_| anyhow::anyhow!("Invalid source link"))?;
    ensure!(
        parsed.scheme() == "https"
            && parsed.host().is_some()
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && !page.chars().any(|c| c.is_control()),
        "Invalid source link"
    );
    command(if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    })
    .arg(parsed.as_str())
    .spawn()?;
    Ok(())
}
pub fn open_folder(path: &Path) -> Result<()> {
    ensure!(path.is_absolute(), "Choose an absolute folder");
    fs::create_dir_all(path)?;
    command(if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    })
    .arg(path)
    .spawn()?;
    Ok(())
}
pub const TRAY_MENU: [(&str, &str); 5] = [
    ("Open Wallpapers", ""),
    ("Next wallpaper", "--next"),
    ("Previous wallpaper", "--previous"),
    ("Pause / resume", "--toggle-pause"),
    ("Stop daily downloads", "--disable"),
];

#[cfg_attr(windows, allow(dead_code))]
#[derive(Debug, Clone)]
pub struct Screen {
    #[cfg(target_os = "linux")]
    pub connector: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}
pub fn decode(path: &Path) -> Result<image::DynamicImage> {
    let (w, h) = image::ImageReader::open(path)?
        .with_guessed_format()?
        .into_dimensions()?;
    ensure!(w as u64 * h as u64 <= 64_000_000, "Image is too large");
    let file = std::io::BufReader::new(fs::File::open(path)?);
    Ok(image::ImageReader::new(file)
        .with_guessed_format()?
        .decode()?)
}
pub(crate) fn stage_slot(index: usize) -> Result<PathBuf> {
    fs::create_dir_all(root())?;
    let a = root().join(format!("screen-{index}-a.jpg"));
    let b = root().join(format!("screen-{index}-b.jpg"));
    Ok(if stamp(&a) <= stamp(&b) { a } else { b })
}
fn stage(file: &Path, index: usize) -> Result<PathBuf> {
    let dest = stage_slot(index)?;
    let mut tmp = tempfile::NamedTempFile::new_in(root())?;
    if crate::bing::verified(file, "original").is_some() {
        std::io::copy(&mut fs::File::open(file)?, tmp.as_file_mut())?;
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(tmp.as_file_mut(), 95)
            .encode_image(&decode(file)?.into_rgb8())?;
    }
    tmp.persist(&dest)?;
    Ok(dest)
}
pub fn apply(paths: &[PathBuf]) -> Result<()> {
    apply_on(paths, &[])
}
pub fn apply_on(paths: &[PathBuf], screens: &[Screen]) -> Result<()> {
    ensure!(!paths.is_empty(), "No wallpaper selected");
    let staged = paths
        .iter()
        .enumerate()
        .map(|(i, p)| stage(p, i))
        .collect::<Result<Vec<_>>>()?;
    set_desktop(&staged, screens)
}
pub fn ram(pid: u32) -> Option<(u64, u64)> {
    memory(pid)
}
pub fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / 1048576.)
}
pub fn worker_ram(name: &str) -> Option<(u64, u64)> {
    let path = root().join(name);
    let pid = fs::read_to_string(path).ok()?.parse().ok()?;
    if !same_process(pid) {
        return None;
    }
    ram(pid)
}
pub fn os_summary() -> String {
    #[cfg(target_os = "linux")]
    {
        let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Linux".into());
        let session = env::var("XDG_SESSION_TYPE").unwrap_or_default();
        if session.is_empty() {
            format!("Linux · {desktop}")
        } else {
            format!("Linux ({session}) · {desktop}")
        }
    }
    #[cfg(windows)]
    {
        "Windows x64".into()
    }
}
