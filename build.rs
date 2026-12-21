fn main() {
    println!("cargo:rerun-if-changed=assets/App.ico");
    if std::env::var("TARGET").unwrap().ends_with("windows-gnu") {
        let out = std::env::var("OUT_DIR").unwrap();
        std::fs::write(format!("{out}/app.rc"), "1 ICON \"assets/App.ico\"\n").unwrap();
        let tool = if cfg!(windows) {
            "windres"
        } else {
            "x86_64-w64-mingw32-windres"
        };
        assert!(
            std::process::Command::new(tool)
                .args([
                    "-I",
                    ".",
                    "-i",
                    &format!("{out}/app.rc"),
                    "-O",
                    "coff",
                    "-o",
                    &format!("{out}/app.o")
                ])
                .status()
                .unwrap()
                .success()
        );
        println!("cargo:rustc-link-arg={out}/app.o");
    }
}
