// Exercise the production rename, initialization handshake, timeout and
// recovery on real processes. Only test images in a fresh directory are run.
use super::*;
use registry::migration_tests::Sandbox;
use std::{os::windows::fs::OpenOptionsExt, process::Stdio, time::Duration};

#[test]
fn fixture() {
    let Ok(kind) = env::var("HECLOOP_CHILD_CASE") else {
        return;
    };
    let path = env::current_exe().unwrap();
    let bytes = read(&path).unwrap();
    let marker = &bytes[bytes.len() - 5..];
    if kind == "old" {
        assert_eq!(marker, b"3.2.6");
        return;
    }
    assert_eq!(marker, b"3.3.1");
    let parent = env::var("HECLOOP_PARENT_ID").unwrap().parse().unwrap();
    match kind.as_str() {
        "exit" => std::process::exit(2),
        "hang" => {}
        "crash" => {
            assert!(signal("ready", parent));
            std::process::exit(3);
        }
        "ok" => assert!(signal("ready", parent)),
        _ => unreachable!(),
    }
    std::thread::sleep(Duration::from_secs(10));
}
fn run(live: &Path, case: &str) -> Command {
    let mut cmd = Command::new(live);
    cmd.args(["--exact", "win::install::tests::fixture"])
        .env("HECLOOP_CHILD_CASE", case)
        .env("HECLOOP_PARENT_ID", std::process::id().to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

struct Folder(PathBuf);
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn windows_replace_restart_and_recover() {
    let dir = env::temp_dir().join(format!(
        "HecLoop-tests-{}-{}",
        std::process::id(),
        super::super::counter()
    ));
    fs::create_dir(&dir).unwrap();
    let folder = Folder(dir);
    let live = folder.0.join(EXE);
    let mut old = read(&env::current_exe().unwrap()).unwrap();
    let mut new = old.clone();
    old.extend(b"3.2.6");
    new.extend(b"3.3.1");
    new_file(&live, &[&old]).unwrap();
    let db = Sandbox::new();
    let (mut store, mut cfg) = db.read().unwrap();
    cfg.en = true;
    cfg.dark = false;
    cfg.tray = true;
    cfg.edit().target = Binding::Everywhere;
    cfg.edit().rows[1].on = true;
    cfg.put(hecloop::profiles::Profile::new("Тест"), false)
        .unwrap();
    store.save(&cfg).unwrap();
    let check = |expected: &[u8]| {
        assert_eq!(digest(&read(&live).unwrap()), digest(expected));
        assert_eq!(db.read().unwrap().1.encode(), cfg.encode());
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    };
    let attempt = |case: &str, allow: bool| {
        let cmd = if case == "missing" {
            Command::new(folder.0.join("missing.exe"))
        } else {
            run(&live, case)
        };
        replace_and_start(
            &live,
            &old,
            &new,
            cmd,
            if case == "hang" { 500 } else { 6000 },
            || allow,
        )
    };
    let id = std::process::id();
    let candidate = folder.0.join(format!("HecLoop.{id}.new"));
    let previous = folder.0.join(format!("HecLoop.{id}.previous"));
    assert!(matches!(attempt("ok", false), Err(Error::Cancelled)));
    check(&old);
    let active = event("ready", id).unwrap();
    assert!(matches!(attempt("ok", true), Err(Error::Busy)));
    drop(active);
    fs::create_dir(&candidate).unwrap();
    assert!(matches!(attempt("ok", true), Err(Error::Storage)));
    fs::remove_dir(&candidate).unwrap();
    check(&old);
    let lock = File::options()
        .read(true)
        .share_mode(1)
        .open(&live)
        .unwrap();
    assert!(matches!(attempt("ok", true), Err(Error::Storage)));
    drop(lock);
    check(&old);
    let missing = folder.0.join("missing").join(EXE);
    assert!(matches!(
        replace_and_start(&missing, &old, &new, run(&missing, "ok"), 100, || true),
        Err(Error::Storage)
    ));
    for kind in ["missing", "exit", "crash", "hang"] {
        assert!(matches!(attempt(kind, true), Err(Error::Storage)));
        check(&old);
    }
    let mut child = run(&live, "old").spawn().unwrap();
    let rc = unsafe { WaitForSingleObject(child.as_raw_handle(), 6000) };
    if rc != WAIT_OBJECT_0 {
        let _ = child.kill();
    }
    assert!(child.wait().unwrap().success());
    // Deny rename of the backup after it has been verified.
    let mut blocker = None;
    let failed = replace_and_start(&live, &old, &new, run(&live, "exit"), 5000, || {
        blocker = Some(
            File::options()
                .read(true)
                .share_mode(1)
                .open(&previous)
                .unwrap(),
        );
        true
    });
    drop(blocker);
    assert!(matches!(failed, Err(Error::Rollback)));
    assert_eq!(digest(&read(&previous).unwrap()), digest(&old));
    fs::rename(previous, &live).unwrap();
    check(&old);
    let mut child = attempt("ok", true).unwrap();
    let active = child.try_wait().unwrap().is_none();
    let _ = child.kill();
    child.wait().unwrap();
    assert!(active);
    check(&new);
}
