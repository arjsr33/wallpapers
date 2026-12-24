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

pub const MAX_DOWNLOAD_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_PREVIEW_BYTES: u64 = 6 * 1024 * 1024;
pub const USER_AGENT: &str = concat!(
    "Wallpapers/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/arjsr33/wallpapers)"
);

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
pub fn labels(q: &str) -> &'static [&'static str] {
    match normalize(q) {
        "4k" => &["UHD", "3840x2160", "4K"],
        "highest" => &[
            "UHD",
            "3840x2160",
            "4K",
            "2560x1440",
            "1920x1200",
            "1920x1080",
        ],
        "original" => &["UHD"],
        size => SIZES
            .iter()
            .position(|&s| s == size)
            .map_or(&["UHD"], |i| &SIZES[i..=i]),
    }
}
pub fn matches_size(q: &str, (w, h): (u32, u32)) -> bool {
    match normalize(q) {
        "4k" => w >= 3840 && h >= 2160,
        "original" | "highest" => w >= 320 && h >= 320,
        size => format!("{w}x{h}") == size,
    }
}
pub fn client() -> crate::net::Client {
    crate::net::Client::new()
}

pub fn get_retry(
    http: &crate::net::Client,
    url: &str,
    timeout: Timeout,
    headers: &[(&str, &str)],
) -> Result<ureq::Response> {
    ensure!(url.starts_with("https://"), "Only HTTPS URLs are supported");
    let mut target = url::Url::parse(url)?;
    let mut redirects = 0;
    let mut attempt = 0u32;
    loop {
        let mut req = http.get(&target)?.timeout(timeout);
        for &(k, v) in headers {
            req = req.set(k, v);
        }
        match req.call() {
            Ok(resp) if matches!(resp.status(), 301 | 302 | 303 | 307 | 308) => {
                ensure!(redirects < 5, "Too many redirects");
                let next = resp
                    .header("Location")
                    .context("Redirect without a location")?;
                target = target.join(next)?;
                redirects += 1;
            }
            Ok(resp) => return Ok(resp),
            Err(ureq::Error::Status(code, resp)) => {
                let retryable = matches!(code, 429 | 500 | 502 | 503 | 504);
                if retryable && attempt < 2 {
                    let retry_after = resp
                        .header("Retry-After")
                        .and_then(|v| v.trim().parse::<u64>().ok())
                        .map(|s| Timeout::from_secs(s.min(5)));
                    if code == 429
                        && resp
                            .header("Retry-After")
                            .and_then(|v| v.trim().parse::<u64>().ok())
                            .is_some_and(|s| s > 5)
                    {
                        return Err(ureq::Error::Status(code, resp).into());
                    }
                    let delay = retry_after.unwrap_or_else(|| {
                        Timeout::from_millis(if attempt == 0 { 400 } else { 1200 })
                    });
                    attempt += 1;
                    std::thread::sleep(delay);
                    continue;
                }
                return Err(ureq::Error::Status(code, resp).into());
            }
            Err(ureq::Error::Transport(t)) => {
                if attempt < 2 {
                    let delay = Timeout::from_millis(if attempt == 0 { 400 } else { 1200 });
                    attempt += 1;
                    std::thread::sleep(delay);
                    continue;
                }
                return Err(ureq::Error::Transport(t).into());
            }
        }
    }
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

// Stream-filter large historical Bing archive arrays so non-matching dates are
// dropped during JSON parsing instead of holding thousands of entries in RAM.
fn read_archive_for_day(reader: impl Read, day: Date) -> Result<Vec<Entry>> {
    struct DayVisitor(Date);
    impl<'de> serde::de::Visitor<'de> for DayVisitor {
        type Value = Vec<Entry>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a JSON array of Bing archive entries")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut matched = Vec::new();
            while let Some(entry) = seq.next_element::<Entry>()? {
                if date(&entry) == Some(self.0) {
                    matched.push(entry);
                }
            }
            Ok(matched)
        }
    }
    let mut de = serde_json::Deserializer::from_reader(BufReader::new(reader));
    serde::Deserializer::deserialize_seq(&mut de, DayVisitor(day)).map_err(Into::into)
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
    let mut credit = e.copyright.unwrap_or_default().trim().to_owned();
    if let Some(cap) = e.caption.as_deref().filter(|s| !s.trim().is_empty()) {
        let _ = cap;
        let t = e.title.as_deref().unwrap_or_default().trim();
        if !t.is_empty() {
            credit = if credit.is_empty() {
                t.to_owned()
            } else {
                format!("{t} {credit}")
            };
        }
    }
    let title = e
        .caption
        .filter(|v| !v.trim().is_empty() && v != "Info")
        .or_else(|| e.title.filter(|v| !v.trim().is_empty() && v != "Info"))
        .map(|s| s.trim().to_owned())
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
    http: &crate::net::Client,
    m: &str,
    target: Option<Date>,
    days: usize,
    include: bool,
) -> Result<Vec<Photo>> {
    let old = target.is_some_and(|d| d < today() - Duration::days(8));
    let mut entries = vec![];
    if !old {
        let r = get_retry(
            http,
            &format!("https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=8&mkt={m}&uhd=1"),
            Timeout::from_secs(15),
            &[],
        )?;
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
            let r = get_retry(
                http,
                &format!("https://bing.npanuhin.me/{index}.json"),
                Timeout::from_secs(25),
                &[],
            )?;
            entries = read_archive_for_day(r.into_reader().take(40 * 1024 * 1024), day)?;
        } else {
            entries.retain(|e| date(e) == Some(day));
        }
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

fn region_priority(region: &str) -> u8 {
    match region {
        "en-US" => 0,
        "en-GB" => 1,
        "en-CA" => 2,
        "en-IN" => 3,
        "en-AU" => 4,
        _ => 10,
    }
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
            let best_prev = prev
                .regions
                .iter()
                .map(|r| region_priority(r))
                .min()
                .unwrap_or(10);
            let new_prio = p.regions.first().map_or(10, |r| region_priority(r));
            // Prefer an English-locale title and credit when grouping multi-region Bing copies.
            if (new_prio < best_prev && p.title != p.id)
                || (prev.title == prev.id && p.title != p.id)
            {
                prev.title = p.title;
                if !p.credit.is_empty() {
                    prev.credit = p.credit;
                }
            }
            for a in p.assets {
                if !prev.assets.contains(&a) {
                    prev.assets.push(a);
                }
            }
            for r in p.regions {
                if !prev.regions.contains(&r) {
                    prev.regions.push(r);
                }
            }
            prev.regions.sort();
        } else {
            self.photos.push(p)
        }
    }
}
pub fn catalog(
    http: &crate::net::Client,
    day: Option<Date>,
    days: usize,
    filter: &str,
    include: bool,
    active: &dyn Fn() -> bool,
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
    for batch in markets.chunks(if historical { 2 } else { 3 }) {
        ensure!(active(), "Cancelled");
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
fn image_header(mut r: impl Read) -> Option<(u32, u32)> {
    // A JPEG may store tens of KiB of EXIF or ICC data before its SOF.
    // Extend the read only when the initial prefix did not contain the size.
    let mut bytes = Vec::with_capacity(8192);
    for limit in [65536usize, 524288] {
        r.by_ref()
            .take((limit - bytes.len()) as u64)
            .read_to_end(&mut bytes)
            .ok()?;
        if let Ok(size) = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .ok()?
            .into_dimensions()
        {
            return Some(size);
        }
        if bytes.len() < limit {
            break;
        }
    }
    None
}

#[cfg(test)]
#[test]
fn jpeg_header_beyond_first_range() {
    let mut image = vec![];
    image::codecs::jpeg::JpegEncoder::new(&mut image)
        .encode_image(&image::RgbImage::new(480, 320))
        .unwrap();
    let mut prefix = vec![0xff, 0xd8];
    for _ in 0..2 {
        prefix.extend([0xff, 0xfe, 0x9c, 0x42]);
        prefix.extend(std::iter::repeat_n(b'x', 40000));
    }
    prefix.extend(&image[2..]);
    assert_eq!(image_header(&prefix[..]), Some((480, 320)));
    assert_eq!(image_header(&prefix[..65536]), None);
}

pub fn probe(http: &crate::net::Client, src: &str) -> Option<(u32, u32)> {
    probe_result(http, src).ok()
}
pub(crate) fn probe_result(http: &crate::net::Client, src: &str) -> Result<(u32, u32)> {
    let range = if src.starts_with("https://tile.loc.gov/storage-services/") {
        "bytes=0-524287"
    } else {
        "bytes=0-65535"
    };
    let response = get_retry(
        http,
        src,
        Timeout::from_secs(8),
        &[("Accept", "image/jpeg,image/png"), ("Range", range)],
    )?;
    image_header(response.into_reader()).context("No usable image header")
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

#[derive(Clone, Debug, Default)]
pub struct SizeReport {
    pub options: Vec<String>,
    pub total: usize,
    pub qualified_4k: usize,
    pub excluded_4k: Vec<(String, String)>,
}

pub fn analyze_sizes(http: &crate::net::Client, photos: &[Photo]) -> SizeReport {
    let mut report = SizeReport {
        options: vec!["highest".to_owned()],
        total: photos.len(),
        ..Default::default()
    };
    if photos.is_empty() {
        return report;
    }
    if photos.iter().any(|p| p.provider != Provider::Bing) {
        report.options.push("original".into());
        for p in photos {
            let dims = p.dimensions.or_else(|| probe(http, &p.url("UHD")));
            match dims {
                Some(size) if matches_size("4k", size) => report.qualified_4k += 1,
                Some((w, h)) => report.excluded_4k.push((
                    p.title.clone(),
                    format!("{} ({w} × {h})", p.provider.label()),
                )),
                None => report.excluded_4k.push((
                    p.title.clone(),
                    format!("{} (dimensions unavailable)", p.provider.label()),
                )),
            }
        }
        if report.qualified_4k == report.total {
            report.options.push("4k".into());
        }
        return report;
    }
    let choices = std::iter::once("UHD").chain(SIZES).collect::<Vec<_>>();
    for batch in choices.chunks(4) {
        std::thread::scope(|scope| {
            let jobs = batch
                .iter()
                .map(|&label| {
                    scope.spawn(move || {
                        let mut q = if label == "UHD" { "4k" } else { label };
                        let mut ok_4k = 0usize;
                        let mut miss_4k = Vec::new();
                        for p in photos {
                            let r = get_retry(
                                http,
                                &p.url(label),
                                Timeout::from_secs(9),
                                &[("Range", "bytes=0-16383")],
                            )
                            .ok();
                            let size = r.and_then(|resp| image_header(resp.into_reader()));
                            let Some(size) = size else {
                                if label == "UHD" {
                                    miss_4k.push((
                                        p.title.clone(),
                                        "Bing (UHD unavailable)".to_owned(),
                                    ));
                                }
                                return (None, ok_4k, miss_4k);
                            };
                            if label == "UHD" {
                                if matches_size("4k", size) {
                                    ok_4k += 1;
                                } else {
                                    q = "original";
                                    miss_4k.push((
                                        p.title.clone(),
                                        format!("Bing ({} × {})", size.0, size.1),
                                    ));
                                }
                            }
                            if !matches_size(q, size) {
                                return (None, ok_4k, miss_4k);
                            }
                        }
                        (Some(q.to_string()), ok_4k, miss_4k)
                    })
                })
                .collect::<Vec<_>>();
            for (idx, h) in jobs.into_iter().enumerate() {
                if let Ok((item, ok_4k, miss_4k)) = h.join() {
                    if batch[idx] == "UHD" {
                        report.qualified_4k = ok_4k;
                        report.excluded_4k = miss_4k;
                    }
                    if let Some(opt) = item {
                        report.options.push(opt);
                    }
                }
            }
        });
    }
    report
}

#[allow(dead_code)]
pub fn sizes(http: &crate::net::Client, photos: &[Photo]) -> Vec<String> {
    analyze_sizes(http, photos).options
}

pub fn preview_bytes(http: &crate::net::Client, p: &Photo) -> Result<Vec<u8>> {
    let sources: Vec<_> = if p.provider == Provider::Bing {
        let mut s = Vec::with_capacity(4);
        for a in p.assets.iter().take(2) {
            s.push(url(a, "1280x720"));
            s.push(url(a, "1366x768"));
        }
        s
    } else {
        p.assets.iter().skip(1).cloned().collect()
    };
    for src in sources {
        if let Ok(response) = get_retry(
            http,
            &src,
            Timeout::from_secs(15),
            &[("Accept", "image/jpeg,image/png")],
        ) {
            if !response
                .header("Content-Type")
                .unwrap_or_default()
                .starts_with("image/")
            {
                continue;
            }
            if response
                .header("Content-Length")
                .and_then(|v| v.parse::<u64>().ok())
                .is_some_and(|len| len > MAX_PREVIEW_BYTES)
            {
                continue;
            }
            let mut b = Vec::new();
            response
                .into_reader()
                .take(MAX_PREVIEW_BYTES + 1)
                .read_to_end(&mut b)?;
            if b.len() as u64 > MAX_PREVIEW_BYTES {
                continue;
            }
            if image::ImageReader::new(std::io::Cursor::new(&b))
                .with_guessed_format()
                .ok()
                .and_then(|r| r.into_dimensions().ok())
                .is_some_and(|(w, h)| u64::from(w) * u64::from(h) <= 5_000_000)
            {
                b.shrink_to_fit();
                return Ok(b);
            }
        }
    }
    bail!("Preview unavailable")
}

pub fn decode_scaled(bytes: &[u8], max_w: u32, max_h: u32) -> Result<image::RgbaImage> {
    ensure!(
        bytes.len() as u64 <= MAX_PREVIEW_BYTES,
        "Preview file too large"
    );
    let dims = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()?
        .into_dimensions()?;
    ensure!(
        u64::from(dims.0) * u64::from(dims.1) <= 5_000_000,
        "Preview image too large"
    );
    let img = match crate::imaging::scaled_jpeg(bytes, max_w, max_h, false) {
        Ok((image, _)) => image,
        Err(_) => image::load_from_memory(bytes)?,
    };
    Ok(img.thumbnail(max_w, max_h).into_rgba8())
}

#[allow(dead_code)]
pub fn preview(http: &crate::net::Client, p: &Photo) -> Result<image::RgbaImage> {
    let bytes = preview_bytes(http, p)?;
    decode_scaled(&bytes, 960, 540)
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
    pub fn run(
        &self,
        http: &crate::net::Client,
        p: &Photo,
        active: &dyn Fn() -> bool,
    ) -> Result<Saved> {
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
        let variants: &[&str] = if direct {
            &["Original"]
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
                for label in variants {
                    for suffix in ["", "_verified"] {
                        let path = self.folder.join(format!("{n}_{label}{suffix}.{ext}"));
                        if verified_media(&path, self.quality).is_some() {
                            return Ok(Saved { path, new: false });
                        }
                    }
                }
            }
        }
        if let Some(avail) = crate::platform::free_space(self.folder) {
            ensure!(
                avail >= 16 * 1024 * 1024,
                "Not enough free disk space in {}",
                self.folder.display()
            );
        }
        for &label in variants {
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
                let Ok(response) = get_retry(
                    http,
                    &source,
                    Timeout::from_secs(25),
                    &[("Accept", if png { "image/png" } else { "image/jpeg" })],
                ) else {
                    continue;
                };
                if !response
                    .header("Content-Type")
                    .unwrap_or_default()
                    .starts_with("image/")
                {
                    continue;
                }
                let expected_len = if response.header("Content-Encoding").is_none() {
                    response
                        .header("Content-Length")
                        .and_then(|v| v.parse::<u64>().ok())
                } else {
                    None
                };
                if expected_len.is_some_and(|len| len > MAX_DOWNLOAD_BYTES) {
                    continue;
                }
                if let (Some(need), Some(avail)) =
                    (expected_len, crate::platform::free_space(self.folder))
                {
                    ensure!(
                        avail >= need.saturating_add(4 * 1024 * 1024),
                        "Not enough free disk space in {}",
                        self.folder.display()
                    );
                }
                if let (Some(need), Some(cap)) = (expected_len, self.remaining) {
                    ensure!(need <= cap, "Daily folder storage limit reached");
                }
                let mut temp = tempfile::NamedTempFile::new_in(self.folder)?;
                let Ok(bytes) = std::io::copy(
                    &mut response.into_reader().take(MAX_DOWNLOAD_BYTES + 1),
                    &mut temp,
                ) else {
                    continue;
                };
                if bytes > MAX_DOWNLOAD_BYTES || expected_len.is_some_and(|len| len != bytes) {
                    continue;
                }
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
                        let data = serde_json::json!({
                            "DownloadedAtUtc": chrono::Utc::now(),
                            "FileName": path.file_name().unwrap().to_string_lossy(),
                            "Width": width,
                            "Height": height,
                            "Bytes": bytes,
                            "QualityLabel": label,
                            "Provider": p.provider.label(),
                            "SelectionKind": p.provider.selection_kind(),
                            "Category": p.provider.category(),
                            "SourcePage": p.page,
                            "SourceUri": source,
                            "WallpaperDate": p.day,
                            "Title": p.title,
                            "Copyright": p.credit,
                            "Markets": p.regions
                        });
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
        for (m, s, title) in [
            ("zh-CN", "202601011600", "中文标题"),
            ("en-US", "202601020800", "English Title"),
            ("en-US", "202601030800", "Next Day"),
        ] {
            let entry = Entry {
                fullstartdate: s.into(),
                urlbase: format!("/th?id=OHR.Test_{m}12345"),
                title: Some(title.into()),
                ..Default::default()
            };
            c.insert(convert(entry, m, false).unwrap());
        }
        assert_eq!(c.photos.len(), 2);
        assert_eq!(c.photos[0].regions, vec!["en-US", "zh-CN"]);
        assert_eq!(c.photos[0].title, "English Title");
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
    #[test]
    fn stream_archive_filters_to_single_day() {
        let raw = br#"[
            {"date":"2026-02-03","bing_url":"https://www.bing.com/th?id=OHR.Old_ROW1_UHD.jpg"},
            {"date":"2026-02-04","bing_url":"https://www.bing.com/th?id=OHR.Target_ROW2_UHD.jpg","title":"Target"},
            {"date":"2026-02-05","bing_url":"https://www.bing.com/th?id=OHR.New_ROW3_UHD.jpg"}
        ]"#;
        let d = parse_date("2026-02-04").unwrap();
        let matched = read_archive_for_day(&raw[..], d).unwrap();
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].title.as_deref(), Some("Target"));
    }
}
