use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=adalar.rc");
    println!("cargo:rerun-if-changed=gorseller/adalar-plus.ico");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (mut cmd, file) = if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc" {
        let mut rc = Command::new("rc.exe");
        let file = dir.join("adalar.res");
        rc.args(["/nologo", "/fo"]).arg(&file).arg("adalar.rc");
        (rc, file)
    } else {
        let mut rc = Command::new(
            env::var_os("WINDRES").unwrap_or_else(|| "x86_64-w64-mingw32-windres".into()),
        );
        let file = dir.join("adalar.o");
        rc.args(["-i", "adalar.rc", "-O", "coff", "-o"]).arg(&file);
        (rc, file)
    };
    assert!(cmd
        .status()
        .expect("Windows resource compiler required")
        .success());
    println!("cargo:rustc-link-arg-bin=adalar={}", file.display());
}
