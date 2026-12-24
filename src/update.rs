// Updates come only from this project's stable GitHub releases. Never execute a download.
use crate::{bing, config::*, library::digest};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    time::Duration as Timeout,
};

const PROJECT: &str = "arjsr33/wallpapers";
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

pub(crate) fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(crate) fn checksum_for_asset(manifest: &str, asset_name: &str) -> Option<String> {
    let mut matched = None;
    for line in manifest.lines() {
        let Some((hash, name)) = line.split_once("  ") else {
            continue;
        };
        if name == asset_name && is_sha256_hex(hash) {
            if matched.is_some() {
                return None;
            }
            matched = Some(hash.to_ascii_lowercase());
        }
    }
    matched
}

fn asset_name_for_current_exe(version: &semver::Version, exe: &std::path::Path) -> String {
    if cfg!(windows) {
        "Wallpapers.exe".to_owned()
    } else {
        let canonical = std::fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
        if exe == std::path::Path::new("/usr/bin/wallpapers")
            || canonical == std::path::Path::new("/usr/bin/wallpapers")
        {
            format!("wallpapers_{version}_amd64.deb")
        } else {
            "Wallpapers-linux-x64.tar.gz".to_owned()
        }
    }
}

fn check() -> Result<Update> {
    let http = bing::client();
    let api_res = bing::get_retry(
        &http,
        &format!("https://api.github.com/repos/{PROJECT}/releases/latest"),
        Timeout::from_secs(20),
        &[("Accept", "application/vnd.github+json")],
    )?;
    let release: Release = serde_json::from_reader(std::io::BufReader::new(
        api_res.into_reader().take(2_000_000),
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
    let name = asset_name_for_current_exe(&version, &exe);
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == name)
        .context("No matching package")?;
    let expected = asset
        .digest
        .as_deref()
        .and_then(|v| v.strip_prefix("sha256:"))
        .filter(|v| is_sha256_hex(v))
        .context("GitHub has not supplied a valid SHA-256 digest")?
        .to_ascii_lowercase();
    ensure!(
        asset.size > 0 && asset.size <= 100_000_000,
        "Unexpected package size"
    );
    // Cross-check the release's SHA256SUMS manifest when published alongside the asset.
    if let Some(sums_asset) = release.assets.iter().find(|a| a.name == "SHA256SUMS") {
        ensure!(
            sums_asset.size > 0 && sums_asset.size <= 64 * 1024,
            "Unexpected SHA256SUMS size"
        );
        let sums_res = bing::get_retry(
            &http,
            &format!("https://github.com/{PROJECT}/releases/download/v{version}/SHA256SUMS"),
            Timeout::from_secs(20),
            &[],
        )?;
        let mut manifest = String::new();
        sums_res
            .into_reader()
            .take(64 * 1024)
            .read_to_string(&mut manifest)?;
        if let Some(sums_digest) = sums_asset
            .digest
            .as_deref()
            .and_then(|v| v.strip_prefix("sha256:"))
            .filter(|v| is_sha256_hex(v))
        {
            use sha2::{Digest, Sha256};
            let actual_sums = format!("{:x}", Sha256::digest(manifest.as_bytes()));
            ensure!(
                actual_sums.eq_ignore_ascii_case(sums_digest),
                "SHA256SUMS manifest digest mismatch"
            );
        }
        let manifest_hash = checksum_for_asset(&manifest, &name)
            .context("Package missing from release SHA256SUMS")?;
        ensure!(
            manifest_hash == expected,
            "Release digest disagrees with SHA256SUMS"
        );
    }
    let dir = root().join("updates").join(version.to_string());
    std::fs::create_dir_all(&dir)?;
    let dest = dir.join(&name);
    if digest(&dest).ok().as_deref() != Some(expected.as_str()) {
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        let res = bing::get_retry(
            &http,
            &format!("https://github.com/{PROJECT}/releases/download/v{version}/{name}"),
            Timeout::from_secs(60),
            &[],
        )?;
        let mut stream = res.into_reader().take(asset.size + 1);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_manifest_parses_exact_asset_and_rejects_duplicates() {
        let h1 = "a".repeat(64);
        let h2 = "b".repeat(64);
        let manifest = format!("{h1}  Wallpapers.exe\n{h2}  Wallpapers-linux-x64.tar.gz\n");
        assert_eq!(
            checksum_for_asset(&manifest, "Wallpapers.exe").as_deref(),
            Some(h1.as_str())
        );
        assert_eq!(checksum_for_asset(&manifest, "missing.deb"), None);
        let dup = format!("{h1}  Wallpapers.exe\n{h2}  Wallpapers.exe\n");
        assert_eq!(checksum_for_asset(&dup, "Wallpapers.exe"), None);
        assert!(!is_sha256_hex("short"));
        assert!(!is_sha256_hex(&"z".repeat(64)));
    }
}
