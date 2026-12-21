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
