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

// Game.exe is also used by unrelated programs. Require product metadata.
// Do not load a module or resolve a network path on the input thread.
fn classic_product(path: &str) -> bool {
    use windows_sys::Win32::Storage::FileSystem::*;
    if path.starts_with(r"\\") {
        return false;
    }
    unsafe {
        let name = wide(path);
        let size = GetFileVersionInfoSizeW(name.as_ptr(), null_mut());
        if !(1..=1024 * 1024).contains(&size) {
            return false;
        }
        let mut buf = vec![0u32; (size as usize).div_ceil(4)];
        let data = buf.as_mut_ptr().cast();
        if GetFileVersionInfoW(name.as_ptr(), 0, size, data) == 0 {
            return false;
        }
        let mut value = null_mut();
        let mut len = 0;
        if VerQueryValueW(
            data,
            wide(r"\VarFileInfo\Translation").as_ptr(),
            &mut value,
            &mut len,
        ) == 0
            || len < 4
            || value.is_null()
        {
            return false;
        }
        let key = value.cast::<u16>();
        let sub = wide(&format!(
            r"\StringFileInfo\{:04x}{:04x}\ProductName",
            key.read_unaligned(),
            key.add(1).read_unaligned()
        ));
        if VerQueryValueW(data, sub.as_ptr(), &mut value, &mut len) == 0
            || value.is_null()
            || len == 0
            || len > 128
        {
            return false;
        }
        let product = text(std::slice::from_raw_parts(value.cast(), len as usize));
        matches!(
            product.replace(['®', '™'], "").trim(),
            "Diablo II" | "Diablo II: Lord of Destruction"
        )
    }
}
fn game(binding: &Binding, path: &str) -> Option<&'static str> {
    let file = exe(path);
    let known = |variants: &[&str]| variants.iter().any(|v| file.eq_ignore_ascii_case(v));
    match binding {
        Binding::Poe => {
            if known(&[
                "PathOfExile2.exe",
                "PathOfExile2Steam.exe",
                "PathOfExile2_x64.exe",
                "PathOfExile2_x64Steam.exe",
            ]) {
                return Some("Path of Exile 2");
            }
            if !known(&[
                "PathOfExile.exe",
                "PathOfExileSteam.exe",
                "PathOfExile_x64.exe",
                "PathOfExile_x64Steam.exe",
                "PathOfExileSteam_x64.exe",
            ]) {
                return None;
            }
            // Both Steam titles ship PathOfExileSteam.exe. Use an exact install
            // folder for display only, never to grant input to an unknown image.
            let second = path.split(['\\', '/']).any(|c| {
                c.eq_ignore_ascii_case("Path of Exile 2") || c.eq_ignore_ascii_case("PathOfExile2")
            });
            Some(if second {
                "Path of Exile 2"
            } else {
                "Path of Exile"
            })
        }
        Binding::Diablo if known(&["Diablo.exe"]) => Some("Diablo"),
        Binding::Diablo if known(&["Hellfire.exe"]) => Some("Hellfire"),
        Binding::Diablo
            if known(&["Diablo II.exe"]) || known(&["Game.exe"]) && classic_product(path) =>
        {
            Some("Diablo II")
        }
        Binding::Diablo if known(&["D2R.exe"]) => Some("Diablo II: Resurrected"),
        Binding::Diablo if known(&["Diablo III.exe", "Diablo III64.exe"]) => Some("Diablo III"),
        Binding::Diablo if known(&["Diablo IV.exe", "DiabloIV.exe"]) => Some("Diablo IV"),
        Binding::Diablo if known(&["DiabloImmortal.exe", "Diablo Immortal.exe"]) => {
            Some("Diablo Immortal")
        }
        _ => None,
    }
}
fn matching(binding: &Binding, path: &str) -> Option<&'static str> {
    match binding {
        Binding::Manual(name) => same(name, exe(path)).then_some(""),
        _ => game(binding, path),
    }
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
                if let Some((_, path)) = inspect(id(h))
                    && let Some(name) = matching(search.mode, &path)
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
            if self.pid == pid
                && self
                    .handle
                    .as_ref()
                    .is_some_and(|h| WaitForSingleObject(h.0, 0) == WAIT_TIMEOUT)
            {
                return;
            }
            self.handle = None;
            self.ok = false;
            self.pid = pid;
            if pid == 0 || pid == GetCurrentProcessId() {
                return;
            }
            if self.binding == Binding::Everywhere {
                self.ok = true;
            } else if let Some((handle, path)) = inspect(pid) {
                self.ok = matching(&self.binding, &path).is_some();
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
