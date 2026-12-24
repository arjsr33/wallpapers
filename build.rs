use std::{env, fs, path::PathBuf, process::Command};

fn resource_compiler() -> PathBuf {
    // Cargo can find the MSVC linker outside a Developer Command Prompt. Find
    // the accompanying Windows SDK resource compiler in that case too.
    if let Some(root) = env::var_os("ProgramFiles(x86)") {
        let bin = PathBuf::from(root).join("Windows Kits/10/bin");
        if let Ok(entries) = fs::read_dir(bin) {
            let rc = entries
                .flatten()
                .map(|dir| dir.path().join("x64/rc.exe"))
                .filter(|p| p.is_file())
                .max();
            if let Some(rc) = rc {
                return rc;
            }
        }
    }
    "rc.exe".into()
}

fn main() {
    println!("cargo:rerun-if-changed=assets/App.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let rc = out.join("app.rc");
    fs::write(&rc, "1 ICON \"assets/App.ico\"\n").expect("Write icon resource");
    let mut command;
    let resource;
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        resource = out.join("app.res");
        command = Command::new(resource_compiler());
        command
            .args(["/nologo", "/I", ".", "/fo"])
            .arg(&resource)
            .arg(&rc);
    } else {
        resource = out.join("app.o");
        command = Command::new(if cfg!(windows) {
            "windres"
        } else {
            "x86_64-w64-mingw32-windres"
        });
        command
            .args(["-I", ".", "-i"])
            .arg(&rc)
            .args(["-O", "coff", "-o"])
            .arg(&resource);
    }
    let status = command
        .status()
        .expect("Install the Windows SDK or MinGW resource compiler");
    assert!(status.success(), "Icon compilation failed: {status}");
    println!("cargo:rustc-link-arg={}", resource.display());
}
