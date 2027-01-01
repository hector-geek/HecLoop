//! The helper is a temporary, byte-checked copy of the running program.
//! No command-line parameter selects an executable, directory or download URL.
use super::{Binding, Handle, guard, registry, wide};
use hecloop::semver::Version;
use hecloop::update::*;
use sha2::{Digest, Sha256};
use std::ptr::null;
use std::{
    env,
    fs::{self, File},
    io::{Read, Write},
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    process::Command,
};
use windows_sys::Win32::{Foundation::*, System::Threading::*};

#[cfg(test)]
mod tests;

const LOCK: &str = r"Local\HecLoop.Update";
const APPLY: &str = "--hecloop-apply";
const CHILD: &str = "--hecloop-start";
const RESTORED: &str = "--hecloop-restored";

pub fn original_name() -> bool {
    env::current_exe().is_ok_and(|p| p.file_name() == Some(EXE.as_ref()))
}
fn sibling(name: &str) -> Result<PathBuf> {
    Ok(env::current_exe()
        .map_err(|_| Error::Storage)?
        .with_file_name(name))
}
fn pending(auto: bool) -> Result<PathBuf> {
    sibling(if auto {
        "HecLoop.auto-update"
    } else {
        "HecLoop.manual-update"
    })
}
pub fn discard(auto: bool) {
    if let Ok(file) = pending(auto) {
        let _ = fs::remove_file(file);
    }
}
fn read(path: &Path) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let max = MAX_EXE + MAX_JSON + 64;
    File::open(path)
        .and_then(|f| f.take(max as u64 + 1).read_to_end(&mut data))
        .map_err(|_| Error::Storage)?;
    if data.len() > max {
        return Err(Error::Integrity);
    }
    Ok(data)
}
fn new_file(path: &Path, parts: &[&[u8]]) -> Result<()> {
    let mut file = File::create_new(path).map_err(|_| Error::Storage)?;
    let result = parts
        .iter()
        .try_for_each(|part| file.write_all(part))
        .and_then(|_| file.sync_all());
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(path);
        return Err(Error::Storage);
    }
    Ok(())
}
fn unpack(bytes: &[u8]) -> Result<(Version, &[u8])> {
    let n = bytes
        .iter()
        .take(MAX_JSON)
        .position(|&b| b == b'\n')
        .ok_or(Error::Integrity)?
        + 1;
    let exe = bytes.get(n + 64..).ok_or(Error::Integrity)?;
    let manifest = Manifest::verify(&bytes[..n], &bytes[n..n + 64], None)?;
    manifest.check_exe(exe)?;
    Ok((manifest.version, exe))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ready {
    pub version: Version,
    pub auto: bool,
    pub package: [u8; 32],
}
impl Ready {
    pub fn matches(self, raw: &[u8]) -> Result<bool> {
        let bytes = read(&pending(self.auto)?)?;
        Ok(bytes.starts_with(raw) && unpack(&bytes)?.0 == self.version)
    }
    pub fn validate(self) -> Result<()> {
        let bytes = read(&pending(self.auto)?)?;
        if unpack(&bytes)?.0 != self.version || package_id(&bytes) != self.package {
            return Err(Error::Integrity);
        }
        Ok(())
    }
}
fn package_id(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
pub fn staged() -> Result<Option<Ready>> {
    let mut ready: Option<Ready> = None;
    let mut error = None;
    for auto in [true, false] {
        let path = pending(auto)?;
        if !path.try_exists().map_err(|_| Error::Storage)? {
            continue;
        }
        match read(&path).and_then(|b| unpack(&b).map(|(v, _)| (v, package_id(&b)))) {
            Ok((version, package)) if ready.is_none_or(|r| version > r.version) => {
                ready = Some(Ready {
                    version,
                    auto,
                    package,
                })
            }
            Ok(_) => {}
            Err(e) => {
                if e != Error::Storage {
                    discard(auto);
                }
                error = Some(e)
            }
        }
    }
    if let (None, Some(e)) = (ready, error) {
        return Err(e);
    }
    Ok(ready)
}
pub struct Staged(PathBuf, pub [u8; 32]);
impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
impl Staged {
    pub fn write(raw: &[u8], sig: &[u8], bytes: &[u8]) -> Result<Self> {
        let path = sibling(&format!("HecLoop.{}.part", std::process::id()))?;
        new_file(&path, &[raw, sig, bytes])?;
        let mut stage = Self(path, [0; 32]);
        let contents = read(&stage.0)?;
        unpack(&contents)?;
        if contents.len() != raw.len() + sig.len() + bytes.len()
            || !contents.starts_with(raw)
            || !contents.ends_with(bytes)
        {
            return Err(Error::Integrity);
        }
        stage.1 = package_id(&contents);
        Ok(stage)
    }
    pub fn save(self, auto: bool) -> Result<()> {
        fs::rename(&self.0, pending(auto)?).map_err(|_| Error::Storage)
    }
}
fn named(prefix: &str, pid: u32) -> Vec<u16> {
    wide(&format!(r"Local\HecLoop.{prefix}.{pid}"))
}
fn event(prefix: &str, pid: u32) -> Result<Handle> {
    unsafe {
        let h = Handle::new(CreateEventW(null(), 1, 0, named(prefix, pid).as_ptr()))
            .ok_or(Error::Busy)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Err(Error::Busy);
        }
        Ok(h)
    }
}
fn signal(prefix: &str, pid: u32) -> bool {
    unsafe {
        Handle::new(OpenEventW(
            EVENT_MODIFY_STATE,
            0,
            named(prefix, pid).as_ptr(),
        ))
        .is_some_and(|h| SetEvent(h.0) != 0)
    }
}
fn helper(pid: u32) -> Result<PathBuf> {
    sibling(&format!("HecLoop.{pid}.installer.exe"))
}
fn wait_for(pid: u32) -> bool {
    unsafe {
        let Some(h) = Handle::new(OpenProcess(PROCESS_SYNCHRONIZE, 0, pid)) else {
            return GetLastError() == ERROR_INVALID_PARAMETER;
        };
        WaitForSingleObject(h.0, 30000) == WAIT_OBJECT_0
    }
}
pub fn busy() -> bool {
    unsafe {
        Handle::new(OpenMutexW(
            SYNCHRONIZATION_SYNCHRONIZE,
            0,
            wide(LOCK).as_ptr(),
        ))
        .is_some()
    }
}
// Authorization belongs to this parent and this exact verified package.
fn handoff_name(file: Ready, automatic: bool) -> String {
    format!(
        "handoff.{}.{}.{}.{}",
        file.version,
        file.auto,
        automatic,
        digest(&file.package)
    )
}
pub fn launch(ready: Ready, mode: &Binding, automatic: bool, quiet: bool) -> Result<()> {
    ready.validate()?;
    if registry::saved_binding().as_ref() != Some(mode)
        || automatic && (!registry::auto_updates() || !guard::clear(mode))
    {
        return Err(Error::Busy);
    }
    let path = env::current_exe().map_err(|_| Error::Storage)?;
    if path.file_name() != Some(EXE.as_ref()) {
        return Err(Error::Storage);
    }
    let pid = std::process::id();
    let helper = helper(pid)?;
    let old = read(&path)?;
    let handoff = event(&handoff_name(ready, automatic), pid)?;
    new_file(&helper, &[&old])?;
    let run = || {
        if read(&helper)? != old {
            return Err(Error::Integrity);
        }
        let mut child = Command::new(&helper)
            .arg(APPLY)
            .arg(pid.to_string())
            .arg(if ready.auto { "auto" } else { "manual" })
            .arg(ready.version.to_string())
            .arg(if automatic { "scheduled" } else { "requested" })
            .arg(if quiet { "quiet" } else { "show" })
            .spawn()
            .map_err(|_| Error::Storage)?;
        // Only exit the application once the helper holds the installation lock.
        if unsafe { WaitForSingleObject(handoff.0, 4000) } != WAIT_OBJECT_0 {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Busy);
        }
        Ok(())
    };
    let result = run();
    if result.is_err() {
        let _ = fs::remove_file(helper);
    }
    result
}
fn swap(
    parent: u32,
    ready_file: Ready,
    automatic: bool,
    display: &str,
    mode: &Binding,
) -> Result<()> {
    let live = sibling(EXE)?;
    let stage = pending(ready_file.auto)?;
    let contents = read(&stage)?;
    let (version, next) = unpack(&contents)?;
    if version != ready_file.version || package_id(&contents) != ready_file.package {
        return Err(Error::Integrity);
    }
    let original = read(&helper(parent)?)?;
    if original != read(&live)? {
        return Err(Error::Integrity);
    }
    let id = std::process::id();
    let mut command = Command::new(&live);
    command
        .arg(CHILD)
        .arg(id.to_string())
        .arg(parent.to_string())
        .arg(display);
    replace_and_start(&live, &original, next, command, 20000, || {
        (!automatic || registry::auto_updates())
            && registry::saved_binding().as_ref() == Some(mode)
            && (!automatic || guard::clear(mode))
    })
    .map(|_| ())
}

// The caller authenticates the payload first. Keep the final policy check
// adjacent to the same-volume rename, after all temporary I/O.
fn replace_and_start(
    live: &Path,
    original: &[u8],
    next: &[u8],
    mut command: Command,
    timeout: u32,
    allowed: impl FnOnce() -> bool,
) -> Result<std::process::Child> {
    let id = std::process::id();
    let candidate = live.with_file_name(format!("HecLoop.{id}.new"));
    let previous = live.with_file_name(format!("HecLoop.{id}.previous"));
    let ready = event("ready", id)?;
    let new = temporary(candidate, next)?;
    let backup = temporary(previous, original)?;
    if read(&new.0)? != next || read(&backup.0)? != original {
        return Err(Error::Integrity);
    }
    if read(live)? != original {
        return Err(Error::Integrity);
    }
    if !allowed() {
        return Err(Error::Cancelled);
    }
    // MoveFileEx(REPLACE_EXISTING) on a single volume. Failure leaves the old file in place.
    fs::rename(&new.0, live).map_err(|_| Error::Storage)?;
    if read(live).is_ok_and(|b| b == next)
        && let Ok(mut child) = command.spawn()
    {
        let healthy = unsafe {
            let handles = [ready.0, child.as_raw_handle()];
            WaitForMultipleObjects(2, handles.as_ptr(), 0, timeout) == WAIT_OBJECT_0
                && WaitForSingleObject(child.as_raw_handle(), 750) == WAIT_TIMEOUT
        };
        if healthy {
            return Ok(child);
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    if fs::rename(&backup.0, live).is_err() {
        // Never delete the last verified copy when recovery is denied.
        std::mem::forget(backup);
        return Err(Error::Rollback);
    }
    Err(Error::Storage)
}
fn temporary(path: PathBuf, data: &[u8]) -> Result<Staged> {
    new_file(&path, &[data])?;
    Ok(Staged(path, [0; 32]))
}
pub fn installer() -> bool {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.first().is_none_or(|s| s != APPLY) {
        return false;
    }
    let Some(pid) = args.get(1).and_then(|s| s.to_str()?.parse::<u32>().ok()) else {
        return true;
    };
    let auto = args.get(2).is_some_and(|x| x == "auto");
    if helper(pid).ok() != env::current_exe().ok()
        || (!auto && args.get(2).is_none_or(|x| x != "manual"))
    {
        return true;
    }
    let Some(version) = args.get(3).and_then(|s| version(s.to_str()?).ok()) else {
        return true;
    };
    let automatic = match args.get(4).and_then(|s| s.to_str()) {
        Some("scheduled") if auto => true,
        Some("requested") => false,
        _ => return true,
    };
    if args.len() != 6 || !matches!(args[5].to_str(), Some("quiet" | "show")) {
        return true;
    }
    let Ok(contents) = pending(auto).and_then(|p| read(&p)) else {
        return true;
    };
    if unpack(&contents).map(|x| x.0) != Ok(version) {
        return true;
    }
    let file = Ready {
        version,
        auto,
        package: package_id(&contents),
    };
    let display = if args.get(5).is_some_and(|s| s == "quiet") {
        "quiet"
    } else {
        "show"
    };
    let Some(mode) = registry::saved_binding() else {
        return true;
    };
    let Some(_lock) = Handle::new(unsafe { CreateMutexW(null(), 0, wide(LOCK).as_ptr()) }) else {
        return true;
    };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS
        || (automatic && (!registry::auto_updates() || !guard::clear(&mode)))
        || !signal(&handoff_name(file, automatic), pid)
        || !wait_for(pid)
    {
        return true;
    }
    // A second running instance must never be replaced under its feet.
    let another = unsafe {
        Handle::new(OpenMutexW(
            SYNCHRONIZATION_SYNCHRONIZE,
            0,
            wide(r"Local\TenKeyClicker.Project.SingleInstance").as_ptr(),
        ))
        .is_some()
    };
    let result = if another {
        Err(Error::Busy)
    } else {
        swap(pid, file, automatic, display, &mode)
    };
    if !matches!(result, Err(Error::Cancelled | Error::Busy)) {
        discard(auto);
    }
    match result {
        Ok(()) => discard(!auto),
        Err(Error::Rollback) if automatic => {}
        Err(Error::Rollback) => super::alert(
            "Restore the .previous file in the application folder.\nВосстановите файл .previous в папке приложения.",
        ),
        Err(_) => {
            // Hold the installation lock until rollback has actually initialized.
            // Otherwise the restored EXE might treat this as an ordinary launch.
            let id = std::process::id();
            if let (Ok(path), Ok(ready)) = (sibling(EXE), event("recovered", id))
                && read(&path).is_ok_and(|old| {
                    helper(pid)
                        .and_then(|temp| read(&temp))
                        .is_ok_and(|trusted| old == trusted)
                })
                && let Ok(child) = Command::new(path)
                    .arg(RESTORED)
                    .arg(id.to_string())
                    .arg(pid.to_string())
                    .arg(display)
                    .spawn()
            {
                let handles = [ready.0, child.as_raw_handle()];
                unsafe {
                    WaitForMultipleObjects(2, handles.as_ptr(), 0, 20000);
                }
            }
        }
    }
    true
}
#[derive(Clone, Copy)]
pub enum Boot {
    Normal,
    New(u32, u32),
    Recovered(u32, u32),
}
impl Boot {
    pub fn mode() -> Self {
        let mut args = env::args_os().skip(1);
        let verb = args.next();
        let mut number = || args.next().and_then(|v| v.to_str()?.parse::<u32>().ok());
        if let (Some(id), Some(parent)) = (number(), number())
            && busy()
        {
            if verb.as_deref() == Some(CHILD.as_ref()) {
                return Self::New(id, parent);
            }
            if verb.as_deref() == Some(RESTORED.as_ref()) {
                return Self::Recovered(id, parent);
            }
        }
        Self::Normal
    }
    pub fn quiet(self) -> bool {
        !matches!(self, Self::Normal) && env::args_os().nth(4).is_some_and(|s| s == "quiet")
    }
    pub fn ready(self) {
        let (pid, parent) = match self {
            Self::New(id, parent) => {
                if !signal("ready", id) {
                    return;
                }
                (id, parent)
            }
            Self::Recovered(id, parent) => {
                signal("recovered", id);
                (id, parent)
            }
            Self::Normal => return,
        };
        let _ = std::thread::Builder::new().spawn(move || {
            if wait_for(pid)
                && let Ok(file) = helper(parent)
            {
                let _ = fs::remove_file(file);
            }
        });
    }
}

#[test]
fn handoff_is_bound_to_the_request_and_verified_bytes() {
    let ready = Ready {
        version: version("4.0.0").unwrap(),
        auto: true,
        package: package_id(b"first"),
    };
    assert_ne!(handoff_name(ready, false), handoff_name(ready, true));
    let other = Ready {
        package: package_id(b"second"),
        ..ready
    };
    assert_ne!(handoff_name(ready, false), handoff_name(other, false));
}
