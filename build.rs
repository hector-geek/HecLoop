use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    for name in ["LICENSE", "app.rc", "app.manifest", "Cargo.toml", "assets"] {
        println!("cargo:rerun-if-changed={name}");
    }
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = format!("{}.0", env!("CARGO_PKG_VERSION"));
    let name = "HecLoop";
    let manifest = include_str!("app.manifest")
        .replace("@VERSION@", &version)
        .replace("@NAME@", name);
    let resources = include_str!("app.rc")
        .replace("@VERSION@", &version)
        .replace("@NUMERIC@", &version.replace('.', ","))
        .replace("@NAME@", name)
        .replace("@AUTHOR@", env!("CARGO_PKG_AUTHORS"));
    fs::write(dir.join("app.manifest"), manifest).unwrap();
    fs::write(dir.join("app.rc"), resources).unwrap();
    let mut notices = format!(
        "{}\nGitHub Mark (Octicons)\n{}",
        include_str!("LICENSE"),
        include_str!("assets/LICENSE-Octicons.md")
    );
    notices.push_str(include_str!("assets/LICENSE-Rust.md"));
    if !cfg!(windows) {
        notices.push_str(include_str!("assets/LICENSE-Zig.md"));
        notices.push_str(include_str!("assets/LICENSE-MinGW.md"));
    }
    fs::write(dir.join("notices.txt"), notices).unwrap();
    let assets = dir.join("assets");
    fs::create_dir_all(&assets).unwrap();
    for item in fs::read_dir("assets").unwrap().flatten() {
        if item.path().extension().is_some_and(|ext| ext == "ico") {
            fs::copy(item.path(), assets.join(item.file_name())).unwrap();
        }
    }
    let mut rc = if cfg!(windows) {
        Command::new("rc.exe")
    } else {
        let mut cmd = Command::new("zig");
        cmd.arg("rc");
        cmd
    };
    assert!(
        rc.current_dir(&dir)
            .args(["/fo", "app.res", "app.rc"])
            .status()
            .expect("Install Windows SDK or Zig rc")
            .success()
    );
    println!(
        "cargo:rustc-link-arg-bin={name}={}",
        dir.join("app.res").display()
    );
    for arg in ["/MANIFEST:NO", "/Brepro", "/DEBUG:NONE", "delayimp.lib"] {
        println!("cargo:rustc-link-arg-bin={name}={arg}");
    }
    for dll in ["d2d1.dll", "dwrite.dll", "comdlg32.dll"] {
        println!("cargo:rustc-link-arg-bin={name}=/DELAYLOAD:{dll}");
    }
}
