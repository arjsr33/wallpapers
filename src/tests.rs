use super::*;
use crate::library::*;
use chrono::Duration;
use std::{fs, path::Path};

#[test]
fn default_is_inert() {
    let p = Plan::default();
    assert!(!p.enabled && !p.set_desktop && !p.auto_update && !p.tray);
    assert_eq!(
        (p.cap_mib, p.rotation_minutes, p.delete_after_days),
        (None, None, None)
    );
    assert_eq!(p.source_at(8), Source::Today);
}
#[test]
fn legacy_settings_and_bounds() {
    let folder = tempfile::tempdir().unwrap();
    let mut p: Plan = serde_json::from_value(serde_json::json!({
        "Folder":folder.path(),"Quality":"4k","Since":"2026-01-01","Enabled":true,
        "Source":"Month","Order":"Shuffle","RotationMinutes":12,"CustomDays":14,"SetDesktop":true
    }))
    .unwrap();
    assert!(p.valid() && p.enabled && p.set_desktop && !p.scheduled && !p.tray);
    assert_eq!(p.feeds, providers::Feeds::bing_only());
    assert_eq!(p.order, Order::Shuffle);
    assert_eq!(p.source_at(6), Source::Month);
    p.rotation_minutes = Some(0);
    assert!(!p.valid());
    p.rotation_minutes = Some(1441);
    assert!(!p.valid());
    p.rotation_minutes = None;
    p.cap_mib = Some(0);
    assert!(!p.valid());
    p.cap_mib = None;
    p.delete_after_days = Some(3651);
    assert!(!p.valid());
}
#[test]
fn schedule_boundaries() {
    let p = Plan {
        source: Source::Week,
        scheduled: true,
        evening_source: Source::Favorites,
        ..Default::default()
    };
    for h in [0, 6, 19, 23] {
        assert_eq!(p.source_at(h), Source::Favorites);
    }
    for h in [7, 8, 18] {
        assert_eq!(p.source_at(h), Source::Week);
    }
    assert!(!Plan { morning: 21, ..p }.valid());
}
#[test]
fn dates_and_quality() {
    assert_eq!(
        bing::parse_date("20240229").unwrap(),
        bing::parse_date("2024-02-29").unwrap()
    );
    assert!(bing::parse_date("20260229").is_err());
    assert!(bing::matches_size("4k", (3840, 2160)));
    assert!(!bing::matches_size("4k", (3840, 1600)));
    assert!(!bing::matches_size("1080p", (3840, 2160)));
    assert!(bing::matches_size("1080x1920", (1080, 1920)));
    assert!(!bing::quality_ok("5000x3000"));
}
#[test]
fn jpeg_validation_and_existing_files() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("2025-03-01_en-US_Beach_1920x1080.jpg");
    image::RgbImage::new(1920, 1080).save(&file).unwrap();
    assert_eq!(bing::verified(&file, "1080p"), Some((1920, 1080)));
    assert_eq!(bing::verified(&file, "4k"), None);
    assert_eq!(key(&file), "bing:Beach");
    let photo = bing::Photo {
        provider: providers::Provider::Bing,
        page: String::new(),
        dimensions: None,
        day: bing::parse_date("2025-03-01").unwrap(),
        id: "Beach".into(),
        regions: vec!["en-US".into()],
        title: "".into(),
        credit: "".into(),
        assets: vec![],
    };
    let save = bing::Save {
        folder: d.path(),
        quality: "1080p",
        metadata: false,
        overwrite: false,
        regional: false,
        remaining: Some(0),
    };
    assert!(!save.run(&bing::client(), &photo, &|| true).unwrap().new);
    fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .unwrap()
        .set_len(12000)
        .unwrap();
    assert!(bing::verified(&file, "1080p").is_none());
}
#[test]
fn folder_ranges_and_exclusions() {
    let d = tempfile::tempdir().unwrap();
    let p = Plan {
        folder: d.path().into(),
        custom_days: 3,
        ..Default::default()
    };
    for age in [-1, 0, 2, 3, 6, 7, 29, 30] {
        fs::write(
            p.folder
                .join(format!("{}_test.jpg", today() - Duration::days(age))),
            b"test",
        )
        .unwrap();
    }
    fs::write(p.folder.join(".skip.jpg"), b"").unwrap();
    fs::create_dir(p.folder.join("skip.png")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(p.folder.join(".skip.jpg"), p.folder.join("link.jpg")).unwrap();
    let ledger = Ledger::default();
    let mut picks = Picks::default();
    for (source, n) in [
        (Source::Today, 0),
        (Source::Week, 4),
        (Source::Month, 6),
        (Source::Custom, 2),
        (Source::Folder, 8),
    ] {
        assert_eq!(
            playlist(&p, source, &ledger, &picks, today(), 0)
                .unwrap()
                .len(),
            n
        );
    }
    let all = playlist(&p, Source::Folder, &ledger, &picks, today(), 0).unwrap();
    picks.favorites.insert(key(&all[2]));
    picks.hidden.insert(key(&all[1]));
    assert_eq!(
        playlist(&p, Source::Favorites, &ledger, &picks, today(), 0).unwrap(),
        vec![all[2].clone()]
    );
    assert_eq!(
        playlist(&p, Source::Folder, &ledger, &picks, today(), 0)
            .unwrap()
            .len(),
        7
    );
    let p = Plan {
        order: Order::Shuffle,
        ..p
    };
    assert_eq!(
        playlist(&p, Source::Week, &ledger, &picks, today(), 7).unwrap(),
        playlist(&p, Source::Week, &ledger, &picks, today(), 7).unwrap()
    );
}
fn owned(path: &Path) -> Record {
    fs::write(path, b"sample").unwrap();
    Record {
        path: path.to_owned(),
        saved: now() - 86401,
        owned: true,
        day: today(),
        modified: stamp(path) as u64,
        hash: digest(path).unwrap(),
        ..Default::default()
    }
}
#[test]
fn cleanup_preserves_unowned_changed_and_starred_images() {
    let d = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let p = Plan {
        folder: d.path().to_path_buf(),
        delete_after_days: Some(1),
        ..Default::default()
    };
    let mut ledger = Ledger {
        records: (0..5)
            .map(|i| owned(&p.folder.join(format!("{i}.jpg"))))
            .collect(),
    };
    ledger
        .records
        .push(owned(&other.path().join("foreign.jpg")));
    ledger.records[1].owned = false;
    ledger.records[2].hash = "different".into();
    ledger.records[3].saved = now();
    let mut picks = Picks::default();
    picks.favorites.insert(key(&ledger.records[4].path));
    assert_eq!(ledger.expire(&p, &picks, &|| false).unwrap(), 0);
    assert_eq!(ledger.expire(&p, &picks, &|| true).unwrap(), 1);
    assert!(!ledger.records[0].path.exists());
    assert!(ledger.records[1..].iter().all(|r| r.path.exists()));
}
#[test]
fn process_ram() {
    let (current, peak) = platform::ram(std::process::id()).unwrap();
    assert!(current > 0 && peak >= current);
}

#[test]
fn rotation_sleeps_until_more_daily_photos_arrive() {
    let temp = tempfile::tempdir().unwrap();
    let plan = Plan {
        folder: temp.path().to_owned(),
        set_desktop: true,
        rotation_minutes: Some(5),
        quality: "1920x1080".into(),
        ..Default::default()
    };
    let mut ledger = Ledger::default();
    let mut picks = Picks::default();
    for n in 1..=2 {
        let path = plan
            .folder
            .join(format!("{}_Photo{n}_1920x1080.jpg", today()));
        if n == 1 {
            image::RgbImage::new(1920, 1080).save(&path).unwrap();
        } else {
            fs::copy(&ledger.records[0].path, &path).unwrap();
        }
        ledger.records.push(Record {
            path,
            quality: plan.quality.clone(),
            day: today(),
            ..Default::default()
        });
        assert_eq!(
            worker::next_rotation(&plan, 11, &ledger, &picks, 100, 110).unwrap(),
            if n == 1 { 0 } else { 400 }
        );
    }
    picks.hidden.insert(key(&ledger.records[0].path));
    assert_eq!(
        worker::next_rotation(&plan, 11, &ledger, &picks, 100, 110).unwrap(),
        0
    );
}

#[test]
fn provider_choices_and_file_identity() {
    use providers::{Feeds, Provider};
    let feeds = Feeds::parse("earth,nasa,commons").unwrap();
    assert!(!feeds.bing && !feeds.aapod && feeds.earth && feeds.nasa && feeds.wikimedia);
    assert!(Feeds::parse("unknown").is_err());
    assert_eq!(Provider::ALL.len(), 14);
    assert!(Provider::ALL.iter().all(|p| Feeds::default().enabled(*p)));
    assert_eq!(
        key(Path::new("2026-12-21_NASA-20261221_Original.jpg")),
        "nasa:NASA-20261221"
    );
    assert_eq!(
        key(Path::new(
            "2026-12-21_Wikimedia-20261221_Original_verified.png"
        )),
        "wikimedia:Wikimedia-20261221"
    );
}
#[test]
fn png_originals_are_checked_and_do_not_pass_as_jpeg() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("2026-12-21_NASA-20261221_Original.png");
    image::RgbImage::from_fn(600, 400, |x, y| {
        image::Rgb([(x * y) as u8, x as u8, y as u8])
    })
    .save(&f)
    .unwrap();
    assert_eq!(bing::verified_media(&f, "highest"), Some((600, 400)));
    assert!(bing::verified(&f, "highest").is_none() && bing::verified_media(&f, "4k").is_none());
    let file = fs::OpenOptions::new().write(true).open(&f).unwrap();
    file.set_len(file.metadata().unwrap().len() - 1).unwrap();
    assert!(bing::verified_media(&f, "original").is_none());
}

#[test]
fn old_daily_schedules_never_subscribe_to_new_feeds() {
    use providers::Feeds;
    let old: Plan = serde_json::from_str(r#"{"Enabled":true,"Feeds":{"bing":true,"nasa":true,"wikimedia":true,"aapod":true,"earth":true}}"#).unwrap();
    assert!(old.enabled);
    assert_eq!(
        old.feeds,
        Feeds::parse("bing,nasa,wikimedia,aapod2,earth").unwrap()
    );
    assert!(
        !old.feeds
            .intersect(Feeds::category_list("all").unwrap())
            .any()
    );
    assert_eq!(
        serde_json::from_str::<Plan>(r#"{"Enabled":true}"#)
            .unwrap()
            .feeds,
        Feeds::bing_only()
    );
}

#[test]
fn daily_categories_and_provider_filters_compose() {
    use providers::Feeds;
    let named = Feeds::parse("openverse,inaturalist,loc,met,cleveland,openart").unwrap();
    assert_eq!(Feeds::category_list("all").unwrap(), named);
    assert_eq!(
        Feeds::category_list("nature, Wildlife, cities,ART").unwrap(),
        named
    );
    let wildlife = Feeds::category_list("wildlife").unwrap();
    assert_eq!(wildlife, Feeds::parse("inaturalist,ovwildlife").unwrap());
    assert_eq!(
        wildlife.intersect(Feeds::parse("openverse").unwrap()),
        Feeds::parse("ovwildlife").unwrap()
    );
    assert!(!wildlife.intersect(Feeds::bing_only()).any());
    assert!(Feeds::category_list("art,").is_err());
    assert!(Feeds::parse("all,invalid").is_err());
    assert!(Feeds::category_list("space").is_err());
    let mut plan = Plan::default();
    plan.feeds = wildlife;
    let copy: Plan = serde_json::from_slice(&serde_json::to_vec(&plan).unwrap()).unwrap();
    assert!(!copy.enabled);
    assert_eq!(copy.feeds, wildlife);
}

#[test]
fn category_picks_have_distinct_ids_in_the_library() {
    use providers::Provider;
    let mut keys = std::collections::HashSet::new();
    for &p in Provider::ALL {
        let id = p.id(today());
        assert_eq!(Provider::for_id(&id), p);
        assert!(keys.insert(providers::photo_key(&id)));
        assert_ne!(p.id(today().pred_opt().unwrap()), id);
    }
}
