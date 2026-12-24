// Run the actual CLI under a private profile with inert scheduler commands.
// This test must never create a real login entry or contact a user's desktop.
#![cfg(target_os = "linux")]
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, process::Command, time::UNIX_EPOCH};

#[test]
fn scheduled_launch_exits_and_respects_changed_settings() {
    let profile = tempfile::tempdir().unwrap();
    let home = profile.path();
    let data = home.join("test data");
    let state = data.join("BingWallpapers");
    let ticket = state.join("next-wake.json");
    let calls = home.join("calls");
    for name in ["systemctl", "systemd-run"] {
        let path = home.join(name);
        fs::write(
            &path,
            "#!/bin/sh\nprintf '%s %s\\n' \"$0\" \"$*\" >> \"$HOME/calls\"\n",
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_wallpapers"))
            .args(args)
            .env_clear()
            .env("PATH", home)
            .env("HOME", home)
            .env("XDG_DATA_HOME", &data)
            .env("TZ", "UTC")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{:?}: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!state.join("task.pid").exists());
        assert!(!state.join("timer.pid").exists());
    };
    run(&["--background"]);
    run(&["--wake", "1"]);
    assert!(!calls.exists() && !state.exists());

    fs::create_dir_all(&state).unwrap();
    let plan = state.join("daily.json");
    let today = chrono::Utc::now();
    fs::write(
        &plan,
        json!({"Enabled":true,"Folder":home,"Since":today.date_naive()}).to_string(),
    )
    .unwrap();
    let revision = fs::metadata(&plan)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    fs::write(
        state.join("service-v2.json"),
        json!({"checked":today.timestamp(),"sync_day":today.date_naive(),"revision":revision})
            .to_string(),
    )
    .unwrap();

    run(&["--background"]);
    let read = || serde_json::from_slice::<Value>(&fs::read(&ticket).unwrap()).unwrap();
    let first = read();
    let key = first["token"].to_string();
    let log = || fs::read_to_string(&calls).unwrap();
    assert_eq!(log().lines().count(), 1);
    assert!(log().contains(&format!("--wake {key}")));
    assert!(log().contains("--on-calendar=@"));
    assert!(!log().contains("--on-unit-active"));
    assert!(first["at"].as_i64().unwrap() > today.timestamp());

    run(&["--toggle-pause"]);
    assert!(!ticket.exists() && state.join("paused").exists());
    assert!(log().contains(&format!("stop wallpapers-{key}.timer")));
    let before = log();
    run(&["--wake", &key]);
    run(&["--background"]);
    assert_eq!(log(), before);
    run(&["--toggle-pause"]);
    let resumed = read();
    assert_ne!(first, resumed);
    run(&["--wake", &key]);
    assert_eq!(read(), resumed);
    run(&["--wake", &resumed["token"].to_string()]);
    assert_ne!(read(), resumed);
    run(&["--disable"]);
    assert!(!plan.exists() && !ticket.exists());
    let end = log();
    run(&["--background"]);
    assert_eq!(log(), end);
}

#[test]
fn concurrent_worker_lock_does_not_clobber_schedule() {
    let profile = tempfile::tempdir().unwrap();
    let home = profile.path();
    let data = home.join("data");
    let state = data.join("BingWallpapers");
    fs::create_dir_all(&state).unwrap();
    let calls = home.join("calls");
    for name in ["systemctl", "systemd-run"] {
        let path = home.join(name);
        fs::write(
            &path,
            "#!/bin/sh\nprintf '%s %s\\n' \"$0\" \"$*\" >> \"$HOME/calls\"\n",
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let today = chrono::Utc::now();
    fs::write(
        state.join("daily.json"),
        json!({"Enabled":true,"Folder":home,"Since":today.date_naive()}).to_string(),
    )
    .unwrap();
    let initial_ticket = json!({"at": today.timestamp() + 3600, "token": 424242u64});
    fs::write(state.join("next-wake.json"), initial_ticket.to_string()).unwrap();

    // Hold job.lock exclusively to simulate an already running worker.
    let lock_file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(state.join("job.lock"))
        .unwrap();
    lock_file.lock().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_wallpapers"))
        .arg("--background")
        .env_clear()
        .env("PATH", home)
        .env("HOME", home)
        .env("XDG_DATA_HOME", &data)
        .env("TZ", "UTC")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Schedule ticket must remain untouched and no error or systemd call should occur.
    let after: Value =
        serde_json::from_slice(&fs::read(state.join("next-wake.json")).unwrap()).unwrap();
    assert_eq!(after, initial_ticket);
    assert!(!calls.exists());
    assert!(!state.join("last-error.txt").exists());
    drop(lock_file);
}

#[test]
fn disable_removes_orphaned_autostart_without_daily_plan() {
    let profile = tempfile::tempdir().unwrap();
    let home = profile.path();
    let data = home.join("data");
    let config = home.join("config");
    let autostart = config.join("autostart/bing-wallpapers-daily.desktop");
    fs::create_dir_all(autostart.parent().unwrap()).unwrap();
    fs::write(&autostart, "[Desktop Entry]\nName=Old\n").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_wallpapers"))
        .arg("--disable")
        .env_clear()
        .env("PATH", home)
        .env("HOME", home)
        .env("XDG_DATA_HOME", &data)
        .env("XDG_CONFIG_HOME", &config)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!autostart.exists());
}

#[test]
fn cli_version_help_licenses_and_xfce_wallpaper_adapter() {
    let profile = tempfile::tempdir().unwrap();
    let home = profile.path();
    let data = home.join("data");
    let pics = home.join("pics");
    fs::create_dir_all(&pics).unwrap();

    let ver = Command::new(env!("CARGO_BIN_EXE_wallpapers"))
        .arg("--version")
        .env_clear()
        .env("HOME", home)
        .output()
        .unwrap();
    assert!(ver.status.success());
    let ver_str = String::from_utf8_lossy(&ver.stdout).trim().to_owned();
    assert_eq!(ver_str, env!("CARGO_PKG_VERSION"));

    let help = Command::new(env!("CARGO_BIN_EXE_wallpapers"))
        .arg("--help")
        .env_clear()
        .env("HOME", home)
        .output()
        .unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains(&format!("Wallpapers {ver_str}")));

    let lic = Command::new(env!("CARGO_BIN_EXE_wallpapers"))
        .arg("--licenses")
        .env_clear()
        .env("HOME", home)
        .env("XDG_DATA_HOME", &data)
        .output()
        .unwrap();
    assert!(lic.status.success());
    assert!(data.join("BingWallpapers/ThirdPartyNotices.txt").is_file());

    // Exercise XFCE desktop adapter end-to-end with a mocked xfconf-query command.
    let xfconf = home.join("xfconf-query");
    let xfconf_log = home.join("xfconf.log");
    fs::write(
        &xfconf,
        "#!/bin/sh\nif [ \"$3\" = \"-l\" ]; then\n  printf '/backdrop/screen0/monitorHDMI-0/workspace0/last-image\\n/backdrop/screen0/monitorHDMI-0/workspace0/image-style\\n'\nelse\n  printf '%s\\n' \"$*\" >> \"$HOME/xfconf.log\"\nfi\n",
    )
    .unwrap();
    fs::set_permissions(&xfconf, fs::Permissions::from_mode(0o755)).unwrap();
    let sample = pics.join("2026-12-24_Sample_1920x1080.jpg");
    image::RgbImage::new(1920, 1080).save(&sample).unwrap();
    fs::create_dir_all(data.join("BingWallpapers")).unwrap();
    fs::write(
        data.join("BingWallpapers/preferences.json"),
        json!({"Folder": pics, "Resolution": "highest"}).to_string(),
    )
    .unwrap();
    let prev = Command::new(env!("CARGO_BIN_EXE_wallpapers"))
        .arg("--previous")
        .env_clear()
        .env("PATH", home)
        .env("HOME", home)
        .env("XDG_DATA_HOME", &data)
        .env("XDG_CURRENT_DESKTOP", "XFCE")
        .output()
        .unwrap();
    assert!(
        prev.status.success(),
        "xfce --previous failed: {}",
        String::from_utf8_lossy(&prev.stderr)
    );
    let logged = fs::read_to_string(&xfconf_log).unwrap();
    assert!(logged.contains("/backdrop/screen0/monitorHDMI-0/workspace0/last-image"));
}
