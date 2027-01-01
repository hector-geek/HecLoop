// Run is authoritative. This separate value is evidence for moving an existing
// registration, never authorization to recreate a missing one.
use super::*;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::os::windows::{fs::MetadataExt, io::AsRawHandle};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Storage::FileSystem::*;

const RECORD: &str = "StartupRegistration";
const OFF: &[u8] = b"HS1\x00";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
const LIMIT: usize = 260;

fn encode(path: &Path) -> Vec<u8> {
    std::iter::once(34)
        .chain(path.as_os_str().encode_wide())
        .chain([34, 0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

// Use a verified 8.3 alias only when necessary. Run has a documented size limit.
fn target(exe: &Path) -> Result<PathBuf, ()> {
    if encode(exe).len() <= 2 * LIMIT {
        return Ok(exe.into());
    }
    let full: Vec<_> = exe.as_os_str().encode_wide().chain([0]).collect();
    let mut short = [0; LIMIT];
    let n = unsafe { GetShortPathNameW(full.as_ptr(), short.as_mut_ptr(), LIMIT as u32) } as usize;
    if n == 0 || n > LIMIT - 3 {
        return Err(());
    }
    let alias = PathBuf::from(String::from_utf16(&short[..n]).map_err(|_| ())?);
    if fs::canonicalize(&alias).map_err(|_| ())? != fs::canonicalize(exe).map_err(|_| ())? {
        return Err(());
    }
    Ok(alias)
}

pub(super) fn command() -> Result<Vec<u8>, ()> {
    Ok(encode(&target(&std::env::current_exe().map_err(|_| ())?)?))
}

pub(super) fn permitted(name: &str) -> Result<bool, ()> {
    if let Some(key) = Key::open(APPROVED, false)?
        && let Some(data) = key.get(name, REG_BINARY)?
    {
        return approval(&data);
    }
    Ok(true)
}

pub(super) fn restricted() -> Result<bool, ()> {
    if let Some(key) = Key::open(EXPLORER, false)?
        && let Some(v) = key.get("DisableCurrentUserRun", REG_DWORD)?
    {
        return match u32::from_le_bytes(v.try_into().map_err(|_| ())?) {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(()),
        };
    }
    Ok(false)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Identity {
    id: [u8; 12],
    digest: [u8; 32],
}
impl Identity {
    fn read(exe: &Path) -> Result<Self, ()> {
        let file = File::open(exe).map_err(|_| ())?;
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { zeroed() };
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
            || info.nFileSizeHigh != 0
            || info.nFileSizeLow as usize > hecloop::update::MAX_EXE
        {
            return Err(());
        }
        let mut id = [0; 12];
        for (chunk, n) in id.chunks_exact_mut(4).zip([
            info.dwVolumeSerialNumber,
            info.nFileIndexHigh,
            info.nFileIndexLow,
        ]) {
            chunk.copy_from_slice(&n.to_le_bytes());
        }
        let mut reader = file.take(info.nFileSizeLow as u64 + 1);
        let mut hash = Sha256::new();
        let mut block = [0; 16384];
        let mut size = 0;
        loop {
            let n = reader.read(&mut block).map_err(|_| ())?;
            if n == 0 {
                break;
            }
            size += n;
            hash.update(&block[..n]);
        }
        if size != info.nFileSizeLow as usize {
            return Err(());
        }
        Ok(Self {
            id,
            digest: hash.finalize().into(),
        })
    }

    // One versioned value, including the *exact* REG_SZ bytes. Checksum detects
    // partial/corrupt data. It is not an access boundary against the same user.
    fn record(&self, raw: &[u8]) -> Vec<u8> {
        let mut v = b"HS1\x01".to_vec();
        v.extend(self.id);
        v.extend(self.digest);
        v.extend(raw);
        v.extend_from_slice(&Sha256::digest(&v));
        v
    }
    fn parse(v: &[u8]) -> Result<(Self, &[u8]), ()> {
        if v.len() <= 80 || v.len() > 80 + LIMIT * 2 || !v.starts_with(b"HS1\x01") {
            return Err(());
        }
        let (payload, sum) = v.split_at(v.len() - 32);
        if Sha256::digest(payload)[..] != *sum {
            return Err(());
        }
        let raw = &payload[48..];
        if raw.len() % 2 != 0 {
            return Err(());
        }
        Ok((
            Self {
                id: v[4..16].try_into().unwrap(),
                digest: v[16..48].try_into().unwrap(),
            },
            raw,
        ))
    }
}

// Only canonical commands we could have written are eligible for relocation.
// Never probe arbitrary commands, device/UNC paths or embedded arguments.
fn previous(raw: &[u8]) -> Option<PathBuf> {
    let s = String::from_utf16(
        &raw.chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect::<Vec<_>>(),
    )
    .ok()?;
    let p = s.strip_prefix('"')?.strip_suffix("\"\0")?;
    let p = p.strip_prefix(r"\\?\").unwrap_or(p);
    if !matches!(p.as_bytes(), [b'a'..=b'z' | b'A'..=b'Z', b':', b'\\', ..])
        || p[3..].contains(['\0', '"', ':', '/', '*', '?', '<', '>', '|'])
        || p[3..]
            .split('\\')
            .any(|s| s.is_empty() || s.ends_with([' ', '.']))
        || !p.to_ascii_lowercase().ends_with(".exe")
    {
        return None;
    }
    let path = PathBuf::from(&s[1..s.len() - 2]);
    (raw.len() <= LIMIT * 2 && encode(&path) == raw).then_some(path)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Location {
    Present,
    Missing,
    MissingParent,
    Unknown,
}
fn location(path: &Path) -> Location {
    let Some(root) = path.ancestors().last() else {
        return Location::Unknown;
    };
    let root: Vec<_> = root.as_os_str().encode_wide().chain([0]).collect();
    const FIXED: u32 = 3;
    if unsafe { GetDriveTypeW(root.as_ptr()) } != FIXED {
        return Location::Unknown;
    }
    let chain: Vec<_> = path.ancestors().collect();
    for item in chain.into_iter().rev() {
        match fs::symlink_metadata(item) {
            Ok(m) => {
                let flags = m.file_attributes();
                if flags
                    & (FILE_ATTRIBUTE_OFFLINE
                        | FILE_ATTRIBUTE_RECALL_ON_OPEN
                        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
                    != 0
                    || m.file_type().is_symlink()
                    || (item == path && !m.is_file())
                    || (item != path && !m.is_dir())
                {
                    return Location::Unknown;
                }
            }
            Err(e) if matches!(e.raw_os_error(), Some(2 | 3)) && item.parent().is_some() => {
                return if item == path && e.raw_os_error() == Some(2) {
                    Location::Missing
                } else {
                    Location::MissingParent
                };
            }
            Err(_) => return Location::Unknown,
        }
    }
    Location::Present
}
fn moved(last: &Identity, now: &Identity, old: Location) -> bool {
    last.digest == now.digest
        && (old == Location::Missing
            || (old == Location::MissingParent && last.id == now.id && last.id[4..] != [0; 8]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Missing,
    Owned,
    Copy,
    Other,
    Disabled,
    Restricted,
    Unreadable,
}
#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    run: Option<Vec<u8>>,
    saved: Option<Vec<u8>>,
    legacy: bool,
    allowed: bool,
    restricted: bool,
}
impl Snapshot {
    fn read(store: &Store) -> Result<Self, ()> {
        let k = Key::open(RUN, false)?;
        let value = |n| {
            k.as_ref()
                .map(|k| k.get(n, REG_SZ))
                .transpose()
                .map(Option::flatten)
        };
        Ok(Self {
            run: value(APP)?,
            saved: store.key.get(RECORD, REG_BINARY)?,
            legacy: value(OLD_RUN)?.is_some(),
            allowed: permitted(APP)?,
            restricted: restricted()?,
        })
    }
    fn last(&self) -> Result<Option<Identity>, ()> {
        match self.saved.as_deref() {
            None | Some(OFF) => Ok(None),
            Some(record) => {
                let (identity, raw) = Identity::parse(record)?;
                Ok((Some(raw) == self.run.as_deref()).then_some(identity))
            }
        }
    }
    fn inspect(&self, exe: &Path) -> Result<State, ()> {
        if self.restricted {
            return Ok(State::Restricted);
        }
        if self.legacy {
            return Ok(State::Other);
        }
        let last = self.last()?;
        // A system veto must not disguise an unrelated command as our own.
        let state = match &self.run {
            None => State::Missing,
            Some(raw) if owns(raw, exe) || target(exe).is_ok_and(|p| p != exe && owns(raw, &p)) => {
                State::Owned
            }
            Some(raw) if last.is_some() && previous(raw).is_some() => State::Copy,
            Some(_) => return Ok(State::Other),
        };
        Ok(self.with_permission(state))
    }
    fn with_permission(&self, state: State) -> State {
        if self.allowed { state } else { State::Disabled }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct Startup {
    state: State,
    snapshot: Option<Snapshot>,
}

impl Startup {
    pub fn enabled(&self) -> bool {
        self.state == State::Owned
    }
    pub fn disabled_by_windows(&self) -> bool {
        self.state == State::Disabled
    }
    fn permission_restored(&self, old: &Self) -> bool {
        old.disabled_by_windows()
            && matches!(self.state, State::Owned | State::Copy)
            && matches!((&old.snapshot, &self.snapshot), (Some(a), Some(b))
                if !a.allowed && b.allowed && a.run.is_some() && a.run == b.run && a.saved == b.saved
                    && (self.state == State::Owned || b.saved.is_some()))
    }
    pub fn issue(&self, en: bool) -> Option<&'static str> {
        let text = match self.state {
            State::Copy => [
                "В автозапуске зарегистрирована другая копия HecLoop. Включите настройку, чтобы использовать текущее расположение.",
                "Another copy of HecLoop is registered. Enable this option to use the current location.",
            ],
            State::Disabled => [
                "Автозапуск отключён в Windows. Нажмите, чтобы открыть настройки автозагрузки.",
                "Startup is disabled in Windows. Select this option to open Startup settings.",
            ],
            State::Restricted => [
                "Автозапуск ограничен системной политикой.",
                "Startup is restricted by system policy.",
            ],
            State::Other => [
                "В автозапуске зарегистрирована другая команда. Её запись защищена.",
                "Another startup command is registered. Its entry is protected.",
            ],
            State::Unreadable => [
                "Не удалось прочитать настройки автозапуска.",
                "Unable to read the startup settings.",
            ],
            _ => return None,
        };
        Some(text[en as usize])
    }
    pub fn error(&self, en: bool) -> &'static str {
        match self.state {
            State::Disabled => [
                "Откройте «Параметры» → «Приложения» → «Автозагрузка» и включите HecLoop.",
                "Open Windows Settings > Apps > Startup to enable HecLoop.",
            ][en as usize],
            State::Copy | State::Missing | State::Owned => [
                "Не удалось обновить настройки автозапуска.",
                "Unable to update the startup settings.",
            ][en as usize],
            _ => self.issue(en).unwrap(),
        }
    }
}

fn alone(hwnd: HWND) -> bool {
    let class = wide("TenKeyClickerWindow");
    unsafe {
        FindWindowW(class.as_ptr(), null()) == hwnd
            && FindWindowExW(null_mut(), hwnd, class.as_ptr(), null()).is_null()
    }
}

// A legacy entry in another folder can be offered for explicit reassignment
// if the original is still available and byte-identical to this build or a
// verified predecessor. Read it as bounded local data only.
fn legacy_copy(s: &Snapshot, exe: &Path) -> Option<(Vec<u8>, Identity)> {
    if s.saved.is_some() || s.legacy || !s.allowed || s.restricted {
        return None;
    }
    let raw = s.run.as_ref()?;
    let p = previous(raw)?;
    if !p.file_name()?.to_str()?.eq_ignore_ascii_case("HecLoop.exe")
        || owns(raw, exe)
        || location(&p) != Location::Present
    {
        return None;
    }
    let id = Identity::read(&p).ok()?;
    const PREVIOUS: [[u8; 32]; 2] = [
        [
            78, 250, 233, 234, 174, 208, 88, 60, 132, 169, 234, 5, 83, 20, 75, 120, 131, 140, 151,
            26, 53, 247, 25, 185, 192, 88, 149, 197, 224, 73, 217, 114,
        ],
        [
            206, 199, 78, 135, 40, 243, 147, 191, 246, 143, 43, 217, 171, 11, 234, 239, 225, 219,
            230, 142, 78, 156, 184, 224, 243, 58, 192, 94, 29, 202, 15, 186,
        ],
    ];
    (PREVIOUS.contains(&id.digest) || Identity::read(exe).ok()?.digest == id.digest)
        .then(|| (raw.clone(), id))
}

impl Store {
    pub fn startup(&self) -> Startup {
        let snapshot = Snapshot::read(self).ok();
        let mut state = snapshot
            .as_ref()
            .and_then(|s| s.inspect(&std::env::current_exe().ok()?).ok())
            .unwrap_or(State::Unreadable);
        if state == State::Other
            && let Some(s) = &snapshot
            && s.saved.is_none()
            && !s.legacy
            && let Some((raw, _)) = &self.legacy_copy
            && s.run.as_ref() == Some(raw)
        {
            // A cached file identity is not permission to change a disabled entry.
            state = s.with_permission(State::Copy);
        }
        Startup { state, snapshot }
    }
    // Reuse the full move check once on an observed Windows grant. No
    // recovery on an ordinary refresh, deletion or a changed command.
    pub fn refresh_registration(&self, old: &Startup, hwnd: HWND) -> (Startup, bool) {
        let next = self.startup();
        if next.permission_restored(old) {
            let failed = self.change(&next, hwnd, true).is_err();
            return (self.startup(), failed);
        }
        (next, false)
    }
    pub fn initialize_startup(&mut self, hwnd: HWND) -> Result<(), ()> {
        if !alone(hwnd) {
            return Ok(());
        }
        self.migrate_startup()?;
        let seen = self.startup();
        match seen.state {
            State::Other => {
                if let Some(s) = seen.snapshot {
                    self.legacy_copy = legacy_copy(&s, &std::env::current_exe().map_err(|_| ())?);
                }
                Ok(())
            }
            State::Owned | State::Copy => self.change(&seen, hwnd, true),
            State::Unreadable => Err(()),
            _ => Ok(()),
        }
    }
    pub fn set_startup(&self, seen: &Startup, hwnd: HWND) -> Result<(), ()> {
        self.change(seen, hwnd, false)
    }
    fn change(&self, seen: &Startup, hwnd: HWND, automatic: bool) -> Result<(), ()> {
        let _lock = WriteLock::wait(0)?;
        let before = seen.snapshot.as_ref().ok_or(())?;
        if !before.allowed || !alone(hwnd) || self.startup() != *seen {
            return Err(());
        }
        let exe = std::env::current_exe().map_err(|_| ())?;
        let off = !automatic && seen.enabled();
        let mut verify_path = None;
        let (desired, record) = if off {
            (None, OFF.to_vec())
        } else {
            if !matches!(seen.state, State::Missing | State::Owned | State::Copy) {
                return Err(());
            }
            let now = Identity::read(&exe)?;
            let raw = if seen.enabled() {
                before.run.clone().ok_or(())?
            } else {
                if seen.state == State::Copy {
                    let confirmed = before.last()?;
                    let last = match confirmed.as_ref() {
                        Some(id) => id,
                        None if !automatic && before.saved.is_none() => {
                            &self.legacy_copy.as_ref().ok_or(())?.1
                        }
                        _ => return Err(()),
                    };
                    let old = previous(before.run.as_ref().ok_or(())?).ok_or(())?;
                    let loc = location(&old);
                    if loc == Location::Unknown || (confirmed.is_none() && loc != Location::Present)
                    {
                        return Err(());
                    }
                    if automatic {
                        if !moved(last, &now, loc) {
                            return Ok(());
                        }
                    } else if loc == Location::Present
                        && Identity::read(&old)?.digest != last.digest
                    {
                        return Err(());
                    }
                    verify_path = Some((old, loc));
                } else if automatic {
                    return Err(());
                }
                command()?
            };
            let record = now.record(&raw);
            (Some(raw), record)
        };
        if before.run == desired && before.saved.as_ref() == Some(&record) {
            return Ok(());
        }
        // Revalidate after file I/O, immediately before replacing the one value.
        // Windows does not offer compare-and-swap for a Run value.
        if before.run != desired {
            let key = Key::open(RUN, true)?.ok_or(())?;
            if verify_path.is_some_and(|(path, expected)| location(&path) != expected)
                || !alone(hwnd)
                || self.startup() != *seen
                || key.get(APP, REG_SZ)? != before.run
            {
                return Err(());
            }
            match &desired {
                Some(raw) => key.set(APP, REG_SZ, raw)?,
                None => remove_value(&key, APP)?,
            }
        }
        let after = Snapshot::read(self)?;
        if after.saved != before.saved
            || after.run != desired
            || after.inspect(&exe)? != if off { State::Missing } else { State::Owned }
        {
            return Err(());
        }
        if after.saved.as_ref() != Some(&record) {
            self.key.set(RECORD, REG_BINARY, &record)?;
        }
        let checked = Snapshot::read(self)?;
        if checked.run != desired
            || checked.saved != Some(record)
            || checked.legacy
            || checked.restricted
            || !checked.allowed
        {
            return Err(());
        }
        Ok(())
    }
}

// A separate key-name notification covers creation/deletion of the three
// watched keys, including the first time Explorer creates StartupApproved.
// Value notifications are restricted to the exact keys. No polling or worker.
const PARENT: &str = r"Software\Microsoft\Windows\CurrentVersion";
struct Watch {
    name: &'static str,
    _key: Key,
    signal: Signal,
}
impl Watch {
    fn arm(name: &'static str) -> Option<Self> {
        let key = Key::open(name, false).ok()??;
        let signal = Signal::new()?;
        let structure = name == PARENT;
        let flags = if structure {
            REG_NOTIFY_CHANGE_NAME
        } else {
            REG_NOTIFY_CHANGE_LAST_SET
        };
        if unsafe { RegNotifyChangeKeyValue(key.0, structure.into(), flags, signal.raw(), 1) } != 0
        {
            return None;
        }
        Some(Self {
            name,
            _key: key,
            signal,
        })
    }
}
pub struct StartupEvents(Vec<Watch>);
impl StartupEvents {
    pub fn new() -> Self {
        Self(
            [PARENT, RUN, APPROVED, EXPLORER]
                .into_iter()
                .filter_map(Watch::arm)
                .collect(),
        )
    }
    pub fn next(&mut self, msg: &mut MSG) -> bool {
        unsafe {
            while !self.0.is_empty() {
                let mut events = [null_mut(); 4];
                for (slot, w) in events.iter_mut().zip(&self.0) {
                    *slot = w.signal.raw();
                }
                let n = self.0.len() as u32;
                let result = MsgWaitForMultipleObjectsEx(
                    n,
                    events.as_ptr(),
                    INFINITE,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
                if result == WAIT_FAILED {
                    self.0.clear();
                    break;
                }
                if result < n {
                    let name = self.0.swap_remove(result as usize).name;
                    if name == PARENT {
                        self.0.clear();
                        *self = Self::new();
                    } else if let Some(w) = Watch::arm(name) {
                        self.0.push(w);
                    }
                    super::super::APP.with(|cell| {
                        if let Some(a) = cell.borrow_mut().as_mut() {
                            a.refresh_startup();
                        }
                    });
                }
                if PeekMessageW(msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    return msg.message != WM_QUIT;
                }
            }
            GetMessageW(msg, null_mut(), 0, 0) > 0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registration_requires_exact_confirmed_bytes() {
        let raw = encode(Path::new(r"C:\Путь 1\HecLoop.exe"));
        let identity = Identity {
            id: [1; 12],
            digest: [5; 32],
        };
        let mut data = identity.record(&raw);
        assert_eq!(Identity::parse(&data), Ok((identity, raw.as_slice())));
        for i in 0..data.len() {
            data[i] ^= 1;
            assert!(Identity::parse(&data).is_err());
            data[i] ^= 1;
        }
        let mut s = Snapshot {
            run: Some(raw),
            saved: Some(data),
            legacy: false,
            allowed: true,
            restricted: false,
        };
        let here = Path::new(r"D:\HecLoop.exe");
        assert_eq!(s.inspect(here), Ok(State::Copy));
        s.allowed = false;
        assert_eq!(s.inspect(here), Ok(State::Disabled));
        s.allowed = true;
        s.restricted = true;
        assert_eq!(s.inspect(here), Ok(State::Restricted));
        s.restricted = false;
        s.run = Some(encode(Path::new(r"C:\Other\HecLoop.exe")));
        assert_eq!(s.inspect(here), Ok(State::Other));
        s.run = None;
        assert_eq!(s.inspect(here), Ok(State::Missing));
    }
    fn sample(allowed: bool, path: &str) -> Startup {
        let here = Path::new(r"C:\App\HecLoop.exe");
        let raw = encode(Path::new(path));
        let saved = Identity {
            id: [5; 12],
            digest: [7; 32],
        }
        .record(&raw);
        let snapshot = Snapshot {
            run: Some(raw),
            saved: Some(saved),
            legacy: false,
            allowed,
            restricted: false,
        };
        Startup {
            state: snapshot.inspect(here).unwrap(),
            snapshot: Some(snapshot),
        }
    }
    #[test]
    fn only_an_external_grant_for_the_unchanged_entry_rechecks_a_move() {
        for p in [r"C:\App\HecLoop.exe", r"D:\Old\HecLoop.exe"] {
            let blocked = sample(false, p);
            let mut granted = sample(true, p);
            assert!(blocked.disabled_by_windows() && !blocked.enabled());
            assert!(!blocked.permission_restored(&blocked));
            assert!(!blocked.permission_restored(&granted));
            assert!(granted.permission_restored(&blocked));
            assert!(!granted.permission_restored(&granted));
            assert!(!granted.permission_restored(&sample(false, r"E:\Other\HecLoop.exe")));
            granted.snapshot.as_mut().unwrap().saved = None;
            assert!(!granted.permission_restored(&blocked));
        }
    }
    #[test]
    fn cached_legacy_copy_obeys_the_live_permission_and_requires_manual_selection() {
        let mut blocked = sample(false, r"D:\Old\HecLoop.exe");
        let s = blocked.snapshot.as_mut().unwrap();
        s.saved = None;
        assert_eq!(s.with_permission(State::Copy), State::Disabled);
        let mut granted = sample(true, r"D:\Old\HecLoop.exe");
        let s = granted.snapshot.as_mut().unwrap();
        s.saved = None;
        assert_eq!(s.with_permission(State::Copy), State::Copy);
        assert!(!granted.permission_restored(&blocked));
    }
    #[test]
    fn disabled_does_not_override_conflicts_policy_or_corruption() {
        let here = Path::new(r"C:\App\HecLoop.exe");
        let mut s = sample(false, here.to_str().unwrap()).snapshot.unwrap();
        s.restricted = true;
        assert_eq!(s.inspect(here), Ok(State::Restricted));
        s.restricted = false;
        s.legacy = true;
        assert_eq!(s.inspect(here), Ok(State::Other));
        s.legacy = false;
        s.run = Some(encode(Path::new(r"C:\Other\HecLoop.exe")));
        assert_eq!(s.inspect(here), Ok(State::Other));
        s.saved = Some(vec![0]);
        assert_eq!(s.inspect(here), Err(()));
    }
    #[test]
    fn move_requires_known_location_and_identity() {
        let old = Identity {
            id: [1; 12],
            digest: [3; 32],
        };
        let mut new = Identity {
            id: [2; 12],
            digest: [3; 32],
        };
        assert!(moved(&old, &new, Location::Missing));
        assert!(!moved(&old, &new, Location::MissingParent));
        assert!(moved(&old, &old, Location::MissingParent));
        assert!(!moved(&old, &old, Location::Present));
        assert!(!moved(&old, &old, Location::Unknown));
        new.digest[0] = 1;
        assert!(!moved(&old, &new, Location::Missing));
    }
    #[test]
    fn no_probes_for_invalid_or_remote_commands() {
        for p in [
            r"\\server\folder\HecLoop.exe",
            r"C:\folder\..\HecLoop.exe",
            r"C:\a.exe:foo.exe",
            r#"C:\a.exe" "/b.exe"#,
            r"HecLoop.exe",
        ] {
            assert!(previous(&encode(Path::new(p))).is_none());
        }
        for p in [r"C:\A B\HecLoop.exe", r"D:\Папка\测试.exe"] {
            assert_eq!(
                previous(&encode(Path::new(p))).as_deref(),
                Some(Path::new(p))
            );
        }
    }
}
