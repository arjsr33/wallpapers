use crate::config::{today, write};
use crate::providers::Provider;
use anyhow::{Context, Result, bail, ensure};
use chrono::{Duration, NaiveDate as Date, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::Duration as Timeout,
};
pub const REGIONS: [(&str, &str); 16] = [
    ("all", "All regions"),
    ("en-US", "United States"),
    ("en-IN", "India"),
    ("en-GB", "United Kingdom"),
    ("en-CA", "Canada (EN)"),
    ("fr-CA", "Canada (FR)"),
    ("de-DE", "Germany"),
    ("es-ES", "Spain"),
    ("fr-FR", "France"),
    ("it-IT", "Italy"),
    ("ja-JP", "Japan"),
    ("pt-BR", "Brazil"),
    ("zh-CN", "China"),
    ("en-AU", "Rest of world"),
    ("ko-KR", "South Korea"),
    ("nb-NO", "Norway"),
];
pub const SIZES: [&str; 18] = [
    "2560x1600",
    "2560x1440",
    "1920x1200",
    "1920x1080",
    "1366x768",
    "1280x768",
    "1280x720",
    "1024x768",
    "800x600",
    "640x480",
    "1440x2560",
    "1080x1920",
    "768x1366",
    "768x1280",
    "768x1024",
    "720x1280",
    "480x800",
    "480x640",
];
pub fn normalize(q: &str) -> &str {
    match q {
        "uhd" => "4k",
        "1080p" => "1920x1080",
        "720p" => "1280x720",
        "1440p" => "2560x1440",
        _ => q,
    }
}
pub fn quality_ok(q: &str) -> bool {
    matches!(normalize(q), "4k" | "original" | "highest") || SIZES.contains(&normalize(q))
}
pub fn labels(q: &str) -> Vec<&str> {
    match normalize(q) {
        "4k" => vec!["UHD", "3840x2160", "4K"],
        "highest" => vec![
            "UHD",
            "3840x2160",
            "4K",
            "2560x1440",
            "1920x1200",
            "1920x1080",
        ],
        "original" => vec!["UHD"],
        size => vec![size],
    }
}
pub fn matches_size(q: &str, (w, h): (u32, u32)) -> bool {
    match normalize(q) {
        "4k" => w >= 3840 && h >= 2160,
        "original" | "highest" => w >= 320 && h >= 320,
        size => format!("{w}x{h}") == size,
    }
}
pub fn client() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent("Wallpapers/2.2 (https://github.com/arjsr33/wallpapers)")
        .timeout(Timeout::from_secs(25))
        .timeout_connect(Timeout::from_secs(8))
        .redirects(5)
        .build()
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Photo {
    pub provider: Provider,
    pub page: String,
    pub dimensions: Option<(u32, u32)>,
    pub day: Date,
    pub id: String,
    pub title: String,
    pub credit: String,
    pub regions: Vec<String>,
    pub assets: Vec<String>,
}
impl Photo {
    pub fn source_label(&self) -> String {
        match self.provider {
            Provider::Bing => format!(
                "Bing · {}",
                if self.regions.len() == 1 {
                    self.regions[0].clone()
                } else {
                    format!("{} regions", self.regions.len())
                }
            ),
            other => match other.category() {
                Some(c) => format!("{} · {}", c.label(), other.label()),
                None => other.label().into(),
            },
        }
    }
    pub fn url(&self, label: &str) -> String {
        if self.provider == Provider::Bing {
            url(&self.assets[0], label)
        } else {
            self.assets[0].clone()
        }
    }
    pub fn key(&self) -> String {
        crate::providers::photo_key(&self.id)
    }
}
fn url(asset: &str, label: &str) -> String {
    format!("https://www.bing.com/th?id={asset}_{label}.jpg")
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Entry {
    #[serde(alias = "date")]
    startdate: String,
    fullstartdate: String,
    bing_url: Option<String>,
    url: Option<String>,
    urlbase: String,
    wp: Option<bool>,
    title: Option<String>,
    caption: Option<String>,
    copyright: Option<String>,
}
#[derive(Deserialize)]
struct Feed {
    images: Vec<Entry>,
}
fn asset(s: &str) -> Option<(String, String)> {
    let raw = s
        .split("id=")
        .nth(1)?
        .split('&')
        .next()?
        .strip_prefix("OHR.")?;
    let raw = if raw.ends_with(".jpg") {
        raw.rsplit_once('_')?.0
    } else {
        raw
    };
    if raw.is_empty()
        || raw.len() > 160
        || !raw
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
    {
        return None;
    }
    let id = raw
        .rsplit_once('_')
        .filter(|(_, tail)| {
            let locale = tail.trim_end_matches(|c: char| c.is_ascii_digit());
            tail.len() > locale.len()
                && (locale == "ROW"
                    || locale
                        .split_once('-')
                        .is_some_and(|(a, b)| (2..=3).contains(&a.len()) && b.len() == 2))
        })
        .map_or(raw, |(stem, _)| stem);
    Some((format!("OHR.{raw}"), id.to_string()))
}
fn date(e: &Entry) -> Option<Date> {
    if let Ok(time) = NaiveDateTime::parse_from_str(&e.fullstartdate, "%Y%m%d%H%M") {
        return Some((time + Duration::hours(12)).date());
    }
    parse_date(&e.startdate).ok()
}
pub fn parse_date(text: &str) -> Result<Date> {
    Ok(Date::parse_from_str(text.trim(), "%Y-%m-%d")
        .or_else(|_| Date::parse_from_str(text.trim(), "%Y%m%d"))?)
}
fn convert(e: Entry, region: &str, include: bool) -> Option<Photo> {
    if !include && e.wp == Some(false) {
        return None;
    }
    let day = date(&e)?;
    let (asset, id) = asset(if e.urlbase.is_empty() {
        e.bing_url.as_deref().or(e.url.as_deref())?
    } else {
        &e.urlbase
    })?;
    let mut credit = e.copyright.unwrap_or_default();
    if e.caption.is_some() {
        credit = format!("{} {credit}", e.title.as_deref().unwrap_or_default())
    }
    let title = e
        .caption
        .or(e.title)
        .filter(|v| !v.trim().is_empty() && v != "Info")
        .unwrap_or_else(|| id.clone());
    Some(Photo {
        provider: Provider::Bing,
        page: String::new(),
        dimensions: None,
        day,
        id,
        title,
        credit,
        regions: vec![region.into()],
        assets: vec![asset],
    })
}
fn market(
    http: &ureq::Agent,
    m: &str,
    target: Option<Date>,
    days: usize,
    include: bool,
) -> Result<Vec<Photo>> {
    let old = target.is_some_and(|d| d < today() - Duration::days(8));
    let mut entries = vec![];
    if !old {
        let r = http
            .get(&format!(
                "https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=8&mkt={m}&uhd=1"
            ))
            .call()?;
        entries =
            serde_json::from_reader::<_, Feed>(BufReader::new(r.into_reader().take(1024 * 1024)))?
                .images;
        ensure!(!entries.is_empty(), "Empty regional feed");
    }
    if let Some(day) = target {
        if old
            || entries
                .iter()
                .filter_map(date)
                .min()
                .is_some_and(|d| day < d)
        {
            if !REGIONS[1..14].iter().any(|r| r.0 == m) {
                return Ok(vec![]);
            }
            let (lang, country) = m.split_once('-').context("Invalid market")?;
            let index = if m == "en-AU" {
                "ROW-en".to_owned()
            } else {
                format!("{country}-{lang}")
            };
            let r = http
                .get(&format!("https://bing.npanuhin.me/{index}.json"))
                .call()?;
            entries =
                serde_json::from_reader(BufReader::new(r.into_reader().take(40 * 1024 * 1024)))?;
        }
        entries.retain(|e| date(e) == Some(day));
    } else {
        let mut latest = entries.iter().filter_map(date).collect::<Vec<_>>();
        latest.sort_unstable_by(|a, b| b.cmp(a));
        latest.dedup();
        latest.truncate(days);
        entries.retain(|e| date(e).is_some_and(|d| latest.contains(&d)));
    }
    Ok(entries
        .into_iter()
        .filter_map(|e| convert(e, m, include))
        .collect())
}
#[derive(Default)]
pub struct Collection {
    pub photos: Vec<Photo>,
    pub errors: Vec<String>,
    pub notes: Vec<String>,
    pub count: usize,
    pub available: usize,
    pub retry: bool,
}
impl Collection {
    fn insert(&mut self, p: Photo) {
        if let Some(prev) = self
            .photos
            .iter_mut()
            .find(|q| q.day == p.day && q.id.eq_ignore_ascii_case(&p.id))
        {
            if !prev.assets.contains(&p.assets[0]) {
                prev.assets.extend(p.assets)
            }
            if !prev.regions.contains(&p.regions[0]) {
                prev.regions.extend(p.regions)
            }
        } else {
            self.photos.push(p)
        }
    }
}
pub fn catalog(
    http: &ureq::Agent,
    day: Option<Date>,
    days: usize,
    filter: &str,
    include: bool,
) -> Result<Collection> {
    ensure!((1..=8).contains(&days), "Use 1–8 days");
    let historical = day.is_some_and(|d| d < today() - Duration::days(8));
    let markets = if filter == "all" {
        REGIONS[1..if historical { 14 } else { 16 }]
            .iter()
            .map(|r| r.0)
            .collect::<Vec<_>>()
    } else {
        ensure!(
            filter.len() <= 10 && filter.bytes().all(|c| c.is_ascii_alphabetic() || c == b'-'),
            "Invalid market"
        );
        vec![filter]
    };
    let mut result = Collection {
        count: markets.len(),
        ..Default::default()
    };
    for batch in markets.chunks(if historical { 2 } else { 4 }) {
        std::thread::scope(|scope| {
            let handles = batch
                .iter()
                .map(|m| (*m, scope.spawn(move || market(http, m, day, days, include))))
                .collect::<Vec<_>>();
            for (m, h) in handles {
                match h
                    .join()
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("Feed worker stopped")))
                {
                    Ok(photos) => {
                        if !photos.is_empty() {
                            result.available += 1
                        }
                        for p in photos {
                            result.insert(p);
                        }
                    }
                    Err(e) => result.errors.push(format!("{m} · {e}")),
                }
            }
        })
    }
    ensure!(
        result.errors.len() < result.count,
        "Cannot reach Bing. {}",
        result.errors.first().cloned().unwrap_or_default()
    );
    result.photos.sort_by_key(|p| std::cmp::Reverse(p.day));
    Ok(result)
}
fn image_header(r: impl Read) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new({
        let mut b = Vec::new();
        r.take(65536).read_to_end(&mut b).ok()?;
        b
    }))
    .with_guessed_format()
    .ok()?
    .into_dimensions()
    .ok()
}
pub fn probe(http: &ureq::Agent, src: &str) -> Option<(u32, u32)> {
    let response = http
        .get(src)
        .set("Accept", "image/jpeg,image/png")
        .set("Range", "bytes=0-65535")
        .timeout(Timeout::from_secs(8))
        .call()
        .ok()?;
    image_header(response.into_reader())
}
pub fn verified(path: &Path, q: &str) -> Option<(u32, u32)> {
    verify_format(path, q, false)
}
pub fn verified_media(path: &Path, q: &str) -> Option<(u32, u32)> {
    verify_format(path, q, path.extension().is_some_and(|ext| ext == "png"))
}
fn verify_format(path: &Path, q: &str, png: bool) -> Option<(u32, u32)> {
    if !fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut f = fs::File::open(path).ok()?;
    if f.metadata().ok()?.len() < 10000 {
        return None;
    }
    let (magic, end): (&[u8], &[u8]) = if png {
        (b"\x89PNG\r\n\x1a\n", b"\0\0\0\0IEND\xaeB\x60\x82")
    } else {
        (b"\xff\xd8", b"\xff\xd9")
    };
    let mut buffer = [0; 12];
    f.read_exact(&mut buffer[..magic.len()]).ok()?;
    if &buffer[..magic.len()] != magic {
        return None;
    }
    f.seek(SeekFrom::End(-(end.len() as i64))).ok()?;
    f.read_exact(&mut buffer[..end.len()]).ok()?;
    if &buffer[..end.len()] != end {
        return None;
    }
    f.rewind().ok()?;
    image_header(f).filter(|&size| matches_size(q, size))
}
pub fn sizes(http: &ureq::Agent, photos: &[Photo]) -> Vec<String> {
    let mut ret = vec!["highest".to_owned()];
    if photos.iter().any(|p| p.provider != Provider::Bing) {
        ret.push("original".into());
        if photos.iter().all(|p| {
            p.dimensions
                .or_else(|| probe(http, &p.url("UHD")))
                .is_some_and(|size| matches_size("4k", size))
        }) {
            ret.push("4k".into());
        }
        return ret;
    }
    let choices = std::iter::once("UHD").chain(SIZES).collect::<Vec<_>>();
    for batch in choices.chunks(5) {
        std::thread::scope(|scope| {
            let jobs = batch
                .iter()
                .map(|&label| {
                    scope.spawn(move || {
                        let mut q = if label == "UHD" { "4k" } else { label };
                        for p in photos {
                            let r = http
                                .get(&p.url(label))
                                .timeout(Timeout::from_secs(9))
                                .set("Range", "bytes=0-16383")
                                .call()
                                .ok()?;
                            let size = image_header(r.into_reader())?;
                            if q == "4k" && !matches_size(q, size) {
                                q = "original";
                            }
                            if !matches_size(q, size) {
                                return None;
                            }
                        }
                        Some(q.to_string())
                    })
                })
                .collect::<Vec<_>>();
            for h in jobs {
                if let Ok(Some(item)) = h.join() {
                    ret.push(item)
                }
            }
        });
    }
    ret
}
pub fn preview(http: &ureq::Agent, p: &Photo) -> Result<image::RgbaImage> {
    let sources: Vec<_> = if p.provider == Provider::Bing {
        p.assets
            .iter()
            .take(3)
            .map(|a| url(a, "1366x768"))
            .collect()
    } else {
        p.assets.iter().skip(1).cloned().collect()
    };
    for src in sources {
        if let Ok(response) = http.get(&src).set("Accept", "image/jpeg,image/png").call() {
            let mut b = Vec::new();
            response
                .into_reader()
                .take(6 * 1024 * 1024)
                .read_to_end(&mut b)?;
            if image::ImageReader::new(std::io::Cursor::new(&b))
                .with_guessed_format()?
                .into_dimensions()
                .is_ok_and(|(w, h)| u64::from(w) * u64::from(h) <= 5_000_000)
                && let Ok(img) = image::load_from_memory(&b)
            {
                return Ok(img.thumbnail(1000, 565).into_rgba8());
            }
        }
    }
    bail!("Preview unavailable")
}
pub struct Save<'a> {
    pub folder: &'a Path,
    pub quality: &'a str,
    pub metadata: bool,
    pub overwrite: bool,
    pub remaining: Option<u64>,
    pub regional: bool,
}
pub struct Saved {
    pub path: PathBuf,
    pub new: bool,
}
impl Save<'_> {
    pub fn run(&self, http: &ureq::Agent, p: &Photo, active: &dyn Fn() -> bool) -> Result<Saved> {
        ensure!(quality_ok(self.quality), "Unsupported size");
        fs::create_dir_all(self.folder)?;
        let direct = p.provider != Provider::Bing;
        if direct && let Some(size) = p.dimensions {
            ensure!(
                matches_size(self.quality, size),
                "{} offers {} × {}. Choose Best available to save its original.",
                p.provider.label(),
                size.0,
                size.1
            );
        }
        let png = direct
            && p.assets[0]
                .split('?')
                .next()
                .is_some_and(|s| s.to_ascii_lowercase().ends_with(".png"));
        let ext = if png { "png" } else { "jpg" };
        let name = if self.regional && !direct {
            format!("{}_{}", p.regions[0], p.id)
        } else {
            p.id.clone()
        };
        let stem = format!("{}_{name}", p.day);
        let variants = if direct {
            vec!["Original"]
        } else {
            labels(self.quality)
        };
        if !self.overwrite {
            let mut stems = vec![stem.clone()];
            for m in &p.regions {
                stems.push(format!("{}_{}_{}", p.day, m, p.id));
                let t: String = p
                    .title
                    .chars()
                    .map(|c| if "/\\:*?\"<>|".contains(c) { '-' } else { c })
                    .take(80)
                    .collect();
                stems.push(format!("{}_{}_{}", p.day, m, t));
            }
            for n in stems {
                for label in &variants {
                    for suffix in ["", "_verified"] {
                        let path = self.folder.join(format!("{n}_{label}{suffix}.{ext}"));
                        if verified_media(&path, self.quality).is_some() {
                            return Ok(Saved { path, new: false });
                        }
                    }
                }
            }
        }
        for label in variants {
            let mut path = self.folder.join(format!("{stem}_{label}.{ext}"));
            if !self.overwrite && path.exists() {
                path = self.folder.join(format!("{stem}_{label}_verified.{ext}"));
                if path.exists() {
                    continue;
                }
            }
            for a in if direct { &p.assets[..1] } else { &p.assets } {
                ensure!(active(), "Cancelled");
                let source = if direct { a.clone() } else { url(a, label) };
                let Ok(response) = http
                    .get(&source)
                    .set("Accept", if png { "image/png" } else { "image/jpeg" })
                    .call()
                else {
                    continue;
                };
                if !response
                    .header("Content-Type")
                    .unwrap_or_default()
                    .starts_with("image/")
                {
                    continue;
                }
                let mut temp = tempfile::NamedTempFile::new_in(self.folder)?;
                let Ok(bytes) = std::io::copy(
                    &mut response.into_reader().take(64 * 1024 * 1024),
                    &mut temp,
                ) else {
                    continue;
                };
                temp.flush()?;
                let Some((width, height)) = verify_format(temp.path(), self.quality, png) else {
                    continue;
                };
                ensure!(
                    self.remaining.is_none_or(|cap| bytes <= cap),
                    "Daily folder storage limit reached"
                );
                ensure!(active(), "Cancelled");
                if self.overwrite {
                    temp.persist(&path)?;
                } else {
                    temp.persist_noclobber(&path)?;
                }
                if self.metadata {
                    let side = path.with_extension("json");
                    if self.overwrite || !side.exists() {
                        let data = serde_json::json!({"DownloadedAtUtc":chrono::Utc::now(),"FileName":path.file_name().unwrap().to_string_lossy(),"Width":width,"Height":height,"Bytes":bytes,"QualityLabel":label,"Provider":p.provider.label(),"Category":p.provider.category(),"SourcePage":p.page,"SourceUri":source,"WallpaperDate":p.day,"Title":p.title,"Copyright":p.credit,"Markets":p.regions});
                        write(&side, &serde_json::to_vec_pretty(&data)?)?;
                    }
                }
                return Ok(Saved { path, new: true });
            }
        }
        bail!("No verified {} image for {}", self.quality, p.id)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_regional_copies_only_within_a_day() {
        let mut c = Collection::default();
        for (m, s) in [
            ("en-US", "202601020800"),
            ("zh-CN", "202601011600"),
            ("en-US", "202601030800"),
        ] {
            let entry = Entry {
                fullstartdate: s.into(),
                urlbase: format!("/th?id=OHR.Test_{m}12345"),
                ..Default::default()
            };
            c.insert(convert(entry, m, false).unwrap());
        }
        assert_eq!(c.photos.len(), 2);
        assert_eq!(c.photos[0].regions.len(), 2);
        assert_eq!(c.photos[0].id, "Test");
        assert_eq!(c.photos[0].assets.len(), 2);
        assert!(asset("https://bing.com/th?id=OHR.../bad").is_none());
    }
    #[test]
    fn archive_and_non_wallpaper() {
        let raw = r#"{"date":"2026-02-04","url":"https://archive.example/photo.jpg","bing_url":"https://www.bing.com/th?id=OHR.Snow_ROW123_UHD.jpg","wp":false}"#;
        assert!(convert(serde_json::from_str(raw).unwrap(), "en-AU", false).is_none());
        assert_eq!(
            convert(serde_json::from_str(raw).unwrap(), "en-AU", true)
                .unwrap()
                .id,
            "Snow"
        );
    }
}
