// Updates come only from this project's stable GitHub releases. Never execute a download.
use crate::{config::*, library::digest};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
const PROJECT: &str = "arjsr33/bing-wallpapers";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    digest: Option<String>,
    size: u64,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Update {
    pub checked: i64,
    pub message: String,
    pub file: Option<std::path::PathBuf>,
}
fn check() -> Result<Update> {
    let http = crate::bing::client();
    let release: Release = serde_json::from_reader(std::io::BufReader::new(
        http.get(&format!(
            "https://api.github.com/repos/{PROJECT}/releases/latest"
        ))
        .call()?
        .into_reader()
        .take(2_000_000),
    ))?;
    let version = semver::Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .context("Missing version tag")?,
    )?;
    ensure!(
        version.pre.is_empty() && version.build.is_empty(),
        "Not a stable release"
    );
    if version <= semver::Version::parse(VERSION)? {
        return Ok(Update {
            checked: now(),
            message: format!("Up to date · {VERSION}"),
            file: None,
        });
    }
    let exe = std::env::current_exe()?;
    let name = if cfg!(windows) {
        "BingWallpapers.exe".to_owned()
    } else if exe == std::path::Path::new("/usr/bin/bing-wallpapers") {
        format!("bing-wallpapers_{version}_amd64.deb")
    } else {
        "BingWallpapers-linux-x64.tar.gz".to_owned()
    };
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == name)
        .context("No matching package")?;
    let expected = asset
        .digest
        .as_deref()
        .and_then(|v| v.strip_prefix("sha256:"))
        .context("GitHub has not supplied a SHA-256 digest")?;
    ensure!(
        asset.size > 0 && asset.size <= 100_000_000,
        "Unexpected package size"
    );
    let dir = root().join("updates").join(version.to_string());
    std::fs::create_dir_all(&dir)?;
    let dest = dir.join(&name);
    if digest(&dest).ok().as_deref() != Some(expected) {
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        let mut stream = http
            .get(&format!(
                "https://github.com/{PROJECT}/releases/download/v{version}/{name}"
            ))
            .call()?
            .into_reader()
            .take(asset.size + 1);
        let count = std::io::copy(&mut stream, &mut tmp)?;
        tmp.flush()?;
        ensure!(
            count == asset.size && digest(tmp.path())? == expected,
            "Package verification failed"
        );
        tmp.persist(&dest)?;
    }
    Ok(Update {
        checked: now(),
        message: format!("Version {version} downloaded and verified. Open the folder to install."),
        file: Some(dest),
    })
}
pub fn run() -> Result<String> {
    let _guard = lock("update.lock")?;
    let status = check().unwrap_or_else(|e| Update {
        checked: now(),
        message: format!("Update failed · {e}"),
        file: None,
    });
    put("update.json", &status)?;
    Ok(status.message)
}
