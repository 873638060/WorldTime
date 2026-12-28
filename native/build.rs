use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=worldtime.rc");
    println!("cargo:rerun-if-changed=../src/WorldTime.ico");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let file = out.join(if msvc { "worldtime.res" } else { "worldtime.o" });
    let status = if msvc {
        Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&file)
            .arg("worldtime.rc")
            .status()
    } else {
        Command::new("x86_64-w64-mingw32-windres.exe")
            .args(["-i", "worldtime.rc", "-O", "coff", "-o"])
            .arg(&file)
            .status()
    };
    assert!(status.expect("Missing Windows resource compiler").success());
    println!("cargo:rustc-link-arg={}", file.display());
}
