// Providers with an editorial calendar use the exact date. Collection picks
// rotate by calendar day, with the original source and photographer preserved.
use super::{Provider, get, plain_text, source_url};
use crate::{bing::Photo, config};
use anyhow::{Context, Result, bail, ensure};
use chrono::{Datelike, NaiveDate as Date};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    sync::Mutex,
};

#[derive(Default)]
pub(super) struct SessionCache {
    inaturalist_months: HashMap<(i32, u32), Value>,
    met_objects: Option<Vec<u64>>,
}

fn json(http: &crate::net::Client, url: &str) -> Result<Value> {
    Ok(serde_json::from_str(&get(http, url)?)?)
}
fn field<'a>(v: &'a Value, name: &str) -> Result<&'a str> {
    v[name]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .with_context(|| format!("Missing {name}"))
}
fn position(day: Date, n: usize) -> usize {
    day.num_days_from_ce().rem_euclid(n as i32) as usize
}
fn file_ok(src: &str) -> bool {
    let path = src.split('?').next().unwrap().to_ascii_lowercase();
    [".jpg", ".jpeg", ".png"]
        .iter()
        .any(|ext| path.ends_with(ext))
}
fn photo(
    p: Provider,
    day: Date,
    title: String,
    credit: String,
    page: String,
    assets: [String; 2],
    dimensions: Option<(u32, u32)>,
) -> Result<Photo> {
    ensure!(file_ok(&assets[0]), "No JPEG or PNG original");
    ensure!(!title.is_empty() && !credit.is_empty(), "Missing credits");
    Ok(Photo {
        provider: p,
        day,
        id: p.id(day),
        title,
        credit,
        page,
        dimensions,
        regions: vec![],
        assets: assets.into(),
    })
}

// All Commons-backed channels use the original file record to check licensing.
// Keep MediaWiki API traffic serial and do not accept arbitrary download hosts.
static COMMONS: Mutex<()> = Mutex::new(());
// Serialize Openverse search calls and retry backoff file access across channels.
static OPENVERSE: Mutex<()> = Mutex::new(());
static PICKS_LOCK: Mutex<()> = Mutex::new(());

fn query(http: &crate::net::Client, site: &str, params: &[(&str, &str)]) -> Result<Value> {
    let _guard = COMMONS.lock().unwrap_or_else(|e| e.into_inner());
    let mut url = url::Url::parse(site)?;
    url.query_pairs_mut().extend_pairs(params);
    json(http, url.as_str())
}
fn commons_details(http: &crate::net::Client, kind: &str, key: &str) -> Result<Value> {
    query(
        http,
        "https://commons.wikimedia.org/w/api.php",
        &[
            ("action", "query"),
            ("format", "json"),
            ("prop", "imageinfo"),
            ("iiprop", "url|size|extmetadata"),
            (
                "iiextmetadatafilter",
                "LicenseShortName|Artist|LicenseUrl|Restrictions",
            ),
            ("iiurlwidth", "960"),
            (kind, key),
        ],
    )
}
fn commons_picture(row: &Value, p: Provider, day: Date) -> Result<Photo> {
    let info = &row["imageinfo"][0];
    let meta = &info["extmetadata"];
    let license = field(&meta["LicenseShortName"], "value")?;
    let lower = license.to_ascii_lowercase();
    let free = matches!(lower.as_str(), "cc0" | "public domain" | "pd" | "cc0 1.0");
    let attribution = lower.starts_with("cc by ") || lower.starts_with("cc by-sa ");
    ensure!(
        free || (p == Provider::Wikipedia && attribution),
        "No compatible license"
    );
    ensure!(
        meta["Restrictions"]["value"]
            .as_str()
            .unwrap_or("")
            .is_empty(),
        "Additional usage restrictions"
    );
    let src = source_url(field(info, "url")?, &["upload.wikimedia.org"])?;
    let preview = source_url(
        field(info, "thumburl")?,
        &["upload.wikimedia.org", "thumb.wikimedia.org"],
    )?;
    let page = source_url(field(info, "descriptionurl")?, &["commons.wikimedia.org"])?;
    let width = u32::try_from(info["width"].as_u64().context("Missing width")?)?;
    let height = u32::try_from(info["height"].as_u64().context("Missing height")?)?;
    let artist = plain_text(meta["Artist"]["value"].as_str().unwrap_or("See file page"));
    let title = field(row, "title")?.trim_start_matches("File:");
    let title = title
        .rsplit_once('.')
        .map_or(title, |s| s.0)
        .replace('_', " ");
    photo(
        p,
        day,
        title,
        format!("{artist} · {license} · Wikimedia Commons"),
        page,
        [src, preview],
        Some((width, height)),
    )
}
fn named_commons(
    http: &crate::net::Client,
    p: Provider,
    day: Date,
    name: &str,
) -> Result<Option<Photo>> {
    if !file_ok(name) || name.contains('|') {
        return Ok(None);
    }
    let data = commons_details(http, "titles", name)?;
    let row = data["query"]["pages"]
        .as_object()
        .and_then(|v| v.values().next())
        .context("File record unavailable")?;
    if row.get("missing").is_some() {
        return Ok(None);
    }
    Ok(commons_picture(row, p, day).ok())
}
fn wikipedia(http: &crate::net::Client, day: Date) -> Result<Option<Photo>> {
    let template = format!("Template:POTD/{day}");
    let result = query(
        http,
        "https://en.wikipedia.org/w/api.php",
        &[
            ("action", "parse"),
            ("page", &template),
            ("format", "json"),
            ("prop", "images"),
        ],
    )?;
    if result["error"]["code"] == "missingtitle" {
        return Ok(None);
    }
    let item = &result["parse"];
    ensure!(item["title"] == template, "Wrong Wikipedia date");
    // MediaWiki returns template images alphabetically; skip SVG/icon assets to
    // reach the actual featured still photograph.
    let Some(name) = item["images"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find(|n| file_ok(n))
    else {
        return Ok(None);
    };
    named_commons(http, Provider::Wikipedia, day, &format!("File:{name}"))
}
fn openart(http: &crate::net::Client, day: Date) -> Result<Option<Photo>> {
    let calendar = format!("https://openartarchive.com/werk-des-tages/?tag={day}");
    let html = match get(http, &calendar) {
        Ok(h) => h,
        Err(e) => {
            if let Some(ureq::Error::Status(404, _)) = e.downcast_ref::<ureq::Error>() {
                return Ok(None);
            }
            return Err(e);
        }
    };
    // Follow only the selected work. Do not import archive lists or descriptions.
    if !html.contains(&format!("rel=\"canonical\" href=\"{calendar}\"")) {
        return Ok(None);
    }
    let path = html
        .split("href=\"")
        .skip(1)
        .filter_map(|s| s.split_once('"').map(|v| v.0))
        .find(|v| v.starts_with("/werke/") && v.ends_with(".html"))
        .context("Missing artwork link")?;
    let work = get(http, &format!("https://openartarchive.com{path}"))?;
    let Some((_, file)) = work.split_once("https://commons.wikimedia.org/wiki/File:") else {
        return Ok(None);
    };
    let name = file.split('"').next().unwrap();
    let decoded =
        url::form_urlencoded::parse(format!("file={}", name.replace('+', "%2B")).as_bytes())
            .next()
            .map(|(_, v)| v.into_owned())
            .context("Invalid file title")?;
    named_commons(http, Provider::OpenArt, day, &format!("File:{decoded}"))
}

// Keep a small date-to-ID cache for date-based collection picks so revisiting
// a date remains stable even as catalog rankings change.
fn remembered_id(p: Provider, d: Date) -> Option<u64> {
    let _guard = PICKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let id = config::read::<BTreeMap<Date, u64>>(&config::root().join(format!("picks-{p:?}.json")))
        .ok()?;
    id.get(&d).copied()
}
fn remember_id(p: Provider, d: Date, id: u64) {
    let _guard = PICKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let name = format!("picks-{p:?}.json");
    let mut ids: BTreeMap<Date, u64> = config::get(&name);
    if ids.insert(d, id) == Some(id) {
        return;
    }
    while ids.len() > 400 {
        ids.pop_first();
    }
    let _ = config::put(&name, &ids);
}
fn has_word(haystack: &str, needle: &str) -> bool {
    if needle.contains(' ') {
        return haystack.contains(needle);
    }
    haystack
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w == needle || w.strip_suffix('s') == Some(needle))
}
fn search_ids(data: &Value, term: &str) -> Vec<u64> {
    let mut ids = vec![];
    for row in data["results"].as_array().into_iter().flatten() {
        let title = row["title"].as_str().unwrap_or("").to_lowercase();
        if row["source"] != "wikimedia"
            || !matches!(row["license"].as_str(), Some("cc0" | "pdm"))
            || row["width"].as_u64().unwrap_or_default() < 3840
            || row["height"].as_u64().unwrap_or_default() < 2160
            || !has_word(&title, term)
            || !file_ok(row["url"].as_str().unwrap_or(""))
            || [
                "museum",
                "illustration",
                "logo",
                "airport",
                "headquarters",
                "map of",
                "drawing",
                "painting",
                "skeleton",
                "statue",
                "poster",
                "sculpture",
                "zoo sign",
                "diagram",
                "diagramme",
                "bronze",
                "cartoon",
                "low poly",
                "aircraft",
                "squadron",
                "football",
                "baseball",
                "basketball",
                "stadium",
                "team",
                "university",
                "mascot",
                "military",
                "airplane",
                "vehicle",
                "insignia",
                "emblem",
                "collage",
                "nga ",
                "engraving",
                "etching",
                "lithograph",
                "watercolor",
                "published 1",
                "mound,",
                "estuary",
                "cruise",
                "plaque",
                "gravestone",
                "postcard",
                "stamp",
                "specimen",
                "taxidermy",
                "fossil",
                "herbarium",
                "exhibition",
                "interior",
                "plate ",
                "woodcut",
            ]
            .iter()
            .any(|x| title.contains(x))
        {
            continue;
        }
        if let Some(id) = row["foreign_landing_url"]
            .as_str()
            .and_then(|s| s.strip_prefix("https://commons.wikimedia.org/w/index.php?curid="))
            .and_then(|s| s.parse::<u64>().ok())
        {
            ids.push(id);
        }
    }
    ids
}
fn openverse_search(http: &crate::net::Client, url: &str) -> Option<Value> {
    // Anonymous searches share a quota. Serialize across channels, respect 429
    // across date ranges and future launches, and fall back to the reserve list.
    let _guard = OPENVERSE.lock().unwrap_or_else(|e| e.into_inner());
    let now = chrono::Utc::now().timestamp();
    let file = "openverse-retry.json";
    if config::get::<i64>(file) > now {
        return None;
    }
    match json(http, url) {
        Ok(data) => Some(data),
        Err(error) => {
            if let Some(ureq::Error::Status(429, response)) = error.downcast_ref::<ureq::Error>() {
                let delay = response
                    .header("Retry-After")
                    .and_then(|v| v.parse::<i64>().ok())
                    .unwrap_or(3600)
                    .clamp(60, 86400);
                let _ = config::put(file, &(now + delay));
            }
            None
        }
    }
}
fn openverse(http: &crate::net::Client, p: Provider, day: Date) -> Result<Option<Photo>> {
    let (terms, reserve): (&[&str], &[u64]) = match p {
        Provider::OvNature => (
            &[
                "waterfall",
                "valley",
                "mountain",
                "lake",
                "glacier",
                "canyon",
                "forest",
                "coastline",
                "sunrise",
                "beach",
                "landscape",
                "fjord",
                "meadow",
                "sunset",
                "volcano",
                "river",
                "desert",
                "cliff",
                "aurora",
                "highlands",
            ],
            &[
                21067787, 70633758, 77370294, 34954757, 77370293, 52271031, 148413349,
            ],
        ),
        Provider::OvWildlife => (
            &[
                "kingfisher",
                "leopard",
                "cheetah",
                "hummingbird",
                "heron",
                "puffin",
                "giraffe",
                "zebra",
                "eagle",
                "pelican",
                "penguin",
                "owl",
                "bison",
                "flamingo",
                "fox",
                "deer",
                "tiger",
                "elephant",
                "dolphin",
                "squirrel",
            ],
            &[147827202, 66264377, 7212179, 79860258, 144067958],
        ),
        Provider::OvCities => (
            &[
                "skyline",
                "skyscrapers",
                "cityscape",
                "downtown",
                "bridge",
                "harbor",
                "cathedral",
                "waterfront",
                "boulevard",
                "castle",
                "citadel",
                "plaza",
                "lighthouse",
                "promenade",
                "viaduct",
                "old town",
            ],
            &[163897791, 59053766, 155034983, 150700866, 47302203],
        ),
        _ => unreachable!(),
    };
    let mut candidates = Vec::new();
    if let Some(id) = remembered_id(p, day) {
        candidates.push(id);
    } else {
        let term = terms[position(day, terms.len())];
        let encoded = url::form_urlencoded::byte_serialize(term.as_bytes()).collect::<String>();
        let url = format!(
            "https://api.openverse.org/v1/images/?q={encoded}&license=cc0,pdm&aspect_ratio=wide&size=large&page_size=20&source=wikimedia"
        );
        if let Some(data) = openverse_search(http, &url) {
            candidates = search_ids(&data, term);
            if !candidates.is_empty() {
                let start = position(day, candidates.len());
                candidates.rotate_left(start);
                candidates.truncate(4);
            }
        }
    }
    let start = position(day, reserve.len());
    for &id in reserve.iter().cycle().skip(start).take(3) {
        if !candidates.contains(&id) {
            candidates.push(id)
        }
    }
    let ids = candidates
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join("|");
    let data = commons_details(http, "pageids", &ids)?;
    for id in candidates {
        let row = &data["query"]["pages"][id.to_string()];
        if let Ok(pic) = commons_picture(row, p, day)
            && pic
                .dimensions
                .is_some_and(|(w, h)| w >= 3840 && h >= 2160 && w > h)
        {
            remember_id(p, day, id);
            return Ok(Some(pic));
        }
    }
    bail!("No verified public-domain image")
}

// Verified reserve records in the public museum catalogs used as a deterministic
// fallback when live catalog browsing is unavailable.
const MET: &[u64] = &[
    436524, 437094, 436880, 436526, 436882, 436838, 437095, 436527, 436840, 437102, 436528, 436875,
    436530, 437103, 436879, 436890, 437096, 436889, 436525, 436532, 437097, 436883, 436884, 436845,
    437093, 436839, 437098, 436533, 436899, 437099, 436877, 436868, 436892, 436866, 437142, 436529,
    436870, 437092, 436896, 437101,
];
const CLEVELAND: &[u64] = &[
    141639, 92936, 150100, 136510, 172815, 146148, 134072, 149112, 115405, 148365, 143602, 84745,
    151904, 84731, 145148, 93014, 140408, 122351, 150968, 140324, 125234, 135185, 106088, 147017,
    140078, 314484, 128392, 136911, 147411, 314442, 171296, 135428, 160938, 144431, 136285, 139816,
    173316, 153231, 140446, 314450, 121343, 140153, 140157, 110180, 149770, 136666, 152451, 170235,
    125249, 140344,
];
fn met_record(day: Date, item: &Value) -> Result<Photo> {
    ensure!(item["isPublicDomain"] == true, "No public-domain image");
    let url = |key| source_url(field(item, key)?, &["images.metmuseum.org"]);
    let artist = item["artistDisplayName"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown artist");
    photo(
        Provider::Met,
        day,
        field(item, "title")?.into(),
        format!("{artist} · The Met · CC0"),
        source_url(
            field(item, "objectURL")?,
            &["www.metmuseum.org", "metmuseum.org"],
        )?,
        [url("primaryImage")?, url("primaryImageSmall")?],
        None,
    )
}
fn cleveland_record(day: Date, item: &Value) -> Result<Photo> {
    ensure!(item["share_license_status"] == "CC0", "No CC0 image");
    let original = &item["images"]["print"];
    let url =
        |image: &Value| source_url(field(image, "url")?, &["openaccess-cdn.clevelandart.org"]);
    let artist = item["creators"][0]["name"]
        .as_str()
        .or_else(|| item["creators"][0]["description"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown artist");
    photo(
        Provider::Cleveland,
        day,
        field(item, "title")?.into(),
        format!("{artist} · Cleveland Museum of Art · CC0"),
        source_url(
            field(item, "url")?,
            &["clevelandart.org", "www.clevelandart.org"],
        )?,
        [url(original)?, url(&item["images"]["web"])?],
        Some((
            field(original, "width")?.parse()?,
            field(original, "height")?.parse()?,
        )),
    )
}
fn met(http: &crate::net::Client, day: Date, session: &mut SessionCache) -> Result<Option<Photo>> {
    let fetch_one = |id: u64| {
        json(
            http,
            &format!("https://collectionapi.metmuseum.org/public/collection/v1/objects/{id}"),
        )
        .and_then(|r| met_record(day, &r))
    };
    if let Some(id) = remembered_id(Provider::Met, day)
        && let Ok(item) = fetch_one(id)
    {
        return Ok(Some(item));
    }
    // Browse the full European Paintings catalog (~2,600 works) before falling back to reserve.
    if session.met_objects.is_none()
        && let Ok(data) = json(
            http,
            "https://collectionapi.metmuseum.org/public/collection/v1/objects?departmentIds=11",
        )
        && let Some(arr) = data["objectIDs"].as_array()
    {
        let ids: Vec<u64> = arr.iter().filter_map(Value::as_u64).collect();
        if !ids.is_empty() {
            session.met_objects = Some(ids);
        }
    }
    if let Some(ids) = &session.met_objects {
        let step = 37usize;
        let base = (position(day, ids.len()) * step) % ids.len();
        for offset in 0..4 {
            let id = ids[(base + offset * 7) % ids.len()];
            if let Ok(item) = fetch_one(id) {
                remember_id(Provider::Met, day, id);
                return Ok(Some(item));
            }
        }
    }
    for &id in MET.iter().cycle().skip(position(day, MET.len())).take(3) {
        if let Ok(item) = fetch_one(id) {
            remember_id(Provider::Met, day, id);
            return Ok(Some(item));
        }
    }
    bail!("No open-access museum image available")
}

fn cleveland(http: &crate::net::Client, day: Date) -> Result<Option<Photo>> {
    let fetch_one = |id: u64| {
        json(
            http,
            &format!("https://openaccess-api.clevelandart.org/api/artworks/{id}?fields=id,title,url,images,creators,share_license_status"),
        )
        .and_then(|r| cleveland_record(day, &r["data"]))
    };
    if let Some(id) = remembered_id(Provider::Cleveland, day)
        && let Ok(item) = fetch_one(id)
    {
        return Ok(Some(item));
    }
    // Deterministically sample across thousands of CC0 paintings in the open-access catalog.
    let skip = (position(day, 3200) * 17) % 3200;
    let query_url = format!(
        "https://openaccess-api.clevelandart.org/api/artworks/?cc0=1&has_image=1&type=Painting&limit=8&skip={skip}&fields=id,title,url,images,creators,share_license_status"
    );
    if let Ok(data) = json(http, &query_url)
        && let Some(rows) = data["data"].as_array()
    {
        // Prefer landscape paintings >= 1920px wide when available, else first qualifying CC0 painting.
        let mut fallback = None;
        for row in rows {
            if let Ok(item) = cleveland_record(day, row) {
                let id = row["id"].as_u64();
                let wide = item.dimensions.is_some_and(|(w, h)| w >= 1920 && w >= h);
                if wide {
                    if let Some(id) = id {
                        remember_id(Provider::Cleveland, day, id);
                    }
                    return Ok(Some(item));
                }
                if fallback.is_none() {
                    fallback = Some((id, item));
                }
            }
        }
        if let Some((id, item)) = fallback {
            if let Some(id) = id {
                remember_id(Provider::Cleveland, day, id);
            }
            return Ok(Some(item));
        }
    }
    for &id in CLEVELAND
        .iter()
        .cycle()
        .skip(position(day, CLEVELAND.len()))
        .take(3)
    {
        if let Ok(item) = fetch_one(id) {
            remember_id(Provider::Cleveland, day, id);
            return Ok(Some(item));
        }
    }
    bail!("No open-access museum image available")
}

// Carol M. Highsmith photographs in the Library of Congress Free to Use
// and Reuse collections (Main Streets, Bridges, Skyscrapers, Architecture).
const STREETS: &[(u32, &str)] = &[
    (44338, "Rail tracks on Main Street, Commerce"),
    (12950, "Dallas skyline at dusk"),
    (21132, "Golden Gate Bridge, San Francisco"),
    (62911, "Downtown Miami"),
    (17837, "Denver skyline"),
    (45714, "Downtown Portland, Maine"),
    (68307, "Gatlinburg street scene"),
    (57218, "Boston from above"),
    (15271, "Waikiki Beach, Honolulu"),
    (24514, "Los Angeles City Hall"),
    (33513, "Crested Butte"),
    (56507, "Comcast Center, Philadelphia"),
    (42152, "Cincinnati and the Roebling Bridge"),
    (64908, "Looking up Main Street"),
    (64437, "Commercial Street"),
    (62973, "The glass observation deck"),
    (18607, "Woolworth Building, New York"),
    (52736, "Brutalist city architecture"),
    (18069, "Chicago skyline at dusk"),
    (65426, "Mid-Continent Tower"),
    (63781, "Lexington Financial Center"),
    (30534, "Meyerson Symphony Center"),
    (15571, "Johnson Wax Building, Racine"),
    (12845, "Carpenter Center, Richmond"),
    (12996, "Price Tower, Bartlesville"),
    (27700, "Frost Bank Tower, Austin"),
    (39359, "Steam train crossing the bridge"),
    (15475, "Westfir Covered Bridge"),
];
fn library(day: Date) -> Result<Photo> {
    let (id, title) = STREETS[position(day, STREETS.len())];
    let root = format!(
        "https://tile.loc.gov/image-services/iiif/service:pnp:highsm:{}:{id}/full",
        id / 100 * 100
    );
    photo(
        Provider::Library,
        day,
        title.into(),
        "Carol M. Highsmith · Library of Congress · Free to Use and Reuse".into(),
        format!("https://www.loc.gov/resource/highsm.{id}/"),
        [
            format!("{root}/full/0/default.jpg"),
            format!("{root}/!960,720/0/default.jpg"),
        ],
        None,
    )
}

fn library_available(http: &crate::net::Client, day: Date) -> Result<Option<Photo>> {
    let mut item = library(day)?;
    let id = STREETS[position(day, STREETS.len())].0;
    // Some catalog records have only a digitized viewing copy. Keep the
    // same record, title and attribution and advertise its true dimensions.
    let view = format!(
        "https://tile.loc.gov/storage-services/service/pnp/highsm/{}/{id}v.jpg",
        id / 100 * 100
    );
    let missing = |error: &anyhow::Error| {
        matches!(
            error.downcast_ref::<ureq::Error>(),
            Some(ureq::Error::Status(404 | 410, _))
        )
    };
    let dims = match crate::bing::probe_result(http, &item.assets[0]) {
        Ok(dims) => {
            item.assets.push(view);
            dims
        }
        Err(err) if missing(&err) => match crate::bing::probe_result(http, &view) {
            Ok(dims) => {
                item.assets = vec![view.clone(), view];
                dims
            }
            Err(error) if missing(&error) => return Ok(None),
            Err(error) => return Err(error),
        },
        Err(err) => return Err(err),
    };
    item.dimensions = Some(dims);
    Ok(Some(item))
}

fn wildlife_photo(day: Date, entry: &Value) -> Option<Photo> {
    let selected = entry["photos"].as_array()?.iter().find(|pic| {
        let size = &pic["original_dimensions"];
        let w = size["width"].as_u64().unwrap_or(0);
        let h = size["height"].as_u64().unwrap_or(0);
        pic["license_code"] == "cc0" && pic["hidden"] != true && w >= 1280 && h >= 720 && w > h
    })?;
    let url = source_url(
        selected["url"].as_str()?,
        &["inaturalist-open-data.s3.amazonaws.com"],
    )
    .ok()?;
    let (base, suffix) = url.rsplit_once("/square.")?;
    if !["jpg", "jpeg", "png"].contains(&suffix) {
        return None;
    }
    let size = &selected["original_dimensions"];
    let user = entry["user"]["login"].as_str()?;
    // Prefer English common name from taxon metadata so non-Latin species_guess
    // strings still render cleanly, falling back to species_guess then scientific name.
    let title = entry["taxon"]["preferred_common_name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            entry["species_guess"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            entry["taxon"]["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })?;
    photo(
        Provider::Inaturalist,
        day,
        title.into(),
        format!("@{user} · iNaturalist · CC0"),
        source_url(
            entry["uri"].as_str()?,
            &["www.inaturalist.org", "inaturalist.org"],
        )
        .ok()?,
        [
            format!("{base}/original.{suffix}"),
            format!("{base}/large.{suffix}"),
        ],
        Some((
            u32::try_from(size["width"].as_u64()?).ok()?,
            u32::try_from(size["height"].as_u64()?).ok()?,
        )),
    )
    .ok()
}
fn wildlife(
    http: &crate::net::Client,
    day: Date,
    session: &mut SessionCache,
) -> Result<Option<Photo>> {
    // Use a completed month to avoid depending on observations made today.
    let end = day
        .with_day(1)
        .unwrap()
        .pred_opt()
        .context("Date out of range")?;
    let start = end.with_day(1).unwrap();
    let month_key = (start.year(), start.month());
    let result = if let Some(cached) = session.inaturalist_months.get(&month_key) {
        cached
    } else {
        let fields = "id,uri,species_guess,taxon.preferred_common_name,taxon.name,user.login,photos.id,photos.license_code,photos.url,photos.original_dimensions.width,photos.original_dimensions.height,photos.hidden";
        let url = format!(
            "https://api.inaturalist.org/v2/observations?quality_grade=research&photo_license=cc0&order_by=votes&per_page=100&iconic_taxa=Aves,Mammalia&d1={start}&d2={end}&locale=en&fields={fields}"
        );
        let fetched = json(http, &url)?;
        session
            .inaturalist_months
            .entry(month_key)
            .or_insert(fetched)
    };
    let choices: Vec<_> = result["results"]
        .as_array()
        .context("Missing observations")?
        .iter()
        .filter_map(|r| wildlife_photo(day, r))
        .collect();
    if choices.is_empty() {
        return Ok(None);
    }
    let index = remembered_id(Provider::Inaturalist, day)
        .and_then(|id| {
            choices
                .iter()
                .position(|p| p.page.ends_with(&format!("/{id}")))
        })
        .unwrap_or_else(|| position(day, choices.len()));
    let selected = choices.into_iter().nth(index).unwrap();
    if let Some(id) = selected
        .page
        .rsplit('/')
        .next()
        .and_then(|v| v.parse().ok())
    {
        remember_id(Provider::Inaturalist, day, id);
    }
    Ok(Some(selected))
}

pub(super) fn daily(
    http: &crate::net::Client,
    day: Date,
    p: Provider,
    session: &mut SessionCache,
) -> Result<Option<Photo>> {
    match p {
        Provider::Wikipedia => wikipedia(http, day),
        Provider::OpenArt => openart(http, day),
        Provider::OvNature | Provider::OvWildlife | Provider::OvCities => openverse(http, p, day),
        Provider::Inaturalist => wildlife(http, day, session),
        Provider::Library => library_available(http, day),
        Provider::Met => met(http, day, session),
        Provider::Cleveland => cleveland(http, day),
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const DAY: Date = Date::from_ymd_opt(2026, 12, 22).unwrap();

    #[test]
    fn commons_license_and_original_host_are_checked_again() {
        let mut row = json!({"title":"File:Open_lake.png","imageinfo":[{
            "url":"https://upload.wikimedia.org/lake.png","thumburl":"https://upload.wikimedia.org/thumb/lake.png",
            "descriptionurl":"https://commons.wikimedia.org/wiki/File:Open_lake.png","width":5000,"height":2600,
            "extmetadata":{"Artist":{"value":"<b>Artist</b>"},"LicenseShortName":{"value":"CC BY-SA 4.0"}}}]});
        let parse = |p, r: &Value| commons_picture(r, p, DAY);
        let photo = parse(Provider::Wikipedia, &row).unwrap();
        assert!(photo.credit.contains("Artist · CC BY-SA 4.0"));
        assert_eq!(photo.title, "Open lake");
        assert!(parse(Provider::OpenArt, &row).is_err());
        assert!(parse(Provider::OvNature, &row).is_err());
        row["imageinfo"][0]["extmetadata"]["LicenseShortName"]["value"] = json!("Public domain");
        assert!(parse(Provider::OpenArt, &row).is_ok());
        row["imageinfo"][0]["extmetadata"]["Restrictions"]["value"] = json!("other rights");
        assert!(parse(Provider::OvNature, &row).is_err());
        row["imageinfo"][0]["extmetadata"]["Restrictions"]["value"] = json!("");
        row["imageinfo"][0]["url"] = json!("https://upload.wikimedia.org.example.org/a.png");
        assert!(parse(Provider::OvNature, &row).is_err());
    }
    #[test]
    fn openverse_rejects_unrelated_undersized_or_restricted_results() {
        let mut item = json!({"source":"wikimedia","url":"https://upload.wikimedia.org/bird.jpg",
             "title":"An eagle in flight","license":"cc0","width":3840,"height":2160,
             "foreign_landing_url":"https://commons.wikimedia.org/w/index.php?curid=111"});
        let valid = |item: &Value| search_ids(&json!({"results":[item]}), "eagle");
        assert_eq!(valid(&item), vec![111]);
        for (key, value) in [
            ("title", json!("Eagle sculpture")),
            (
                "title",
                json!("Wood Ibis and Flamingo, published 1808, NGA 73722"),
            ),
            ("title", json!("Elk Mound, Wisconsin")),
            ("title", json!("Jurassic Coast Cruise - Otter Estuary")),
            ("license", json!("by")),
            ("width", json!(1920)),
            ("source", json!("other")),
            ("url", json!("file.svg")),
        ] {
            let before = item[key].take();
            item[key] = value;
            assert!(valid(&item).is_empty());
            item[key] = before;
        }
    }
    #[test]
    fn wildlife_only_accepts_qualifying_individual_photos() {
        let mut obs = json!({"user":{"login":"observer"},"species_guess":"Свиристель","taxon":{"preferred_common_name":"Bohemian Waxwing","name":"Bombycilla garrulus"},"license_code":"cc0","uri":"https://www.inaturalist.org/observations/42",
            "photos":[{"url":"https://inaturalist-open-data.s3.amazonaws.com/photos/7/square.jpg","original_dimensions":{"width":2048,"height":1585},"license_code":"cc-by"}]});
        assert!(wildlife_photo(DAY, &obs).is_none());
        obs["photos"][0]["license_code"] = json!("cc0");
        let p = wildlife_photo(DAY, &obs).unwrap();
        assert_eq!(p.title, "Bohemian Waxwing");
        assert!(p.assets[0].ends_with("/original.jpg"));
        assert!(p.assets[1].ends_with("/large.jpg"));
        obs["photos"][0]["hidden"] = json!(true);
        assert!(wildlife_photo(DAY, &obs).is_none());
    }
    #[test]
    fn museum_records_require_open_access_and_download_originals() {
        let mut met = json!({"title":"Oleanders","objectURL":"https://www.metmuseum.org/art/collection/search/436524",
            "primaryImage":"https://images.metmuseum.org/orig.jpg","primaryImageSmall":"https://images.metmuseum.org/small.jpg"});
        assert!(met_record(DAY, &met).is_err());
        met["isPublicDomain"] = json!(true);
        assert!(met_record(DAY, &met).unwrap().assets[0].ends_with("/orig.jpg"));
        let mut cma = json!({"title":"Lake","url":"https://www.clevelandart.org/art/1","images":{
            "print":{"width":"3800","height":"2450","url":"https://openaccess-cdn.clevelandart.org/original.jpg"},
            "web":{"url":"https://openaccess-cdn.clevelandart.org/preview.jpg"}}});
        assert!(cleveland_record(DAY, &cma).is_err());
        cma["share_license_status"] = json!("CC0");
        assert_eq!(
            cleveland_record(DAY, &cma).unwrap().dimensions,
            Some((3800, 2450))
        );
    }
    #[test]
    fn library_selects_a_different_highsmith_record_each_day() {
        let photo = library(DAY).unwrap();
        assert!(photo.assets[0].contains("/full/full/"));
        assert_ne!(
            photo.assets[0],
            library(DAY.pred_opt().unwrap()).unwrap().assets[0]
        );
        assert_eq!(photo.assets[0], library(DAY).unwrap().assets[0]);
    }
}
