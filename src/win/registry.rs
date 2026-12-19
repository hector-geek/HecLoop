use super::*;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::System::Registry::*;
const V3: &str = "Software\\TenKeyClicker\\3.0";
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const APP: &str = "TenKeyClicker";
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
struct WriteLock(Handle);
impl WriteLock {
    fn acquire() -> Result<Self, ()> {
        unsafe {
            let h = Handle::new(CreateMutexW(
                null(),
                0,
                wide("Local\\TenKeyClicker3.Settings").as_ptr(),
            ))
            .ok_or(())?;
            if !matches!(
                WaitForSingleObject(h.0, 1000),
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
pub struct Store {
    key: Key,
    base: Option<Vec<u8>>,
    pub warning: bool,
}
impl Store {
    pub fn open() -> Result<(Self, Config), ()> {
        Self::read(V3, r"Software\TenKeyClicker")
    }
    fn read(current: &str, legacy: &str) -> Result<(Self, Config), ()> {
        let lock = WriteLock::acquire()?;
        let k = Key::open(current, true)?.ok_or(())?;
        let base = k.get("Current", REG_BINARY)?;
        let mut store = Self {
            key: k,
            base,
            warning: false,
        };
        if let Some(ref b) = store.base
            && let Some(c) = Config::decode(b)
        {
            return Ok((store, c));
        }
        let prev = store.key.get("Previous", REG_BINARY)?;
        let mut cfg = Config::default();
        if store.base.is_some() || prev.is_some() {
            if let Some(b) = store.base.as_ref()
                && b.starts_with(b"TKC3")
                && b.get(4).is_some_and(|v| *v > 1)
            {
                return Err(());
            }
            cfg = Config::decode(&prev.ok_or(())?).ok_or(())?;
            store.warning = true;
        } else if let Some(old) = Key::open(legacy, false)? {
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
        drop(lock);
        store.save(&cfg)?;
        Ok((store, cfg))
    }
    pub fn save(&mut self, c: &Config) -> Result<(), ()> {
        let new = c.encode();
        if self.base.as_ref() == Some(&new) {
            return Ok(());
        }
        if Config::decode(&new).as_ref() != Some(c) {
            return Err(());
        }
        let _lock = WriteLock::acquire()?;
        if self.key.get("Current", REG_BINARY)? != self.base {
            return Err(());
        }
        if let Some(valid) = self.base.as_ref().filter(|b| Config::decode(b).is_some()) {
            self.key.set("Previous", REG_BINARY, valid)?
        } else if self.base.is_none() {
            self.key.set("Previous", REG_BINARY, &new)?
        }
        self.key.set("Current", REG_BINARY, &new)?;
        self.base = Some(new);
        Ok(())
    }
}
fn command() -> Result<Vec<u8>, ()> {
    let p = std::env::current_exe().map_err(|_| ())?;
    let s: Vec<u16> = std::iter::once(34)
        .chain(p.as_os_str().encode_wide())
        .chain([34, 0])
        .collect();
    if s.len() > 260 {
        return Err(());
    }
    Ok(s.into_iter().flat_map(u16::to_le_bytes).collect())
}
pub fn startup() -> bool {
    if let Ok(Some(k)) = Key::open(RUN, false)
        && let Ok(Some(v)) = k.get(APP, REG_SZ)
    {
        return command().as_ref() == Ok(&v);
    }
    false
}
pub fn set_startup(on: bool) -> Result<(), ()> {
    let k = Key::open(RUN, true)?.ok_or(())?;
    if on {
        return k.set(APP, REG_SZ, &command()?);
    }
    if !startup() {
        return Err(());
    }
    if unsafe { RegDeleteValueW(k.0, wide(APP).as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(())
    }
}

#[cfg(test)]
#[test]
fn isolated_migration_backup_and_conflict() {
    let old = format!(r"Software\TKC-Test-{}-{}", std::process::id(), counter());
    let now = format!(r"{old}\Next");
    {
        let k = Key::open(&old, true).unwrap().unwrap();
        let mut p = Profile::new("Проверка");
        p.target = "meter.exe".into();
        p.rows[0].ms = 10;
        k.set("Profile00", REG_BINARY, b"bad").unwrap();
        k.set("Profile00Safe", REG_BINARY, &p.legacy()).unwrap();
        k.set("Profile19", REG_BINARY, &Profile::new("Other").legacy())
            .unwrap();
        k.set("Settings.EnglishLanguage", REG_DWORD, &1u32.to_le_bytes())
            .unwrap();
        let (mut store, mut cfg) = Store::read(&now, &old).unwrap();
        assert_eq!(cfg.active(), &p);
        assert!(cfg.en);
        let (mut stale, mut other) = Store::read(&now, &old).unwrap();
        cfg.current = 19;
        store.save(&cfg).unwrap();
        other.dark = false;
        assert!(stale.save(&other).is_err());
        assert_eq!(Store::read(&now, &old).unwrap().1.current, 19);
        store.key.set("Current", REG_BINARY, b"broken").unwrap();
        let (r, c) = Store::read(&now, &old).unwrap();
        assert!(r.warning);
        assert_eq!(c.active(), &p);
        assert_eq!(k.get("Profile00", REG_BINARY).unwrap().unwrap(), b"bad");
        r.key.set("Current", REG_BINARY, b"TKC3\x02\0\0\0").unwrap();
        assert!(Store::read(&now, &old).is_err());
    }
    unsafe {
        assert_eq!(RegDeleteKeyW(HKEY_CURRENT_USER, wide(&now).as_ptr()), 0);
        assert_eq!(RegDeleteKeyW(HKEY_CURRENT_USER, wide(&old).as_ptr()), 0);
    }
}
