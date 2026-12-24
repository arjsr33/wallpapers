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
    let plan = Plan {
        feeds: wildlife,
        ..Plan::default()
    };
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

#[test]
fn provider_editorial_vs_collection_classification() {
    use providers::Provider;
    let editorial: Vec<_> = Provider::ALL
        .iter()
        .copied()
        .filter(|p| p.is_editorial())
        .collect();
    let collection: Vec<_> = Provider::ALL
        .iter()
        .copied()
        .filter(|p| !p.is_editorial())
        .collect();
    assert_eq!(editorial.len(), 7);
    assert_eq!(collection.len(), 7);
    assert!(Provider::Bing.is_editorial());
    assert!(Provider::OpenArt.is_editorial());
    assert!(!Provider::OvNature.is_editorial());
    assert!(!Provider::Met.is_editorial());
    assert!(!Provider::Cleveland.is_editorial());
    assert!(!Provider::Library.is_editorial());
    assert!(!Provider::Inaturalist.is_editorial());
}

#[test]
fn preferences_backward_compatibility_and_resolution_normalization() {
    let legacy: Preferences =
        serde_json::from_str(r#"{"Resolution":"1080p","SaveMetadata":true}"#).unwrap();
    assert_eq!(legacy.theme, Theme::Dark);
    assert!(!legacy.grid_view);
    assert!(!legacy.include_subfolders);
    assert!(legacy.save_metadata);
    assert_eq!(
        bing::normalize(&legacy.resolution.to_lowercase()),
        "1920x1080"
    );
    assert_eq!(bing::normalize("uhd"), "4k");
}

#[test]
fn cleanup_preview_and_hardened_safety_checks() {
    let d = tempfile::tempdir().unwrap();
    let missing_dir = d.path().join("unmounted");
    let p = Plan {
        folder: d.path().to_path_buf(),
        delete_after_days: Some(1),
        ..Default::default()
    };
    let ok_file = d.path().join("2026-12-01_NASA-20261201_Original.jpg");
    let fav_by_id = d.path().join("custom-name-favorite.jpg");
    let bad_hash = d.path().join("2026-12-01_BadHash_UHD.jpg");
    let edited = d.path().join("2026-12-01_Edited_UHD.jpg");
    let mut r_ok = owned(&ok_file);
    r_ok.id = "NASA-20261201".into();
    let mut r_fav = owned(&fav_by_id);
    r_fav.id = "Met-20261201".into();
    let mut r_bad_hash = owned(&bad_hash);
    r_bad_hash.hash = "short".into();
    let r_edited = owned(&edited);
    // Edit file content after recording ownership.
    fs::write(&edited, b"user-modified-bytes").unwrap();

    let mut ledger = Ledger {
        records: vec![r_ok, r_fav, r_bad_hash, r_edited],
    };
    #[cfg(unix)]
    {
        let target = d.path().join("real.jpg");
        let link = d.path().join("2026-12-01_Link_UHD.jpg");
        fs::write(&target, b"real-photo").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        ledger.records.push(Record {
            path: link,
            saved: now() - 86401,
            owned: true,
            day: today(),
            modified: stamp(&target) as u64,
            hash: digest(&target).unwrap(),
            ..Default::default()
        });
    }
    let mut picks = Picks::default();
    picks.favorites.insert(providers::photo_key("Met-20261201"));

    // Preview is strictly read-only and matches only the single safe candidate.
    let preview = ledger.eligible_for_expiry(&p, &picks, &|| true);
    assert_eq!(
        preview,
        Some((1, std::fs::metadata(&ok_file).unwrap().len()))
    );
    assert_eq!(ledger.eligible_for_expiry(&p, &picks, &|| false), None);
    assert!(ok_file.exists());

    // When the folder is temporarily missing/unmounted, ownership must NOT be dropped.
    let missing_plan = Plan {
        folder: missing_dir,
        ..p.clone()
    };
    assert_eq!(ledger.expire(&missing_plan, &picks, &|| true).unwrap(), 0);
    assert!(ledger.records[0].owned);

    // Real cleanup deletes ONLY ok_file and preserves all protected records.
    assert_eq!(ledger.expire(&p, &picks, &|| true).unwrap(), 1);
    assert!(!ok_file.exists());
    assert!(fav_by_id.exists());
    assert!(bad_hash.exists());
    assert!(edited.exists());
    #[cfg(unix)]
    assert!(d.path().join("real.jpg").exists());
}

#[test]
fn subfolder_scan_is_opt_in_and_skips_hidden_dirs() {
    let d = tempfile::tempdir().unwrap();
    let root_img = d.path().join("2026-12-20_root.jpg");
    let sub_dir = d.path().join("nature");
    let hidden_dir = d.path().join(".hidden");
    fs::create_dir_all(&sub_dir).unwrap();
    fs::create_dir_all(&hidden_dir).unwrap();
    fs::write(&root_img, b"img").unwrap();
    fs::write(sub_dir.join("2026-12-21_sub.jpg"), b"img").unwrap();
    fs::write(hidden_dir.join("2026-12-22_secret.jpg"), b"img").unwrap();

    assert_eq!(scan(d.path()).unwrap().len(), 1);
    assert_eq!(scan_opts(d.path(), true).unwrap().len(), 2);
}

#[test]
fn mixed_resolution_size_report_explains_non_4k_photos() {
    let photos = vec![
        bing::Photo {
            provider: providers::Provider::Wikimedia,
            page: String::new(),
            dimensions: Some((4096, 2304)),
            day: today(),
            id: "Wikimedia-20261224".into(),
            title: "4K Mountain".into(),
            credit: "Artist".into(),
            regions: vec![],
            assets: vec!["https://upload.wikimedia.org/a.jpg".into()],
        },
        bing::Photo {
            provider: providers::Provider::Inaturalist,
            page: String::new(),
            dimensions: Some((2048, 1365)),
            day: today(),
            id: "iNaturalist-20261224".into(),
            title: "Small Bird".into(),
            credit: "Observer".into(),
            regions: vec![],
            assets: vec!["https://inaturalist-open-data.s3.amazonaws.com/b.jpg".into()],
        },
    ];
    let report = bing::analyze_sizes(&bing::client(), &photos);
    assert_eq!(report.total, 2);
    assert_eq!(report.qualified_4k, 1);
    assert_eq!(report.excluded_4k.len(), 1);
    assert!(report.excluded_4k[0].0 == "Small Bird");
    assert!(report.excluded_4k[0].1.contains("2048 × 1365"));
    assert!(report.options.contains(&"highest".to_string()));
    assert!(!report.options.contains(&"4k".to_string()));
}

#[test]
fn security_controls_block_non_https_and_bad_links() {
    assert!(platform::open_page("http://example.com").is_err());
    assert!(platform::open_page("file:///etc/passwd").is_err());
    assert!(platform::open_page("https://user:pass@example.com/").is_err());
    assert!(platform::open_page("https://example.com/\nfoo").is_err());
    assert!(
        bing::get_retry(
            &bing::client(),
            "http://example.com/photo.jpg",
            std::time::Duration::from_secs(2),
            &[]
        )
        .is_err()
    );
}

#[test]
fn library_key_handles_locales_and_unicode_safely() {
    assert_eq!(
        key(Path::new("2026-12-24_en-US_Mountain_UHD.jpg")),
        "bing:Mountain"
    );
    assert_eq!(
        key(Path::new("2026-12-24_fil-PH_Island_1920x1080.jpg")),
        "bing:Island"
    );
    assert_eq!(key(Path::new("2026-12-24_日本語_UHD.jpg")), "bing:日本語");
    let d = tempfile::tempdir().unwrap();
    assert!(platform::free_space(d.path()).is_some_and(|b| b > 0));
}
