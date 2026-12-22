use super::*;
use windows_sys::Win32::UI::Shell::*;
pub struct Process {
    pub pid: u32,
    pub path: String,
    pub exe: String,
    pub title: String,
    pub icon: Option<Icon>,
}
fn inspect(pid: u32) -> Option<(Handle, String)> {
    unsafe {
        let h = Handle::new(OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | 0x100000,
            0,
            pid,
        ))?;
        let mut name = [0u16; 2048];
        let mut n = name.len() as u32;
        if QueryFullProcessImageNameW(h.0, 0, name.as_mut_ptr(), &mut n) == 0
            || WaitForSingleObject(h.0, 0) != WAIT_TIMEOUT
        {
            return None;
        }
        Some((h, String::from_utf16(&name[..n as usize]).ok()?))
    }
}
fn exe(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or("")
}
pub fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
}
// Binding is by executable name. A missing process is not the Auto option.
pub fn selected(target: &str, items: &[Process]) -> usize {
    if target.is_empty() {
        0
    } else {
        items
            .iter()
            .position(|p| same(target, &p.exe))
            .map_or(usize::MAX, |i| i + 1)
    }
}
impl Process {
    pub fn live(&self) -> bool {
        inspect(self.pid).is_some_and(|(_, s)| same(&s, &self.path))
    }
}
unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> i32 {
    unsafe {
        let all = &mut *(data as *mut Vec<Process>);
        let pid = id(h);
        if pid == 0
            || pid == GetCurrentProcessId()
            || IsWindowVisible(h) == 0
            || all.iter().any(|p| p.pid == pid)
        {
            return 1;
        }
        let mut title = [0; 256];
        if GetWindowTextW(h, title.as_mut_ptr(), 256) == 0 {
            return 1;
        }
        let Some((_, path)) = inspect(pid) else {
            return 1;
        };
        let mut info: SHFILEINFOW = zeroed();
        let icon = if SHGetFileInfoW(
            wide(&path).as_ptr(),
            0,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_SMALLICON,
        ) != 0
            && !info.hIcon.is_null()
        {
            Some(Icon(info.hIcon))
        } else {
            None
        };
        all.push(Process {
            pid,
            title: text(&title),
            exe: exe(&path).into(),
            path,
            icon,
        });
        (all.len() < 256) as i32
    }
}
pub fn list() -> Vec<Process> {
    let mut items = Vec::<Process>::new();
    unsafe {
        EnumWindows(Some(collect), (&mut items as *mut Vec<Process>) as isize);
    }
    items.sort_by_cached_key(|p| p.exe.to_lowercase());
    items
}

use hecloop::games;
use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

pub const RESOLVED: u32 = WM_APP + 7;
pub static OWNER: AtomicUsize = AtomicUsize::new(0);
type Title = Option<&'static str>;
fn read_identity(path: &str) -> Title {
    use windows_sys::Win32::Storage::FileSystem::*;
    unsafe {
        let drive = path.get(..3)?;
        if !drive.ends_with(":\\") || GetDriveTypeW(wide(drive).as_ptr()) != 3 {
            return None;
        }
        let name = wide(path);
        let size = GetFileVersionInfoSizeW(name.as_ptr(), null_mut());
        if !(1..=1024 * 1024).contains(&size) {
            return None;
        }
        let mut buf = vec![0u32; (size as usize).div_ceil(4)];
        let data = buf.as_mut_ptr().cast();
        if GetFileVersionInfoW(name.as_ptr(), 0, size, data) == 0 {
            return None;
        }
        let query = |key: &str| {
            let mut v = null_mut();
            let mut len = 0;
            if VerQueryValueW(data, wide(key).as_ptr(), &mut v, &mut len) == 0
                || v.is_null()
                || len == 0
            {
                return None;
            }
            // Translations use bytes. String lengths include the UTF-16 terminator.
            let bytes = if key.starts_with(r"\VarFileInfo") {
                len as usize
            } else {
                (len as usize).checked_mul(2)?
            };
            let offset = (v as usize).checked_sub(data as usize)?;
            if offset.checked_add(bytes)? > size as usize || !v.cast::<u16>().is_aligned() {
                return None;
            }
            Some((v.cast::<u16>(), len as usize))
        };
        let (pairs, bytes) = query(r"\VarFileInfo\Translation")?;
        for i in 0..(bytes / 4).min(16) {
            let pair = pairs.add(i * 2);
            let prefix = format!(
                r"\StringFileInfo\{:04x}{:04x}",
                pair.read_unaligned(),
                pair.add(1).read_unaligned()
            );
            let field = |key: &str| {
                query(&format!(r"{prefix}\{key}"))
                    .filter(|(_, n)| *n <= 256)
                    .map(|(v, n)| text(std::slice::from_raw_parts(v, n)))
                    .unwrap_or_default()
            };
            if let Some(name) = games::metadata(
                &field("ProductName"),
                &field("OriginalFilename"),
                &field("FileDescription"),
                &field("CompanyName"),
            ) {
                return Some(name);
            }
        }
        None
    }
}

// Cache by process lifetime, not PID alone. A single short-lived reader handles
// misses. Neither file I/O nor a wait for a result runs on the input thread.
#[derive(Clone, Copy, PartialEq)]
struct Instance(u32, u32, u32);
struct Reader {
    pending: VecDeque<(Instance, String)>,
    cache: VecDeque<(Instance, Title)>,
    active: Option<Instance>,
}
static READER: Mutex<Reader> = Mutex::new(Reader {
    pending: VecDeque::new(),
    cache: VecDeque::new(),
    active: None,
});
fn resolve() {
    loop {
        let (instance, path) = {
            let Ok(mut r) = READER.lock() else { return };
            let Some(job) = r.pending.pop_front() else {
                r.active = None;
                return;
            };
            r.active = Some(job.0);
            job
        };
        let title = read_identity(&path);
        let Ok(mut r) = READER.lock() else { return };
        if r.cache.len() >= 128 {
            r.cache.pop_front();
        }
        r.cache.push_back((instance, title));
        drop(r);
        let h = OWNER.load(Ordering::Relaxed) as HWND;
        if !h.is_null() {
            unsafe {
                PostMessageW(h, RESOLVED, 0, 0);
            }
        }
    }
}
fn game(binding: &Binding, path: &str) -> Title {
    games::known(path).filter(|s| games::accepts(binding, s))
}
fn matching(
    binding: &Binding,
    path: &str,
    pid: u32,
    handle: &Handle,
    foreground: bool,
) -> (Title, bool) {
    if let Binding::Manual(name) = binding {
        return (same(name, exe(path)).then_some(""), false);
    }
    if !matches!(binding, Binding::Poe | Binding::Diablo)
        || games::known(path).is_some()
        || games::excluded(exe(path))
    {
        return (game(binding, path), false);
    }
    let instance = unsafe {
        let (mut born, mut exit, mut kernel, mut user) = (zeroed(), zeroed(), zeroed(), zeroed());
        if GetProcessTimes(handle.0, &mut born, &mut exit, &mut kernel, &mut user) == 0 {
            return (None, false);
        }
        Instance(pid, born.dwHighDateTime, born.dwLowDateTime)
    };
    let Ok(mut r) = READER.lock() else {
        return (None, false);
    };
    if let Some((_, title)) = r.cache.iter().find(|(i, _)| *i == instance) {
        return (title.filter(|s| games::accepts(binding, s)), false);
    }
    if r.active == Some(instance) || r.pending.iter().any(|(i, _)| *i == instance) {
        return (None, true);
    }
    if foreground {
        if r.pending.len() >= 64 {
            r.pending.pop_back();
        }
        r.pending.push_front((instance, path.into()));
    } else if r.pending.len() < 64 && r.cache.len() < 128 {
        r.pending.push_back((instance, path.into()))
    } else {
        return (None, false);
    }
    if r.active.is_none() {
        r.active = Some(instance);
        if std::thread::Builder::new()
            .name("Image metadata".into())
            .spawn(resolve)
            .is_err()
        {
            r.active = None;
            r.pending.clear();
            return (None, false);
        }
    }
    (None, true)
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    #[default]
    Missing,
    Background(&'static str),
    Foreground(&'static str),
}
impl Presence {
    pub fn detect(binding: &Binding) -> Self {
        if !matches!(binding, Binding::Poe | Binding::Diablo | Binding::Manual(_)) {
            return Self::Missing;
        }
        struct Search<'a> {
            mode: &'a Binding,
            result: Presence,
        }
        unsafe extern "system" fn find(h: HWND, data: LPARAM) -> i32 {
            unsafe {
                let search = &mut *(data as *mut Search);
                if IsWindowVisible(h) == 0 || id(h) == GetCurrentProcessId() {
                    return 1;
                }
                let foreground = GetForegroundWindow() == h && IsIconic(h) == 0;
                if !foreground && search.result != Presence::Missing {
                    return 1;
                }
                if let Some((handle, path)) = inspect(id(h))
                    && let Some(name) = matching(search.mode, &path, id(h), &handle, foreground).0
                {
                    if foreground {
                        search.result = Presence::Foreground(name);
                        return 0;
                    }
                    search.result = Presence::Background(name);
                }
                1
            }
        }
        let mut search = Search {
            mode: binding,
            result: Self::Missing,
        };
        unsafe {
            EnumWindows(Some(find), (&mut search as *mut Search) as isize);
        }
        search.result
    }
}

#[derive(Default)]
pub struct Target {
    pub io: diagnostics::Io,
    pub binding: Binding,
    hwnd: usize,
    pid: u32,
    handle: Option<Handle>,
    ok: bool,
    pending: bool,
}
impl Target {
    pub fn reset(&mut self) {
        *self = Self {
            io: self.io,
            ..Default::default()
        };
    }
    pub fn refresh(&mut self) {
        unsafe {
            let h = GetForegroundWindow();
            let pid = id(h);
            self.hwnd = h as usize;
            if !self.pending
                && self.pid == pid
                && self
                    .handle
                    .as_ref()
                    .is_some_and(|h| WaitForSingleObject(h.0, 0) == WAIT_TIMEOUT)
            {
                return;
            }
            self.handle = None;
            self.ok = false;
            self.pending = false;
            self.pid = pid;
            if pid == 0 || pid == GetCurrentProcessId() {
                return;
            }
            if self.binding == Binding::Everywhere {
                self.ok = true;
            } else if let Some((handle, path)) = inspect(pid) {
                let (title, pending) = matching(&self.binding, &path, pid, &handle, true);
                self.ok = title.is_some();
                self.pending = pending;
                self.handle = Some(handle);
            }
        }
    }
    pub fn focus_changed(&self) -> bool {
        let foreground = unsafe { GetForegroundWindow() };
        self.hwnd != 0 && (foreground as usize != self.hwnd || id(foreground) != self.pid)
    }
    pub fn process(&self) -> Option<HANDLE> {
        self.handle.as_ref().map(|h| h.0)
    }
    pub fn accepts(&self, mouse: bool) -> bool {
        unsafe {
            let h = GetForegroundWindow();
            if !self.ok
                || h as usize != self.hwnd
                || id(h) != self.pid
                || IsWindowVisible(h) == 0
                || IsIconic(h) != 0
            {
                return false;
            }
            let global = self.binding == Binding::Everywhere;
            if !global
                && self
                    .handle
                    .as_ref()
                    .is_none_or(|p| WaitForSingleObject(p.0, 0) != WAIT_TIMEOUT)
            {
                return false;
            }
            if mouse {
                let mut p = zeroed();
                if GetCursorPos(&mut p) == 0 {
                    return false;
                }
                let hit = WindowFromPoint(p);
                let owner = id(hit);
                if owner == 0
                    || owner == GetCurrentProcessId()
                    || (!global && (owner != self.pid || GetAncestor(hit, GA_ROOT) != h))
                {
                    return false;
                }
            }
            true
        }
    }
}

#[test]
fn exact_game_images() {
    use Binding::*;
    for wrong in [
        "Diablo III Launcher.exe",
        "PathOfExileSetup.exe",
        "Battle.net.exe",
        "steam.exe",
        "Game.exe",
        "Diablo IV.exe.bak",
        "chrome.exe",
        "PathOfExileSteam.exe.exe",
        "D2R Launcher.exe",
    ] {
        assert_eq!(game(&Poe, wrong), None);
        assert_eq!(game(&Diablo, wrong), None);
    }
    for file in [
        "Diablo.exe",
        "Hellfire.exe",
        "D2R.exe",
        "Diablo II.exe",
        "Diablo III64.exe",
        "Diablo III.exe",
        "Diablo IV.exe",
        "DiabloImmortal.exe",
    ] {
        assert!(game(&Diablo, file).is_some());
        assert!(game(&Poe, file).is_none());
    }
    for file in [
        "PathOfExile.exe",
        "PathOfExileSteam.exe",
        "PathOfExile_x64Steam.exe",
        "PathOfExile_x64.exe",
        "PathOfExile2.exe",
        "PathOfExile2Steam.exe",
    ] {
        assert!(game(&Poe, file).is_some());
        assert!(game(&Diablo, file).is_none());
    }
    assert_eq!(
        game(&Poe, r"Path of Exile 2\PathOfExileSteam.EXE"),
        Some("Path of Exile 2")
    );
}
#[test]
fn refresh_selection_by_executable() {
    let p = |pid, exe: &str| Process {
        pid,
        path: String::new(),
        title: String::new(),
        exe: exe.into(),
        icon: None,
    };
    let a = [p(3, "a.exe"), p(2, "Игра.exe")];
    assert_eq!(selected("", &a), 0);
    assert_eq!(selected("игра.EXE", &a), 2);
    let b = [p(37, "Игра.exe"), p(3, "a.exe")];
    assert_eq!(selected("игра.EXE", &b), 1);
    assert_eq!(selected("игра.EXE", &b[1..]), usize::MAX);
    assert_eq!(selected("игра.EXE", &[]), usize::MAX);
}
