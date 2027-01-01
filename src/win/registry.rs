use super::*;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::System::Registry::*;
const V3: &str = "Software\\TenKeyClicker\\3.0";
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const CURRENT: &str = r"Software\Hector Geek\HecLoop";
const OLD_RUN: &str = "TenKeyClicker";
const APP: &str = NAME;
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
impl Key {
    fn open(path: &str, create: bool) -> Result<Option<Self>, ()> {
        let mut h = null_mut();
        let name = wide(path);
        unsafe {
            let result = if create {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    name.as_ptr(),
                    0,
                    null(),
                    0,
                    KEY_READ | KEY_SET_VALUE,
                    null(),
                    &mut h,
                    null_mut(),
                )
            } else {
                RegOpenKeyExW(HKEY_CURRENT_USER, name.as_ptr(), 0, KEY_READ, &mut h)
            };
            match result {
                0 => Ok(Some(Self(h))),
                ERROR_FILE_NOT_FOUND if !create => Ok(None),
                _ => Err(()),
            }
        }
    }
    fn get(&self, name: &str, kind: u32) -> Result<Option<Vec<u8>>, ()> {
        unsafe {
            let name = wide(name);
            let mut ty = 0;
            let mut len = 0;
            match RegQueryValueExW(self.0, name.as_ptr(), null(), &mut ty, null_mut(), &mut len) {
                ERROR_FILE_NOT_FOUND => return Ok(None),
                0 => {}
                _ => return Err(()),
            }
            if kind != ty || len > 65536 {
                return Ok(Some(Vec::new()));
            }
            let mut b = vec![0; len as usize];
            if RegQueryValueExW(
                self.0,
                name.as_ptr(),
                null(),
                &mut ty,
                b.as_mut_ptr(),
                &mut len,
            ) != 0
                || ty != kind
                || len as usize != b.len()
            {
                return Err(());
            }
            Ok(Some(b))
        }
    }
    fn set(&self, n: &str, t: u32, b: &[u8]) -> Result<(), ()> {
        unsafe {
            if RegSetValueExW(self.0, wide(n).as_ptr(), 0, t, b.as_ptr(), b.len() as u32) != 0
                || self.get(n, t)?.as_deref() != Some(b)
            {
                return Err(());
            }
            Ok(())
        }
    }
    fn num(&self, n: &str, d: u32) -> Result<u32, ()> {
        Ok(self
            .get(&format!("Settings.{n}"), REG_DWORD)?
            .and_then(|b| b.try_into().ok())
            .map(u32::from_le_bytes)
            .unwrap_or(d))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveError {
    Busy,
    Access,
    Conflict,
    Corrupt,
    Unsupported,
    Storage,
}
impl SaveError {
    pub fn retry(self, attempt: usize) -> Option<u32> {
        if matches!(self, Self::Busy | Self::Storage) {
            [500, 1000, 2000, 5000].get(attempt).copied()
        } else {
            None
        }
    }
    pub fn message(self, en: bool) -> &'static str {
        use SaveError::*;
        (match self {
            Busy => [
                "Настройки заняты. Повторите сохранение позже.",
                "Settings are busy. Try saving again later.",
            ],
            Access => [
                "Нет доступа к записи настроек.",
                "Windows denied write access to settings.",
            ],
            Conflict => [
                "Настройки изменены другой копией. Перезапустите HecLoop.",
                "Another instance changed settings. Restart HecLoop.",
            ],
            Corrupt => [
                "Повреждены настройки. Проверьте сохранённые данные.",
                "Invalid settings. Check the saved data.",
            ],
            Unsupported => [
                "Настройки созданы более новой версией HecLoop.",
                "Settings require a newer version of HecLoop.",
            ],
            Storage => [
                "Не удалось записать настройки в реестр.",
                "Could not save settings in the registry.",
            ],
        })[en as usize]
    }
}
impl Key {
    fn snapshot(&self, n: &str, b: &[u8]) -> Result<(), SaveError> {
        let result = unsafe {
            RegSetValueExW(
                self.0,
                wide(n).as_ptr(),
                0,
                REG_BINARY,
                b.as_ptr(),
                b.len() as u32,
            )
        };
        match result {
            ERROR_ACCESS_DENIED => Err(SaveError::Access),
            0 if self.get(n, REG_BINARY).ok().flatten().as_deref() == Some(b) => Ok(()),
            _ => Err(SaveError::Storage),
        }
    }
}
struct WriteLock(Handle);
impl WriteLock {
    fn acquire() -> Result<Self, ()> {
        Self::wait(1000)
    }
    fn wait(timeout: u32) -> Result<Self, ()> {
        unsafe {
            let h = Handle::new(CreateMutexW(
                null(),
                0,
                wide("Local\\TenKeyClicker3.Settings").as_ptr(),
            ))
            .ok_or(())?;
            if !matches!(
                WaitForSingleObject(h.0, timeout),
                WAIT_OBJECT_0 | WAIT_ABANDONED
            ) {
                return Err(());
            }
            Ok(Self(h))
        }
    }
}
impl Drop for WriteLock {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0.0);
        }
    }
}
fn recover(current: Option<&[u8]>, previous: Option<&[u8]>) -> Result<Config, ()> {
    if current
        .is_some_and(|b| b.starts_with(b"TKC3") && b.get(4).is_some_and(|v| *v > SNAPSHOT_VERSION))
    {
        return Err(());
    }
    previous.and_then(Config::decode).ok_or(())
}
pub struct Store {
    key: Key,
    legacy_copy: Option<(Vec<u8>, startup::Identity)>,
    base: Option<Vec<u8>>,
    pub warning: bool,
    pub screen: Option<placement::Screen>,
    pending: Option<Vec<u8>>,
}
// Probe without creating a snapshot while 3.0.1 may still be editing it.
pub fn single_instance() -> Result<bool, ()> {
    let _lock = WriteLock::acquire()?;
    for path in [CURRENT, V3] {
        if let Some(key) = Key::open(path, false)? {
            let now = key.get("Current", REG_BINARY)?;
            if let Some(config) = now.as_deref().and_then(Config::decode) {
                return Ok(config.single);
            }
            let prev = key.get("Previous", REG_BINARY)?;
            if now.is_some() || prev.is_some() {
                return Ok(recover(now.as_deref(), prev.as_deref())?.single);
            }
        }
    }
    match Key::open(r"Software\TenKeyClicker", false)? {
        Some(key) => Ok(key.num("SingleInstance", 1)? != 0),
        None => Ok(true),
    }
}
impl Store {
    pub fn open() -> Result<(Self, Config), ()> {
        let (mut store, cfg) = Self::read(CURRENT, V3, r"Software\TenKeyClicker")?;
        store.screen = store
            .key
            .get("WindowDisplay", REG_BINARY)
            .ok()
            .flatten()
            .and_then(|bytes| placement::Screen::decode(&bytes, cfg.rect));
        Ok((store, cfg))
    }
    pub fn note_display(&mut self, screen: placement::Screen, r: [i32; 4]) {
        self.pending = Some(screen.encode(r));
        self.screen = Some(screen);
    }
    fn finish_display(&mut self) -> Result<(), SaveError> {
        if let Some(data) = &self.pending {
            self.key
                .set("WindowDisplay", REG_BINARY, data)
                .map_err(|_| SaveError::Storage)?;
            self.pending = None;
        }
        Ok(())
    }
    fn read(current: &str, previous: &str, legacy: &str) -> Result<(Self, Config), ()> {
        let lock = WriteLock::acquire()?;
        let k = Key::open(current, true)?.ok_or(())?;
        let base = k.get("Current", REG_BINARY)?;
        let mut store = Self {
            key: k,
            legacy_copy: None,
            screen: None,
            pending: None,
            base,
            warning: false,
        };
        if let Some(ref b) = store.base
            && let Some(c) = Config::decode(b)
        {
            if b[4] == 1 {
                store.save(&c).map_err(|_| ())?;
            }
            return Ok((store, c));
        }
        let prev = store.key.get("Previous", REG_BINARY)?;
        let mut cfg = Config::default();
        if store.base.is_some() || prev.is_some() {
            cfg = recover(store.base.as_deref(), prev.as_deref())?;
            store.warning = true;
        } else if let Some(old) = Key::open(previous, false)?
            && let (cur, backup) = (
                old.get("Current", REG_BINARY)?,
                old.get("Previous", REG_BINARY)?,
            )
            && (cur.is_some() || backup.is_some())
        {
            // Never fall through to 2.x defaults when a 3.x snapshot exists.
            if let Some(valid) = cur.as_deref().and_then(Config::decode) {
                cfg = valid;
            } else {
                cfg = recover(cur.as_deref(), backup.as_deref())?;
                store.warning = true;
            }
        } else if let Some(old) = Key::open(legacy, false)? {
            cfg.edit().choose_target(Binding::Diablo, false);
            for i in 0..SLOTS {
                let bytes = old.get(&format!("Profile{i:02}"), REG_BINARY)?;
                let mut p = bytes.as_deref().and_then(Profile::from_legacy);
                if i == 0 && p.is_none() {
                    p = old
                        .get("Profile00Safe", REG_BINARY)?
                        .as_deref()
                        .and_then(Profile::from_legacy);
                }
                if p.is_some() {
                    cfg.profiles[i] = p;
                } else if bytes.is_some() {
                    store.warning = true
                }
            }
            cfg.dark = old.num("DarkTheme", 1)? == 1;
            cfg.en = old.num("EnglishLanguage", 0)? == 1;
            cfg.single = old.num("SingleInstance", 1)? != 0;
            cfg.tray = old.num("StartInTray", 0)? == 1;
            cfg.top = old.num("AlwaysOnTop", 0)? == 1;
            cfg.maximized = old.num("WindowMaximized", 0)? == 1;
            cfg.rect[2] = old.num("WindowWidth", 1080)?.clamp(644, 4096) as i32;
            cfg.rect[3] = old.num("WindowHeight", 754)?.clamp(455, 3072) as i32;
        }
        // The named mutex is recursive. Keep it until the new snapshot verifies.
        store.save(&cfg).map_err(|_| ())?;
        if store
            .key
            .get("Current", REG_BINARY)?
            .as_deref()
            .and_then(Config::decode)
            .as_ref()
            != Some(&cfg)
        {
            return Err(());
        }
        drop(lock);
        Ok((store, cfg))
    }
    pub fn save(&mut self, c: &Config) -> Result<(), SaveError> {
        let new = c.encode();
        if self.base.as_ref() == Some(&new) && self.pending.is_none() {
            return Ok(());
        }
        if Config::decode(&new).as_ref() != Some(c) {
            return Err(SaveError::Corrupt);
        }
        // A competing writer should not freeze interactive profile edits.
        let _lock = WriteLock::wait(0).map_err(|_| SaveError::Busy)?;
        let current = self
            .key
            .get("Current", REG_BINARY)
            .map_err(|_| SaveError::Storage)?;
        if current != self.base {
            return Err(match current.as_deref() {
                Some(b)
                    if b.starts_with(b"TKC3")
                        && b.get(4).is_some_and(|v| *v > SNAPSHOT_VERSION) =>
                {
                    SaveError::Unsupported
                }
                Some(b) if Config::decode(b).is_none() => SaveError::Corrupt,
                _ => SaveError::Conflict,
            });
        }
        if current.as_ref() == Some(&new) {
            return self.finish_display();
        }
        if let Some(valid) = self.base.as_ref().filter(|b| Config::decode(b).is_some()) {
            self.key.snapshot("Previous", valid)?
        } else if self.base.is_none() {
            self.key.snapshot("Previous", &new)?
        }
        self.key.snapshot("Current", &new)?;
        self.base = Some(new);
        self.finish_display()
    }
}
mod startup;
pub use startup::{Startup, StartupEvents};
use startup::{command, permitted, restricted};
// A 3.0.1 startup value contains just a quoted absolute executable path.
// Do not copy an arbitrary command, arguments or a foreign program into Run.
fn old_command(data: &[u8], current: &std::path::Path) -> bool {
    if !data.len().is_multiple_of(2) {
        return false;
    }
    let words: Vec<_> = data
        .chunks_exact(2)
        .map(|x| u16::from_le_bytes([x[0], x[1]]))
        .collect();
    let Ok(value) = String::from_utf16(&words) else {
        return false;
    };
    let Some(path) = value.strip_prefix('"').and_then(|v| v.strip_suffix("\"\0")) else {
        return false;
    };
    // The 3.0.1 registration belongs to this portable installation only
    // when the entire quoted sibling path matches. Never follow a foreign Run entry.
    !path.contains(['"', '\0']) && owns(data, &current.with_file_name("TenKeyClicker.exe"))
}
fn remove_value(key: &Key, name: &str) -> Result<(), ()> {
    match unsafe { RegDeleteValueW(key.0, wide(name).as_ptr()) } {
        0 | ERROR_FILE_NOT_FOUND => Ok(()),
        _ => Err(()),
    }
}
impl Store {
    pub fn migrate_startup(&self) -> Result<(), ()> {
        self.migrate_run(RUN)
    }
    fn migrate_run(&self, path: &str) -> Result<(), ()> {
        let _lock = WriteLock::acquire()?;
        const DONE: &str = "StartupMigrated";
        if self.key.get(DONE, REG_DWORD)?.as_deref() == Some(&1u32.to_le_bytes()) {
            return Ok(());
        }
        if let Some(read) = Key::open(path, false)?
            && let Some(old) = read.get(OLD_RUN, REG_SZ)?
        {
            if !old_command(&old, &std::env::current_exe().map_err(|_| ())?)
                || (path == RUN && (restricted()? || !permitted(OLD_RUN)? || !permitted(APP)?))
            {
                return Err(());
            }
            let dest = command()?;
            let k = Key::open(path, true)?.ok_or(())?;
            let present = k.get(APP, REG_SZ)?;
            if present.as_ref().is_some_and(|v| v != &dest) {
                return Err(());
            }
            if k.get(OLD_RUN, REG_SZ)?.as_ref() != Some(&old)
                || k.get(APP, REG_SZ)? != present
                || (path == RUN && (restricted()? || !permitted(OLD_RUN)? || !permitted(APP)?))
            {
                return Err(());
            }
            if present.is_none() && k.set(APP, REG_SZ, &dest).is_err() {
                if k.get(APP, REG_SZ)?.as_ref() == Some(&dest) {
                    remove_value(&k, APP)?;
                }
                return Err(());
            }
            if k.get(APP, REG_SZ)?.as_ref() != Some(&dest)
                || k.get(OLD_RUN, REG_SZ)?.as_ref() != Some(&old)
                || remove_value(&k, OLD_RUN).is_err()
            {
                if present.is_none() && k.get(APP, REG_SZ)?.as_ref() == Some(&dest) {
                    remove_value(&k, APP)?;
                }
                return Err(());
            }
        }
        self.key.set(DONE, REG_DWORD, &1u32.to_le_bytes())
    }
}
// StartupApproved is owned by Explorer. Unknown formats must never be interpreted as consent.
fn approval(data: &[u8]) -> Result<bool, ()> {
    match data {
        [2 | 6, 0, 0, 0, ..] if data.len() == 12 => Ok(true),
        [3 | 7, 0, 0, 0, ..] if data.len() == 12 => Ok(false),
        _ => Err(()),
    }
}
fn owns(raw: &[u8], exe: &std::path::Path) -> bool {
    if raw.is_empty() || !raw.len().is_multiple_of(2) {
        return false;
    }
    let words: Vec<_> = raw
        .chunks_exact(2)
        .map(|x| u16::from_le_bytes([x[0], x[1]]))
        .collect();
    let Ok(text) = String::from_utf16(&words) else {
        return false;
    };
    let entry = text
        .strip_suffix('\0')
        .unwrap_or(&text)
        .trim_matches([' ', '\t']);
    let path = entry
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(entry);
    if path.contains(['"', '\0']) || !std::path::Path::new(path).is_absolute() {
        return false;
    }
    // Compare the entire path, never just the basename or the command's prefix.
    let Some(actual) = exe.to_str() else {
        return false;
    };
    let normalize = |p: &str| p.strip_prefix(r"\\?\").unwrap_or(p).replace('/', r"\");
    let (a, b) = (normalize(path), normalize(actual));
    if a == b {
        return true;
    }
    // Don't resolve arbitrary network entries or follow a link to another copy.
    if a.starts_with(r"\\") || a.to_lowercase() != b.to_lowercase() {
        return false;
    }
    matches!((std::fs::canonicalize(a),std::fs::canonicalize(b)),(Ok(x),Ok(y)) if x==y)
}
#[test]
fn startup_identity_and_policy() {
    let exe = std::path::Path::new(r"C:\Тест 1\HecLoop (1).exe");
    let data = |v: &str| {
        v.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    for path in [
        r"C:\Тест 1\HecLoop (1).exe",
        r#""C:\Тест 1\HecLoop (1).exe""#,
        r"\\?\C:\Тест 1\HecLoop (1).exe",
    ] {
        assert!(owns(&data(path), exe));
        assert!(owns(&data(&format!("{path}\0")), exe));
    }
    for path in [
        r"D:\Тест 1\HecLoop (1).exe",
        r"C:\Temp\HecLoop (1).exe",
        r"C:\Тест 1\HecLoop.exe",
        r#""C:\Тест 1\HecLoop (1).exe" /install"#,
        "C:\\Тест 1\\HecLoop (1).exe\0x",
        "HecLoop (1).exe",
    ] {
        assert!(!owns(&data(path), exe));
    }
    for n in 0..10 {
        let mut bytes = [0; 12];
        bytes[0] = n;
        assert_eq!(
            approval(&bytes),
            match n {
                2 | 6 => Ok(true),
                3 | 7 => Ok(false),
                _ => Err(()),
            }
        );
    }
    assert!(approval(&[2]).is_err())
}
// Independent values preserve the TKC3 format and allow old profiles to round-trip.
pub fn auto_updates() -> bool {
    Key::open(CURRENT, false)
        .ok()
        .flatten()
        .and_then(|k| k.num("AutoUpdates", 0).ok())
        == Some(1)
}
impl Store {
    pub fn set_updates(&self, on: bool) -> Result<(), ()> {
        let _lock = WriteLock::wait(0)?;
        self.key.set(
            "Settings.AutoUpdates",
            REG_DWORD,
            &u32::from(on).to_le_bytes(),
        )
    }
    pub fn schedule(&self) -> hecloop::update_policy::Schedule {
        self.key
            .get("UpdateSchedule", REG_BINARY)
            .ok()
            .flatten()
            .map(|raw| hecloop::update_policy::Schedule::decode(&raw))
            .unwrap_or_default()
    }
    pub fn save_schedule(&self, schedule: &hecloop::update_policy::Schedule) -> Result<(), ()> {
        let encoded = schedule.encode();
        if self.key.get("UpdateSchedule", REG_BINARY)?.as_ref() == Some(&encoded) {
            return Ok(());
        }
        self.key.set("UpdateSchedule", REG_BINARY, &encoded)
    }
}

pub fn saved_binding() -> Option<Binding> {
    let raw = Key::open(CURRENT, false)
        .ok()??
        .get("Current", REG_BINARY)
        .ok()??;
    Some(Config::decode(&raw)?.active().target.clone())
}

#[cfg(test)]
#[test]
fn isolated_migration_backup_and_conflict() {
    let old = format!(r"Software\TKC-Test-{}-{}", std::process::id(), counter());
    let now = format!(r"{old}\Next");
    {
        let k = Key::open(&old, true).unwrap().unwrap();
        let mut p = Profile::new("Проверка");
        p.rows.insert(
            5,
            Row {
                key: 6,
                ..Row::EMPTY
            },
        );
        p.choose_target(Binding::Manual("meter.exe".into()), false);
        p.rows[0].ms = 10;
        k.set("Profile00", REG_BINARY, b"bad").unwrap();
        k.set("Profile00Safe", REG_BINARY, &p.legacy()).unwrap();
        k.set("Profile19", REG_BINARY, &{
            let mut q = p.clone();
            q.name = "Other".into();
            q.target = Binding::Diablo;
            q.legacy()
        })
        .unwrap();
        k.set("Settings.EnglishLanguage", REG_DWORD, &1u32.to_le_bytes())
            .unwrap();
        let (mut store, mut cfg) = Store::read(&now, &format!(r"{old}\Missing"), &old).unwrap();
        assert_eq!(cfg.active(), &p);
        assert!(cfg.en);
        let (mut stale, mut other) = Store::read(&now, &format!(r"{old}\Missing"), &old).unwrap();
        cfg.current = 19;
        store.save(&cfg).unwrap();
        other.dark = false;
        assert_eq!(stale.save(&other), Err(SaveError::Conflict));
        assert_eq!(
            Store::read(&now, &format!(r"{old}\Missing"), &old)
                .unwrap()
                .1
                .current,
            19
        );
        store.key.set("Current", REG_BINARY, b"broken").unwrap();
        let (r, c) = Store::read(&now, &format!(r"{old}\Missing"), &old).unwrap();
        assert!(r.warning);
        assert_eq!(c.active(), &p);
        assert_eq!(k.get("Profile00", REG_BINARY).unwrap().unwrap(), b"bad");
        r.key.set("Current", REG_BINARY, b"TKC3\x06\0\0\0").unwrap();
        assert!(Store::read(&now, &format!(r"{old}\Missing"), &old).is_err());
    }
    unsafe {
        assert_eq!(RegDeleteKeyW(HKEY_CURRENT_USER, wide(&now).as_ptr()), 0);
        assert_eq!(RegDeleteKeyW(HKEY_CURRENT_USER, wide(&old).as_ptr()), 0);
    }
}

#[cfg(test)]
pub(super) mod migration_tests {
    use super::*;
    pub(in crate::win) struct Sandbox(String);
    impl Sandbox {
        pub(in crate::win) fn new() -> Self {
            Self(format!(
                r"Software\HecLoop-Test-{}-{}",
                std::process::id(),
                counter()
            ))
        }
        pub(in crate::win) fn read(&self) -> Result<(Store, Config), ()> {
            Store::read(
                &format!(r"{}\New", self.0),
                &format!(r"{}\Old", self.0),
                &self.0,
            )
        }
        fn key(&self, name: &str) -> Key {
            Key::open(&format!(r"{}\{}", self.0, name), true)
                .unwrap()
                .unwrap()
        }
    }
    impl Drop for Sandbox {
        fn drop(&mut self) {
            unsafe {
                RegDeleteTreeW(HKEY_CURRENT_USER, wide(&self.0).as_ptr());
            }
        }
    }
    #[test]
    fn wheel_snapshots_recover_without_changing_older_settings() {
        let site = Sandbox::new();
        let (mut db, mut cfg) = site.read().unwrap();
        cfg.edit().choose_target(Binding::Everywhere, false);
        cfg.edit().rows.insert(
            5,
            Row {
                key: 6,
                ..Row::EMPTY
            },
        );
        cfg.edit().hot = 66;
        cfg.edit().rows[4].key = 115;
        db.save(&cfg).unwrap();
        let original = cfg.encode();
        assert_eq!(original[4], 2);
        cfg.edit().hot = 109;
        db.save(&cfg).unwrap();
        let wheel = cfg.encode();
        assert_eq!(wheel[4], 3);
        assert_eq!(
            db.key.get("Previous", REG_BINARY).unwrap().unwrap(),
            original
        );
        cfg.edit().hot = 110;
        db.save(&cfg).unwrap();
        assert_eq!(site.read().unwrap().1, cfg);
        db.key.set("Current", REG_BINARY, b"broken").unwrap();
        let (mut recovered, mut previous) = site.read().unwrap();
        assert!(recovered.warning);
        assert_eq!(previous.encode(), wheel);
        previous.edit().hot = 66;
        recovered.save(&previous).unwrap();
        assert_eq!(site.read().unwrap().1.encode(), original);
    }
    #[test]
    fn low_load_round_trip_preserves_raw_intervals_and_previous_snapshot() {
        let site = Sandbox::new();
        let (mut db, mut cfg) = site.read().unwrap();
        cfg.edit().rows[0].ms = 1;
        cfg.edit().rows[1].ms = 500;
        db.save(&cfg).unwrap();
        let old = cfg.encode();
        cfg.edit().low_load_mode_enabled = true;
        db.save(&cfg).unwrap();
        assert_eq!(db.key.get("Previous", REG_BINARY).unwrap().unwrap(), old);
        let (mut db, mut recovered) = site.read().unwrap();
        assert_eq!(recovered, cfg);
        assert_eq!(recovered.active().rows[0].effective_ms(true), 400);
        assert_eq!(recovered.active().rows[1].effective_ms(true), 500);
        recovered.edit().low_load_mode_enabled = false;
        db.save(&recovered).unwrap();
        assert_eq!(site.read().unwrap().1.encode(), old);
    }
    #[test]
    fn transfer_all_slots_once() {
        let site = Sandbox::new();
        let mut original = Config {
            current: 23,
            dark: false,
            en: true,
            tray: true,
            top: true,
            single: false,
            maximized: true,
            rect: [-840, 123, 840, 662],
            ..Default::default()
        };
        for (index, slot) in original.profiles.iter_mut().enumerate() {
            let mut profile = Profile::new(&format!("Профиль {index}"));
            if index % 2 != 0 {
                profile.target = Binding::Manual("Example.exe".into());
            }
            profile.hot = 9;
            profile.rows[0].on = true;
            profile.rows[0].ms = 51 + index as u32;
            profile.rows[0].hold = index % 2 == 0;
            *slot = Some(profile);
        }
        let old = site.key("Old");
        old.set("Current", REG_BINARY, &original.encode()).unwrap();
        let (mut store, mut cfg) = site.read().unwrap();
        assert_eq!(cfg, original);
        cfg.edit().rows[1].ms = 877;
        store.save(&cfg).unwrap();
        assert_eq!(site.read().unwrap().1, cfg);
        assert_eq!(
            old.get("Current", REG_BINARY).unwrap(),
            Some(original.encode())
        );
    }
    #[test]
    fn corrupt_source_does_not_seed_defaults() {
        let site = Sandbox::new();
        let old = site.key("Old");
        old.set("Current", REG_BINARY, b"broken").unwrap();
        assert!(site.read().is_err());
        let mut cfg = Config::default();
        cfg.edit().name = "Recovered".into();
        old.set("Previous", REG_BINARY, &cfg.encode()).unwrap();
        let (store, migrated) = site.read().unwrap();
        assert!(store.warning);
        assert_eq!(migrated, cfg);
        assert!(!site.read().unwrap().0.warning);
    }
    #[test]
    fn update_opt_in_is_independent_of_profiles() {
        let site = Sandbox::new();
        let (store, original) = site.read().unwrap();
        assert_eq!(store.key.num("AutoUpdates", 0), Ok(0));
        store.set_updates(true).unwrap();
        let mut schedule = store.schedule();
        schedule.checked(123, Some("\"v\"".into()), None);
        store.save_schedule(&schedule).unwrap();
        let (again, profile) = site.read().unwrap();
        assert_eq!(profile, original);
        assert_eq!(again.schedule(), schedule);
        assert_eq!(again.key.num("AutoUpdates", 0), Ok(1));
        again.set_updates(false).unwrap();
        assert_eq!(site.read().unwrap().0.key.num("AutoUpdates", 0), Ok(0));
    }
    #[test]
    fn startup_uses_one_verified_command() {
        let site = Sandbox::new();
        let run = site.key("Run");
        let path = format!(r"{}\Run", site.0);
        let store = site.read().unwrap().0;
        let bytes = |v: &str| {
            wide(v)
                .into_iter()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>()
        };
        let other = bytes(r#""C:\Demo\Other.exe""#);
        run.set(OLD_RUN, REG_SZ, &other).unwrap();
        assert!(store.migrate_run(&path).is_err());
        assert_eq!(run.get(OLD_RUN, REG_SZ).unwrap(), Some(other));
        assert!(run.get(APP, REG_SZ).unwrap().is_none());
        let foreign = bytes(r#""C:\Demo App\TenKeyClicker.exe""#);
        run.set(OLD_RUN, REG_SZ, &foreign).unwrap();
        assert!(store.migrate_run(&path).is_err());
        assert_eq!(run.get(OLD_RUN, REG_SZ).unwrap(), Some(foreign));
        assert!(run.get(APP, REG_SZ).unwrap().is_none());
        let sibling = std::env::current_exe()
            .unwrap()
            .with_file_name("TenKeyClicker.exe");
        let local = bytes(&format!(r#""{}""#, sibling.display()));
        run.set(OLD_RUN, REG_SZ, &local).unwrap();
        let existing = bytes(r#""C:\Different\HecLoop.exe""#);
        run.set(APP, REG_SZ, &existing).unwrap();
        assert!(store.migrate_run(&path).is_err());
        assert_eq!(run.get(APP, REG_SZ).unwrap(), Some(existing));
        assert_eq!(run.get(OLD_RUN, REG_SZ).unwrap(), Some(local));
        remove_value(&run, APP).unwrap();
        store.migrate_run(&path).unwrap();
        assert_eq!(run.get(APP, REG_SZ).unwrap(), Some(command().unwrap()));
        assert!(run.get(OLD_RUN, REG_SZ).unwrap().is_none());
        remove_value(&run, APP).unwrap();
        store.migrate_run(&path).unwrap();
        assert!(run.get(APP, REG_SZ).unwrap().is_none());
    }
}
#[test]
fn bounded_registry_retries() {
    use SaveError::*;
    assert_eq!(
        (0..6).filter_map(|i| Busy.retry(i)).collect::<Vec<_>>(),
        [500, 1000, 2000, 5000]
    );
    for error in [Access, Conflict, Corrupt, Unsupported] {
        assert!(error.retry(0).is_none());
        assert_ne!(error.message(true), error.message(false));
    }
}

#[test]
fn sibling_identity_requires_exact_owned_path() {
    let current = std::path::Path::new(r"C:\Тест 1\HecLoop.exe");
    for (path, ok) in [
        (r#""C:\Тест 1\TenKeyClicker.exe""#, true),
        (r#""C:\Тест 2\TenKeyClicker.exe""#, false),
        (r#""C:\Тест 1\TenKeyClicker.exe" /go"#, false),
        ("TenKeyClicker.exe", false),
    ] {
        let bytes: Vec<_> = wide(path).into_iter().flat_map(u16::to_le_bytes).collect();
        assert_eq!(old_command(&bytes, current), ok);
    }
}
