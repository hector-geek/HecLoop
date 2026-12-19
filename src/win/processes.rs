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
#[derive(Default)]
pub struct Target {
    pub io: diagnostics::Io,
    pub name: String,
    pub global: bool,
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
            let pid = id(GetForegroundWindow());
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
            if self.global {
                self.ok = true;
                return;
            }
            if let Some((handle, path)) = inspect(pid) {
                let base = exe(&path);
                self.ok = if self.name.is_empty() {
                    [
                        "Diablo IV.exe",
                        "DiabloIV.exe",
                        "Diablo III.exe",
                        "Diablo III64.exe",
                        "D2R.exe",
                        "Diablo II.exe",
                    ]
                    .iter()
                    .any(|n| base.eq_ignore_ascii_case(n))
                } else {
                    same(&self.name, base)
                };
                self.handle = Some(handle);
            }
        }
    }
    pub fn focus_changed(&self) -> bool {
        id(unsafe { GetForegroundWindow() }) != self.pid
    }
    pub fn process(&self) -> Option<HANDLE> {
        self.handle.as_ref().map(|h| h.0)
    }
    pub fn accepts(&self, mouse: bool) -> bool {
        unsafe {
            if !self.ok || id(GetForegroundWindow()) != self.pid {
                return false;
            }
            if !self.global
                && !self
                    .handle
                    .as_ref()
                    .is_some_and(|h| WaitForSingleObject(h.0, 0) == WAIT_TIMEOUT)
            {
                return false;
            }
            if mouse {
                let mut p = zeroed();
                if GetCursorPos(&mut p) == 0 {
                    return false;
                }
                let owner = id(WindowFromPoint(p));
                if owner == 0
                    || owner == GetCurrentProcessId()
                    || (!self.global && owner != self.pid)
                {
                    return false;
                }
            }
            true
        }
    }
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
