// Providers share the picker, ledger and playlist. Only Bing offers named
// crops. Other providers expose one original and a separate small preview.
use crate::{
    bing::{self, Collection, Photo},
    config::today,
};
use anyhow::{Context, Result, bail, ensure};
use chrono::{Duration, NaiveDate as Date};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io::Read, time::Duration as Timeout};

mod collections;
pub const OPENVERSE_NOTICE: &str =
    "Made using Openverse. No endorsement or certification by Openverse.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    Nature,
    Wildlife,
    Cities,
    Art,
}
impl Category {
    pub const ALL: [Self; 4] = [Self::Nature, Self::Wildlife, Self::Cities, Self::Art];
    pub fn label(self) -> &'static str {
        match self {
            Self::Nature => "Nature",
            Self::Wildlife => "Wildlife",
            Self::Cities => "Cities",
            Self::Art => "Art",
        }
    }
}

// Each channel has its own durable ID prefix for the library and daily ledger.
// Missing switches in a 2.1 schedule must stay off when new sources are added.
macro_rules! channels {
    ($($kind:ident, $key:ident, $prefix:literal, $name:literal, $description:literal, $category:expr, $editorial:literal;)+) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
        pub enum Provider { $($kind,)+ }
        impl Provider {
            pub const ALL:&'static [Self]=&[$(Self::$kind,)+];
            pub fn label(self)->&'static str {match self {$(Self::$kind=>$name,)+}}
            pub fn description(self)->&'static str {match self {$(Self::$kind=>$description,)+}}
            pub fn category(self)->Option<Category>{match self {$(Self::$kind=>$category,)+}}
            pub fn is_editorial(self)->bool{match self {$(Self::$kind=>$editorial,)+}}
            pub fn selection_kind(self)->&'static str{
                if self.is_editorial() { "Provider daily pick" } else { "Wallpapers date pick" }
            }
            pub fn id(self,day:Date)->String{
                let prefix=match self {$(Self::$kind=>$prefix,)+};
                format!("{prefix}-{}",day.format("%Y%m%d"))
            }
            pub fn for_id(id:&str)->Self{
                match id.split_once('-').map(|v|v.0) {$(Some($prefix)=>Self::$kind,)+ _=>Self::Bing}
            }
        }
        #[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
        pub struct Feeds { $(#[serde(default)] pub $key:bool,)+ }
        impl Default for Feeds {fn default()->Self {Self{$($key:true,)+}}}
        impl Feeds {
            pub fn none()->Self {Self{$($key:false,)+}}
            pub fn enabled(self,p:Provider)->bool {match p {$(Provider::$kind=>self.$key,)+}}
            pub fn set(&mut self,p:Provider,v:bool){match p {$(Provider::$kind=>self.$key=v,)+}}
            fn named(name:&str)->Option<Provider>{match name {$(stringify!($key)=>Some(Provider::$kind),)+ _=>None}}
        }
    }
}
use Category::*;
channels! {
    Bing,bing,"Bing","Bing","Bing homepage · official daily photo",None,true;
    Nasa,nasa,"NASA","NASA","NASA Astronomy Picture of the Day · official daily photo",None,true;
    Wikimedia,wikimedia,"Wikimedia","Wikimedia","Wikimedia Commons Picture of the Day · official daily photo",None,true;
    Aapod,aapod,"AAPOD2","AAPOD2","AAPOD2 · amateur astrophotography · official daily photo",None,true;
    Earth,earth,"Earth","NASA Earth","NASA Earth Observatory · official daily photo",None,true;
    Wikipedia,wikipedia,"Wikipedia","Wikipedia","English Wikipedia Picture of the Day · official daily photo",None,true;
    OvNature,ovnature,"OVNature","Openverse","Openverse · nature and landscapes (date-based collection pick)",Some(Nature),false;
    OvWildlife,ovwildlife,"OVWildlife","Openverse","Openverse · wildlife (date-based collection pick)",Some(Wildlife),false;
    Inaturalist,inaturalist,"iNaturalist","iNaturalist","iNaturalist · wildlife (date-based collection pick)",Some(Wildlife),false;
    OvCities,ovcities,"OVCities","Openverse","Openverse · cities (date-based collection pick)",Some(Cities),false;
    Library,loc,"LoC","Library of Congress","Library of Congress (date-based collection pick)",Some(Cities),false;
    Met,met,"Met","The Met","The Metropolitan Museum of Art (date-based collection pick)",Some(Art),false;
    Cleveland,cleveland,"Cleveland","Cleveland Museum of Art","Cleveland Museum of Art (date-based collection pick)",Some(Art),false;
    OpenArt,openart,"OpenArt","Open Art Archive","Open Art Archive · official artwork of the day",Some(Art),true;
}
pub fn photo_key(id: &str) -> String {
    format!("{}:{id}", Provider::for_id(id).label().to_lowercase())
}
impl Feeds {
    pub fn bing_only() -> Self {
        Self {
            bing: true,
            ..Self::none()
        }
    }
    pub fn any(self) -> bool {
        self != Self::none()
    }
    pub fn has_openverse(self) -> bool {
        self.ovnature || self.ovwildlife || self.ovcities
    }
    pub fn count(self) -> usize {
        Provider::ALL.iter().filter(|&&p| self.enabled(p)).count()
    }
    pub fn category(c: Category) -> Self {
        let mut f = Self::none();
        for &p in Provider::ALL {
            f.set(p, p.category() == Some(c));
        }
        f
    }
    pub fn category_list(s: &str) -> Result<Self> {
        let mut f = Self::none();
        for part in s.split(',') {
            let part = part.trim();
            let c = if part.eq_ignore_ascii_case("all") {
                None
            } else {
                Some(
                    Category::ALL
                        .into_iter()
                        .find(|c| c.label().eq_ignore_ascii_case(part))
                        .context("Choose nature, wildlife, cities, art or all")?,
                )
            };
            for &p in Provider::ALL {
                if p.category().is_some() && (c.is_none() || p.category() == c) {
                    f.set(p, true);
                }
            }
        }
        Ok(f)
    }
    pub fn intersect(mut self, other: Self) -> Self {
        for &p in Provider::ALL {
            if !other.enabled(p) {
                self.set(p, false);
            }
        }
        self
    }
    pub fn parse(s: &str) -> Result<Self> {
        let mut f = Self::none();
        for part in s.split(',') {
            match part.trim().to_ascii_lowercase().as_str() {
                "all" => f = Self::default(),
                "aapod2" => f.aapod = true,
                "commons" => f.wikimedia = true,
                "library" => f.loc = true,
                "openverse" => {
                    f.ovnature = true;
                    f.ovwildlife = true;
                    f.ovcities = true;
                }
                other => f.set(
                    Self::named(other)
                        .with_context(|| format!("Unknown source {other}. See --help."))?,
                    true,
                ),
            }
        }
        Ok(f)
    }
}

pub(crate) fn get(http: &crate::net::Client, url: &str) -> Result<String> {
    let res = bing::get_retry(http, url, Timeout::from_secs(15), &[])?;
    let mut data = String::new();
    res.into_reader()
        .take(3_000_000)
        .read_to_string(&mut data)?;
    Ok(data)
}
pub(crate) fn source_url(s: &str, hosts: &[&str]) -> Result<String> {
    let u = url::Url::parse(s)?;
    ensure!(
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.host_str().is_some_and(|h| hosts.contains(&h)),
        "Unexpected source URL"
    );
    Ok(u.into())
}

fn wikimedia_json(day: Date, body: &str) -> Result<Option<Photo>> {
    let data: serde_json::Value = serde_json::from_str(body)?;
    let item = &data["image"];
    let Some(raw_title) = item["title"].as_str() else {
        if day < today() && data.is_object() {
            return Ok(None);
        }
        bail!("Picture not yet published");
    };
    let filename = raw_title.trim_start_matches("File:");
    let Some((name, ext)) = filename.rsplit_once('.') else {
        return Ok(None);
    };
    if !matches!(ext.to_lowercase().as_str(), "jpg" | "jpeg" | "png") {
        return Ok(None);
    }
    let original = &item["image"];
    let src = source_url(
        original["source"].as_str().context("Missing original")?,
        &["upload.wikimedia.org"],
    )?;
    let thumb = source_url(
        item["thumbnail"]["source"]
            .as_str()
            .context("Missing preview")?,
        &["upload.wikimedia.org", "thumb.wikimedia.org"],
    )?;
    let width = u32::try_from(original["width"].as_u64().context("No width")?)?;
    let height = u32::try_from(original["height"].as_u64().context("No height")?)?;
    let page = source_url(
        item["file_page"].as_str().context("Missing photo page")?,
        &["commons.wikimedia.org"],
    )?;
    let artist = plain_text(
        item["artist"]["text"]
            .as_str()
            .or_else(|| item["artist"]["name"].as_str())
            .unwrap_or("See source for credits"),
    );
    let license = item["license"]["type"]
        .as_str()
        .unwrap_or("See file page for license");
    Ok(Some(Photo {
        day,
        id: format!("Wikimedia-{}", day.format("%Y%m%d")),
        provider: Provider::Wikimedia,
        page,
        dimensions: Some((width, height)),
        title: name.replace('_', " "),
        credit: format!("{artist} · {license}"),
        regions: vec![],
        assets: vec![src, thumb],
    }))
}
fn wikimedia(http: &crate::net::Client, day: Date) -> Result<Option<Photo>> {
    let url = format!(
        "https://en.wikipedia.org/api/rest_v1/feed/featured/{}",
        day.format("%Y/%m/%d")
    );
    wikimedia_json(day, &get(http, &url)?)
}

// NASA's dated pages can redirect to the front page. Validate the visible
// publication date and read only the hero photo, never the related articles.
pub(crate) fn plain_text(raw: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in raw.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&#8211;", "–")
        .replace("&#8212;", "—")
        .replace("&#8217;", "’")
        .replace("&#8220;", "“")
        .replace("&#8221;", "”")
        .replace("&nbsp;", " ")
        .replace("&#039;", "'")
        .replace("&quot;", "\"")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn rss_field<'a>(item: &'a str, tag: &str) -> Option<&'a str> {
    let value = item
        .split_once(&format!("<{tag}>"))?
        .1
        .split_once(&format!("</{tag}>"))?
        .0
        .trim();
    Some(
        value
            .strip_prefix("<![CDATA[")
            .and_then(|v| v.strip_suffix("]]>"))
            .unwrap_or(value),
    )
}

fn published_on(item: &str, day: Date) -> bool {
    rss_field(item, "pubDate")
        .and_then(|s| chrono::DateTime::parse_from_rfc2822(s).ok())
        .is_some_and(|t| t.date_naive() == day)
}

fn nasa_feed(day: Date, listing: &str) -> Result<Option<Photo>> {
    let item = listing
        .split("<item>")
        .skip(1)
        .find(|item| published_on(item, day))
        .context("No dated APOD item")?;
    let page = source_url(
        rss_field(item, "link").context("Missing APOD article")?,
        &["science.nasa.gov"],
    )?;
    let original = rss_field(item, "apod:hdurl")
        .filter(|s| !s.is_empty())
        .context("No HD image")?;
    let title = plain_text(rss_field(item, "title").context("Missing APOD title")?);
    let credit = rss_field(item, "apod:credit")
        .map(plain_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "See NASA for credits".into());
    nasa_photo(day, &page, original, title, credit)
}

fn nasa_html(day: Date, body: &str, page: &str) -> Result<Option<Photo>> {
    let main = body
        .split_once("<main")
        .context("Missing APOD page")?
        .1
        .split("</main>")
        .next()
        .unwrap();
    let cell = |label: &str| {
        main.split("<tr").skip(1).find_map(|row| {
            let (header, rest) = row.split_once("</th>")?;
            if !header.contains(label) {
                return None;
            }
            Some(plain_text(
                rest.split_once("<td")?
                    .1
                    .split_once('>')?
                    .1
                    .split_once("</td>")?
                    .0,
            ))
        })
    };
    let date = cell(">Date").context("Missing APOD date")?;
    ensure!(
        Date::parse_from_str(&date, "%B %e, %Y")? == day,
        "No NASA photo published for {day}"
    );
    let credit = cell(">Credit").unwrap_or_else(|| "See NASA for credits".into());
    let hero = main.split("media-detail-hero__description").next().unwrap();
    let title = hero
        .rsplit_once("</h1>")
        .or_else(|| hero.rsplit_once("</h2>"))
        .and_then(|(h, _)| h.rsplit_once('>'))
        .map(|(_, t)| plain_text(t))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "Astronomy Picture of the Day".into());
    let original = hero
        .split("href=\"")
        .skip(1)
        .filter_map(|s| s.split_once('"').map(|a| a.0))
        .find(|v| v.starts_with("https://assets.science.nasa.gov/content/dam/science/"))
        .map(str::to_owned)
        .or_else(|| {
            // Interactive/rollover APOD pages expose dynamicimage URLs in the hero instead
            // of a direct content/dam href; map back to the underlying original asset.
            hero.split("https://assets.science.nasa.gov/dynamicimage/assets/science/cds/apod/")
                .nth(1)
                .and_then(|rest| rest.split(['"', '\'', '?', ' ', '&']).next())
                .filter(|path| !path.is_empty())
                .map(|path| {
                    format!("https://assets.science.nasa.gov/content/dam/science/cds/apod/{path}")
                })
        });
    let Some(original) = original else {
        if hero.contains("youtube")
            || hero.contains("<video")
            || hero.contains("<iframe")
            || hero.contains(".mp4")
        {
            return Ok(None);
        }
        bail!("No downloadable NASA original on {day}");
    };
    nasa_photo(day, page, &original, title, credit)
}
fn nasa_photo(
    day: Date,
    page: &str,
    original: &str,
    title: String,
    credit: String,
) -> Result<Option<Photo>> {
    let src = source_url(
        &original.replace("&amp;", "&"),
        &["assets.science.nasa.gov"],
    )?;
    let asset = src.split('?').next().unwrap();
    if ![".jpg", ".jpeg", ".png"]
        .iter()
        .any(|s| asset.to_lowercase().ends_with(s))
    {
        return Ok(None);
    }
    let thumb = format!(
        "{}?w=960&h=720&fit=clip",
        asset.replace("/content/dam/", "/dynamicimage/assets/")
    );
    Ok(Some(Photo {
        day,
        id: format!("NASA-{}", day.format("%Y%m%d")),
        provider: Provider::Nasa,
        page: page.to_owned(),
        title,
        credit,
        dimensions: None,
        regions: vec![],
        assets: vec![src, thumb],
    }))
}
fn nasa_html_for_date(
    http: &crate::net::Client,
    day: Date,
    listing: &str,
) -> Result<Option<Photo>> {
    // The official feed includes the original even for interactive images.
    // For older dates, check the publication date on the redirected page.
    if let Ok(photo) = nasa_feed(day, listing) {
        return Ok(photo);
    }
    let page = format!("https://apod.nasa.gov/apod/ap{}.html", day.format("%y%m%d"));
    nasa_html(day, &get(http, &page)?, &page)
}

fn aapod(day: Date, data: &serde_json::Value) -> Result<Option<Photo>> {
    let posts = data["items"].as_array().context("No AAPOD2 feed")?;
    let item = posts.iter().find(|i| {
        i["publishOn"]
            .as_i64()
            .and_then(chrono::DateTime::from_timestamp_millis)
            .is_some_and(|d| d.date_naive() == day)
    });
    let Some(item) = item else {
        ensure!(day != today(), "Today's AAPOD2 image is not yet available");
        return Ok(None);
    };
    let field = |s: &str| item[s].as_str().context("Incomplete AAPOD2 item");
    let path = field("fullUrl")?;
    ensure!(path.starts_with("/blog/"), "Unexpected AAPOD2 link");
    let page = source_url(
        &format!("https://www.aapod2.com{path}"),
        &["www.aapod2.com"],
    )?;
    let src = source_url(
        field("assetUrl")?,
        &["images.squarespace-cdn.com", "static1.squarespace.com"],
    )?;
    let clean_path = src.split('?').next().unwrap_or(&src).to_ascii_lowercase();
    if ![".jpeg", ".jpg", ".png"]
        .iter()
        .any(|ext| clean_path.ends_with(ext))
    {
        return Ok(None);
    }
    let dimensions = item["originalSize"]
        .as_str()
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
    let text = plain_text(&field("body")?.replace("</p>", " "));
    let credit = text
        .split_once("Copyright:")
        .and_then(|(_, s)| s.split_once("Date image"))
        .map(|(s, _)| s.trim())
        .filter(|s| !s.is_empty() && s.len() < 180)
        .unwrap_or("See photographer credit on AAPOD2");
    let thumb = format!("{src}?format=750w");
    Ok(Some(Photo {
        day,
        id: format!("AAPOD2-{}", day.format("%Y%m%d")),
        provider: Provider::Aapod,
        page,
        title: plain_text(field("title")?),
        credit: credit.to_owned(),
        dimensions,
        regions: vec![],
        assets: vec![src, thumb],
    }))
}

// The Earth Observatory RSS feed is a rolling series and sometimes skips days.
// Match publication dates exactly, even when the newest entry is several days old.
fn earth(day: Date, feed: &str) -> Result<Option<Photo>> {
    ensure!(feed.contains("<item>"), "Missing Earth Observatory feed");
    for item in feed.split("<item>").skip(1) {
        let field = |tag: &str| rss_field(item, tag);
        if !published_on(item, day) {
            continue;
        }
        let page = source_url(
            field("link").context("No story link")?,
            &["science.nasa.gov"],
        )?;
        let title = plain_text(field("title").context("No story title")?);
        let assets: Vec<_> = item
            .split('"')
            .filter(|v| {
                v.starts_with("https://assets.science.nasa.gov/content/dam/science/esd/eo/")
                    && [".jpg", ".jpeg", ".png"]
                        .iter()
                        .any(|ext| v.to_lowercase().ends_with(ext))
            })
            .collect();
        let Some(original) = assets
            .iter()
            .find(|s| s.contains("_lrg."))
            .or_else(|| assets.first())
        else {
            return Ok(None);
        };
        let src = source_url(original, &["assets.science.nasa.gov"])?;
        let thumb = format!(
            "{}?w=960&h=720&fit=clip",
            src.replace("/content/dam/", "/dynamicimage/assets/")
        );
        return Ok(Some(Photo {
            day,
            id: format!("Earth-{}", day.format("%Y%m%d")),
            provider: Provider::Earth,
            page,
            title,
            credit: "NASA Earth Observatory · see source for image credits".into(),
            dimensions: None,
            regions: vec![],
            assets: vec![src, thumb],
        }));
    }
    Ok(None)
}

// The Earth Observatory RSS feed often updates after local midnight.
// Limit follow-up checks to two publication windows, merging with other jobs.
pub fn earth_check(day: Date, now: i64) -> i64 {
    [6, 18]
        .into_iter()
        .map(|hour| day.and_hms_opt(hour, 15, 0).unwrap().and_utc().timestamp())
        .find(|&t| t > now)
        .unwrap_or(0)
}

pub fn catalog(
    http: &crate::net::Client,
    day: Option<Date>,
    days: usize,
    market: &str,
    include: bool,
    feeds: Feeds,
) -> Result<Collection> {
    catalog_while(http, day, days, market, include, feeds, &|| true)
}
pub fn catalog_while(
    http: &crate::net::Client,
    day: Option<Date>,
    days: usize,
    market: &str,
    include: bool,
    feeds: Feeds,
    active: &(dyn Fn() -> bool + Sync),
) -> Result<Collection> {
    ensure!(
        (1..=8).contains(&days) && feeds.any(),
        "Choose 1–8 days and at least one provider"
    );
    let first = day.unwrap_or_else(today);
    let dates = (0..if day.is_some() { 1 } else { days })
        .map(|i| first - Duration::days(i as i64))
        .collect::<Vec<_>>();
    let extras = |provider: Provider| {
        let listing = match provider {
            Provider::Nasa if first >= today() - Duration::days(30) => {
                get(http, "https://science.nasa.gov/feed/apod-basic/").unwrap_or_default()
            }
            Provider::Earth => get(
                http,
                "https://science.nasa.gov/feed/earth-observatory/image-of-the-day",
            )?,
            _ => String::new(),
        };
        let posts = if provider == Provider::Aapod {
            let next = first
                .succ_opt()
                .context("Invalid date")?
                .and_hms_opt(0, 0, 0)
                .unwrap()
                .and_utc()
                .timestamp_millis();
            let url = if first == today() {
                "https://www.aapod2.com/blog?format=json".into()
            } else {
                format!("https://www.aapod2.com/blog?offset={next}&format=json")
            };
            serde_json::from_str(&get(http, &url)?)?
        } else {
            serde_json::Value::Null
        };
        let mut session = collections::SessionCache::default();
        Ok::<_, anyhow::Error>(
            dates
                .iter()
                .map(|&d| {
                    let mut result = match provider {
                        Provider::Nasa => nasa_html_for_date(http, d, &listing),
                        Provider::Wikimedia => wikimedia(http, d),
                        Provider::Aapod => aapod(d, &posts),
                        Provider::Earth => earth(d, &listing),
                        Provider::Bing => unreachable!(),
                        other => collections::daily(http, d, other, &mut session),
                    };
                    if let Ok(Some(p)) = &mut result
                        && p.dimensions.is_none()
                    {
                        p.dimensions = bing::probe(http, &p.assets[0]);
                    }
                    (d, result)
                })
                .collect::<Vec<_>>(),
        )
    };
    let mut result = Collection::default();
    // A small worker pool caps simultaneous TLS connections and decoder buffers.
    let providers: Vec<_> = Provider::ALL
        .iter()
        .copied()
        .filter(|&p| p != Provider::Bing && feeds.enabled(p))
        .collect();
    let queue = std::sync::Mutex::new(providers.iter().copied());
    std::thread::scope(|scope| {
        // A single collection feed needs no auxiliary thread or extra arena.
        let inline = !feeds.bing && providers.len() == 1;
        let jobs = (0..if inline { 0 } else { providers.len().min(3) })
            .map(|_| {
                scope.spawn(|| {
                    let mut collected = Vec::new();
                    while active() {
                        let Some(p) = queue.lock().unwrap().next() else {
                            break;
                        };
                        collected.push((p, extras(p)));
                    }
                    collected
                })
            })
            .collect::<Vec<_>>();
        if feeds.bing {
            match bing::catalog(http, day, days, market, include, active) {
                Ok(c) => {
                    let covered = c
                        .photos
                        .iter()
                        .filter(|p| p.day == first)
                        .flat_map(|p| &p.regions)
                        .collect::<BTreeSet<_>>()
                        .len();
                    result = c;
                    result.retry = covered < result.count || !result.errors.is_empty();
                }
                Err(e) => {
                    result.count = 1;
                    result.retry = true;
                    result.errors.push(format!("Bing · {e}"));
                }
            }
        }
        let mut finished = jobs
            .into_iter()
            .flat_map(|j| j.join().unwrap_or_default())
            .collect::<Vec<_>>();
        if inline && active() {
            finished.push((providers[0], extras(providers[0])));
        }
        for provider in providers.iter().copied() {
            result.count += 1;
            let Some(index) = finished.iter().position(|(p, _)| *p == provider) else {
                result
                    .errors
                    .push(format!("{} worker stopped", provider.description()));
                result.retry = true;
                continue;
            };
            let Ok(entries) = finished.swap_remove(index).1 else {
                result
                    .errors
                    .push(format!("{} unavailable", provider.label()));
                result.retry = true;
                continue;
            };
            for (d, entry) in entries {
                match entry {
                    Ok(photo) => {
                        if d == first {
                            if photo.is_some() {
                                result.available += 1;
                            } else {
                                result
                                    .notes
                                    .push(format!("{} · no still image for {d}", provider.label()));
                            }
                        }
                        if let Some(p) = photo
                            && !result.photos.iter().any(|old| {
                                old.day == p.day
                                    && old.assets[0].split('?').next()
                                        == p.assets[0].split('?').next()
                            })
                        {
                            result.photos.push(p);
                        }
                    }
                    Err(e) => {
                        if d == first {
                            result.retry = true;
                        }
                        result
                            .errors
                            .push(format!("{} · {d} · {e}", provider.label()));
                    }
                }
            }
        }
    });
    result.photos.sort_by_key(|p| std::cmp::Reverse(p.day));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn astronomy_uses_dated_hd_feed_for_interactive_photos() {
        let rss = r##"<item><title>Panorama</title><link>https://science.nasa.gov/image-article/apod/panorama/</link><pubDate>Sat, 19 Dec 2026 05:05:00 +0000</pubDate><apod:hdurl>https://assets.science.nasa.gov/content/dam/science/panorama.jpg</apod:hdurl><apod:credit><![CDATA[<a href="#">Artist</a>]]></apod:credit></item>"##;
        let d = Date::from_ymd_opt(2026, 12, 19).unwrap();
        let photo = nasa_feed(d, rss).unwrap().unwrap();
        assert!(photo.assets[0].ends_with("/panorama.jpg"));
        assert_eq!(photo.credit, "Artist");
        assert!(nasa_feed(d.pred_opt().unwrap(), rss).is_err());
    }
    #[test]
    fn astronomy_rejects_redirect_to_another_day_and_skips_video() {
        let day = Date::from_ymd_opt(2026, 12, 21).unwrap();
        let body = r#"<main><h1>A &amp; B</h1><iframe></iframe><table><tr><th>Date</th><td>December 21, 2026</td></tr></table></main>"#;
        assert!(nasa_html(day, body, "").unwrap().is_none());
        assert!(nasa_html(day.pred_opt().unwrap(), body, "").is_err());
        let article = body.replace(
            "<iframe></iframe>",
            r#"<a href="https://assets.science.nasa.gov/content/dam/science/star.jpg"></a>"#,
        );
        let photo = nasa_html(day, &article, "").unwrap().unwrap();
        assert_eq!(photo.title, "A & B");
        assert_eq!(photo.provider, Provider::Nasa);
        let rollover = body.replace(
            "<iframe></iframe>",
            r#"<img src="https://assets.science.nasa.gov/dynamicimage/assets/science/cds/apod/apod/2026/december/winter_ngc2264.jpg?w=864&amp;h=1282&amp;fit=clip">"#,
        );
        let interactive = nasa_html(day, &rollover, "https://apod.nasa.gov/apod/ap261221.html")
            .unwrap()
            .unwrap();
        assert_eq!(
            interactive.assets[0],
            "https://assets.science.nasa.gov/content/dam/science/cds/apod/apod/2026/december/winter_ngc2264.jpg"
        );
    }
    #[test]
    fn aapod_uses_publication_date_and_credits_the_photographer() {
        let d = Date::from_ymd_opt(2026, 5, 13).unwrap();
        let item = json!({"items":[{"publishOn":d.and_hms_opt(5,0,0).unwrap().and_utc().timestamp_millis(),
            "body":"<p>Copyright: Artist</p><p>Date image was taken: March</p>","assetUrl":"https://images.squarespace-cdn.com/sky.jpg",
            "originalSize":"4096x3072","fullUrl":"/blog/night","title":"Night Sky"}]});
        let photo = aapod(d, &item).unwrap().unwrap();
        assert_eq!(photo.credit, "Artist");
        assert_eq!(photo.dimensions, Some((4096, 3072)));
        assert!(aapod(d.pred_opt().unwrap(), &item).unwrap().is_none());
    }
    #[test]
    fn earth_never_repeats_a_stale_item() {
        let day = Date::from_ymd_opt(2026, 12, 18).unwrap();
        let t = day.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        assert_eq!(earth_check(day, t), t + 22500);
        assert_eq!(earth_check(day, t + 22500), t + 65700);
        assert_eq!(earth_check(day, t + 65700), 0);
        let rss = r#"<item><title>Earth</title><link>https://science.nasa.gov/earth/</link><pubDate>Fri, 18 Dec 2026 05:01:00 +0000</pubDate><img src="https://assets.science.nasa.gov/content/dam/science/esd/eo/images/test.jpg"><a href="https://assets.science.nasa.gov/content/dam/science/esd/eo/images/test_lrg.jpg"></a></item>"#;
        assert!(earth(day, rss).unwrap().unwrap().assets[0].ends_with("test_lrg.jpg"));
        assert!(earth(day.succ_opt().unwrap(), rss).unwrap().is_none());
    }
    #[test]
    fn commons_only_uses_public_image_hosts() {
        let mut data = json!({"image":{"title":"File:Blue_lake.jpg","image":{"source":"https://upload.wikimedia.org/Blue_lake.jpg","width":3000,"height":2000},
            "thumbnail":{"source":"https://upload.wikimedia.org/preview.jpg"},"artist":{"text":"Artist"},"license":{"type":"CC BY 4.0"},"file_page":"https://commons.wikimedia.org/wiki/File:Blue_lake.jpg"}});
        let photo = wikimedia_json(today(), &data.to_string()).unwrap().unwrap();
        assert_eq!(photo.title, "Blue lake");
        assert_eq!(photo.credit, "Artist · CC BY 4.0");
        data["image"]["image"]["source"] =
            json!("https://upload.wikimedia.org.example.com/Blue_lake.jpg");
        assert!(wikimedia_json(today(), &data.to_string()).is_err());
        let past = Date::from_ymd_opt(2025, 1, 1).unwrap();
        assert!(wikimedia_json(past, r#"{"tfa":{}}"#).unwrap().is_none());
    }
}
