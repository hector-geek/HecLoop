use std::{env, path::PathBuf, process::Command};
fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("app.res");
    for name in ["app.rc", "app.manifest", "assets"] {
        println!("cargo:rerun-if-changed={name}");
    }
    let mut rc = if cfg!(windows) {
        Command::new("rc.exe")
    } else {
        let mut z = Command::new("zig");
        z.arg("rc");
        z
    };
    assert!(
        rc.arg("/fo")
            .arg(&out)
            .arg("app.rc")
            .status()
            .expect("Install Windows SDK or Zig rc")
            .success()
    );
    println!("cargo:rustc-link-arg-bin=TenKeyClicker={}", out.display());
    println!("cargo:rustc-link-arg-bin=TenKeyClicker=/MANIFEST:NO");
    println!("cargo:rustc-link-arg-bin=TenKeyClicker=/Brepro");
    // Delay optional graphics and file-dialog imports for tray-only startup.
    println!("cargo:rustc-link-arg-bin=TenKeyClicker=delayimp.lib");
    for dll in ["d2d1.dll", "dwrite.dll", "comdlg32.dll"] {
        println!("cargo:rustc-link-arg-bin=TenKeyClicker=/DELAYLOAD:{dll}");
    }
}
