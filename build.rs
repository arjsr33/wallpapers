fn main() {
    println!("cargo:rerun-if-changed=assets/App.ico");
    println!("cargo:rerun-if-env-changed=WALLPAPERS_SKIP_WINDRES");
    if std::env::var("TARGET")
        .unwrap_or_default()
        .ends_with("windows-gnu")
    {
        if std::env::var_os("WALLPAPERS_SKIP_WINDRES").is_some() {
            println!(
                "cargo:warning=Skipping Windows icon embedding because WALLPAPERS_SKIP_WINDRES is set"
            );
            return;
        }
        let out = std::env::var("OUT_DIR").expect("OUT_DIR not set");
        std::fs::write(format!("{out}/app.rc"), "1 ICON \"assets/App.ico\"\n")
            .expect("Failed to write Windows resource script");
        let tool = if cfg!(windows) {
            "windres"
        } else {
            "x86_64-w64-mingw32-windres"
        };
        let status = std::process::Command::new(tool)
            .args([
                "-I",
                ".",
                "-i",
                &format!("{out}/app.rc"),
                "-O",
                "coff",
                "-o",
                &format!("{out}/app.o"),
            ])
            .status()
            .unwrap_or_else(|e| {
                panic!("Failed to invoke {tool} (install mingw-w64 to build Windows binaries): {e}")
            });
        assert!(status.success(), "{tool} failed with status {status}");
        println!("cargo:rustc-link-arg={out}/app.o");
    }
}
