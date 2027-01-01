use super::*;
use windows_sys::Win32::UI::Shell::*;
pub struct Process {
    window: usize,
    pub pid: u32,
    born: u64,
    pub path: String,
    pub exe: String,
    pub poe: bool,
    pub title: String,
    pub icon: Option<Icon>,
}
// The shell returns a private HICON, owned by this list until transferred
// once through the channel. It has no thread-affine DC or borrowed window.
unsafe impl Send for Process {}
impl Process {
    pub fn identity(&self) -> (usize, u32, u64) {
        (self.window, self.pid, self.born)
    }
}
pub(super) fn inspect(pid: u32) -> Option<(Handle, String)> {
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
pub(super) fn exe(path: &str) -> &str {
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
        let mut hits = items
            .iter()
            .enumerate()
            .filter(|(_, p)| same(target, &p.exe));
        match (hits.next(), hits.next()) {
            (Some((index, _)), None) => index + 1,
            _ => usize::MAX,
        }
    }
}
impl Process {
    pub fn pin(&self) -> Option<Selection> {
        let (handle, path) = inspect(self.pid)?;
        let mut pinned = Pin::new(self.pid, handle)?;
        pinned.window = self.window;
        let window = self.window as HWND;
        surface(window, self.pid)?.rank()?;
        if !same(&path, &self.path) || pinned.born != self.born {
            return None;
        }
        Some(Selection(Arc::new(Mutex::new(BindingState {
            pin: Some(pinned),
            ..Default::default()
        }))))
    }
}
// This policy is exclusively for the picker. Background game detection,
// update safety and previously pinned targets must not depend on shell state.
#[derive(Default)]
struct Surface {
    class: String,
    style: u32,
    extended: u32,
    cloaked: bool,
    shell: bool,
    owned: bool,
    root_visible: bool,
    last_popup: bool,
    frame_content: Option<u32>,
}
impl Surface {
    fn rank(&self) -> Option<u8> {
        let app = self.extended & WS_EX_APPWINDOW != 0;
        if self.cloaked
            || self.shell
            || self.style & WS_VISIBLE == 0
            || self.style & WS_CHILD != 0
            || self.extended & WS_EX_TOOLWINDOW != 0
            || !app && self.extended & WS_EX_NOACTIVATE != 0
            || matches!(
                self.class.as_str(),
                "progman"
                    | "workerw"
                    | "shell_traywnd"
                    | "shell_secondarytraywnd"
                    | "tooltips_class32"
                    | "#32768"
                    | "#32769"
                    | "sysshadow"
                    | "desktopwindowxamlsource"
                    | "multitaskingviewframe"
                    | "foregroundstaging"
            )
            || self.class == "applicationframewindow" && self.frame_content.is_none()
        {
            return None;
        }
        if app {
            return Some(3);
        }
        if !self.owned {
            return Some(2);
        }
        if !self.root_visible || self.last_popup {
            Some(1)
        } else {
            None
        }
    }
}

fn surface(h: HWND, pid: u32) -> Option<Surface> {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    unsafe {
        if pid == 0
            || pid == GetCurrentProcessId()
            || IsWindow(h) == 0
            || IsWindowVisible(h) == 0
            || id(h) != pid
            || GetAncestor(h, GA_ROOT) != h
        {
            return None;
        }
        let mut class = [0u16; 128];
        if GetClassNameW(h, class.as_mut_ptr(), class.len() as i32) == 0 {
            return None;
        }
        let class = text(&class).to_ascii_lowercase();
        let mut hidden = 0u32;
        // DWM is optional on some desktops. Keep the other checks on failure.
        let cloaked = DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED as u32,
            (&mut hidden as *mut u32).cast(),
            size_of::<u32>() as u32,
        ) >= 0
            && hidden != 0;
        let root = GetAncestor(h, GA_ROOTOWNER);
        let owned = !GetWindow(h, GW_OWNER).is_null();
        // Keep the foreground frame as the binding target. A detached frame
        // with no CoreWindow is not a standalone Settings window.
        let frame_content = if class == "applicationframewindow" {
            let child = FindWindowExW(
                h,
                null_mut(),
                windows_sys::w!("Windows.UI.Core.CoreWindow"),
                null(),
            );
            if child.is_null() {
                None
            } else {
                Some(id(child)).filter(|p| {
                    *p != 0 && GetAncestor(child, GA_ROOT) == h && IsWindowVisible(child) != 0
                })
            }
        } else {
            None
        };
        Some(Surface {
            class,
            style: GetWindowLongW(h, GWL_STYLE) as u32,
            extended: GetWindowLongW(h, GWL_EXSTYLE) as u32,
            cloaked,
            shell: h == GetShellWindow() || h == GetDesktopWindow(),
            owned,
            root_visible: owned && !root.is_null() && root != h && IsWindowVisible(root) != 0,
            last_popup: owned && !root.is_null() && GetLastActivePopup(root) == h,
            frame_content,
        })
    }
}
struct Candidate {
    window: usize,
    pid: u32,
    title: String,
    rank: u8,
    core: bool,
    content: Option<u32>,
}
fn consider(all: &mut Vec<Candidate>, window: usize, pid: u32, title: String, s: &Surface) {
    let Some(rank) = s.rank() else { return };
    if title.trim().is_empty() {
        return;
    }
    let candidate = Candidate {
        window,
        pid,
        title,
        rank,
        core: s.class == "windows.ui.core.corewindow",
        content: s.frame_content,
    };
    if let Some(prior) = all.iter_mut().find(|p| p.pid == pid) {
        if prior.rank < rank {
            *prior = candidate;
        }
    } else {
        all.push(candidate);
    }
}
fn caption(h: HWND) -> Option<String> {
    unsafe {
        let mut title = vec![0; (GetWindowTextLengthW(h) + 2).clamp(256, 4096) as usize];
        (GetWindowTextW(h, title.as_mut_ptr(), title.len() as i32) > 0).then(|| text(&title))
    }
}
unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> i32 {
    unsafe {
        let all = &mut *(data as *mut Vec<Candidate>);
        let pid = id(h);
        if let Some(s) = surface(h, pid)
            && s.rank().is_some()
        {
            let mut title = [0; 256];
            if GetWindowTextW(h, title.as_mut_ptr(), title.len() as i32) > 0 {
                consider(all, h as usize, pid, text(&title), &s);
            }
        }
        1
    }
}
fn representatives(mut candidates: Vec<Candidate>) -> Vec<Candidate> {
    let hosted: Vec<_> = candidates.iter().filter_map(|c| c.content).collect();
    candidates.retain(|c| !c.core || !hosted.contains(&c.pid));
    candidates
}
fn windows() -> Option<Vec<Candidate>> {
    let mut candidates = Vec::new();
    unsafe {
        if EnumWindows(
            Some(collect),
            (&mut candidates as *mut Vec<Candidate>) as isize,
        ) == 0
        {
            return None;
        }
    }
    Some(representatives(candidates))
}
pub fn list() -> Option<Vec<Process>> {
    let mut items = Vec::new();
    unsafe {
        for candidate in windows()? {
            let Candidate {
                pid, window, title, ..
            } = candidate;
            let Some((handle, path)) = inspect(pid) else {
                continue;
            };
            let Some((born, _)) = lifetime(handle.0) else {
                continue;
            };
            if surface(window as HWND, pid)
                .and_then(|s| s.rank())
                .is_none()
            {
                continue;
            }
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
            items.push(Process {
                window,
                pid,
                born,
                title,
                exe: exe(&path).into(),
                poe: !games::excluded(exe(&path))
                    && games::known(&path)
                        .or_else(|| read_identity(&path))
                        .is_some_and(|title| games::accepts(&Binding::Poe, title)),
                path,
                icon,
            });
            if items.len() == 256 {
                break;
            }
        }
    }
    items.sort_by_cached_key(|p| p.exe.to_lowercase());
    Some(items)
}

#[cfg(test)]
mod surface_tests {
    use super::*;
    fn visible() -> Surface {
        Surface {
            style: WS_VISIBLE,
            ..Default::default()
        }
    }
    #[test]
    fn hidden_settings_does_not_reserve_a_pid() {
        let mut candidates = Vec::new();
        for (i, name) in [
            "Settings",
            "ChatGPT",
            "Downloads",
            "Microsoft Edge",
            "Steam",
            "Settings",
        ]
        .into_iter()
        .enumerate()
        {
            let s = Surface {
                cloaked: i == 0 || i == 5,
                class: if i == 0 {
                    "applicationframewindow".into()
                } else {
                    "ordinary".into()
                },
                ..visible()
            };
            consider(&mut candidates, i, 10 + i as u32, name.into(), &s);
        }
        assert_eq!(
            candidates
                .iter()
                .map(|c| c.title.as_str())
                .collect::<Vec<_>>(),
            ["ChatGPT", "Downloads", "Microsoft Edge", "Steam"]
        );
        let frame = Surface {
            class: "applicationframewindow".into(),
            frame_content: Some(15),
            ..visible()
        };
        consider(&mut candidates, 8, 10, "Settings".into(), &frame);
        consider(
            &mut candidates,
            9,
            15,
            "Settings".into(),
            &Surface {
                class: "windows.ui.core.corewindow".into(),
                ..visible()
            },
        );
        assert_eq!(representatives(candidates).len(), 5);
    }
    #[test]
    fn picker_eligibility_precedes_deduplication() {
        for class in [
            "progman",
            "shell_traywnd",
            "workerw",
            "#32768",
            "tooltips_class32",
            "applicationframewindow",
        ] {
            assert!(
                Surface {
                    class: class.into(),
                    ..visible()
                }
                .rank()
                .is_none()
            );
        }
        let mut v = Vec::new();
        for ex in [WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE] {
            consider(
                &mut v,
                1,
                12,
                "Auxiliary".into(),
                &Surface {
                    extended: ex,
                    ..visible()
                },
            );
        }
        let owned = Surface {
            owned: true,
            root_visible: true,
            ..visible()
        };
        assert!(owned.rank().is_none());
        assert!(
            Surface {
                last_popup: true,
                class: String::new(),
                ..owned
            }
            .rank()
            .is_some()
        );
        assert!(
            Surface {
                extended: WS_EX_APPWINDOW,
                ..owned
            }
            .rank()
            .is_some()
        );
        assert!(
            Surface {
                class: "cabinetwclass".into(),
                ..visible()
            }
            .rank()
            .is_some()
        );
        for pid in [12, 13] {
            consider(
                &mut v,
                3,
                pid,
                "Game".into(),
                &Surface {
                    style: WS_VISIBLE | WS_MINIMIZE,
                    ..visible()
                },
            );
            consider(
                &mut v,
                4,
                pid,
                "Modal".into(),
                &Surface {
                    owned: true,
                    ..visible()
                },
            );
        }
        assert_eq!(v.len(), 2);
        assert!(v.iter().all(|c| c.window == 3));
    }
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
    checked_identity(path).ok().flatten()
}

// Automation can ignore an unrecognized image. The installer must distinguish
// an absent version resource from a file whose identity cannot be read.
pub(super) fn checked_identity(path: &str) -> Result<Title, ()> {
    use windows_sys::Win32::Storage::FileSystem::*;
    unsafe {
        let drive = path.get(..3).ok_or(())?;
        if !drive.ends_with(":\\") || GetDriveTypeW(wide(drive).as_ptr()) != 3 {
            return Ok(None);
        }
        let name = wide(path);
        SetLastError(ERROR_SUCCESS);
        let size = GetFileVersionInfoSizeW(name.as_ptr(), null_mut());
        if size == 0 {
            return match GetLastError() {
                ERROR_SUCCESS
                | ERROR_RESOURCE_DATA_NOT_FOUND
                | ERROR_RESOURCE_TYPE_NOT_FOUND
                | ERROR_RESOURCE_NAME_NOT_FOUND
                | ERROR_RESOURCE_LANG_NOT_FOUND => Ok(None),
                _ => Err(()),
            };
        }
        if size > 1024 * 1024 {
            return Err(());
        }
        let mut buf = vec![0u32; (size as usize).div_ceil(4)];
        let data = buf.as_mut_ptr().cast();
        if GetFileVersionInfoW(name.as_ptr(), 0, size, data) == 0 {
            return Err(());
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
        let Some((pairs, bytes)) = query(r"\VarFileInfo\Translation") else {
            return Ok(None);
        };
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
                return Ok(Some(name));
            }
        }
        Ok(None)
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
    Exited,
    Minimized(&'static str),
    Background(&'static str),
    Foreground(&'static str),
}
impl Presence {
    pub fn detect(binding: &Binding, selection: &Selection) -> Self {
        if !matches!(binding, Binding::Poe | Binding::Diablo | Binding::Manual(_)) {
            return Self::Missing;
        }
        struct Search<'a> {
            mode: &'a Binding,
            result: Presence,
            selected: Option<(u32, u64)>,
            manual_pid: Option<u32>,
        }
        unsafe extern "system" fn find(h: HWND, data: LPARAM) -> i32 {
            unsafe {
                let search = &mut *(data as *mut Search);
                if IsWindowVisible(h) == 0 || id(h) == GetCurrentProcessId() {
                    return 1;
                }
                let minimized = IsIconic(h) != 0;
                let foreground = !minimized && GetForegroundWindow() == h;
                let manual = matches!(search.mode, Binding::Manual(_));
                if !manual && !foreground && matches!(search.result, Presence::Background(_)) {
                    return 1;
                }
                if let Some((handle, path)) = inspect(id(h))
                    && let Some(name) = matching(search.mode, &path, id(h), &handle, foreground).0
                {
                    if manual {
                        let pid = id(h);
                        if let Some(expected) = search.selected {
                            if lifetime(handle.0).is_none_or(|(born, _)| (pid, born) != expected) {
                                return 1;
                            }
                        } else if search.manual_pid.is_some_and(|p| p != pid) {
                            search.result = Presence::Missing;
                            return 0;
                        }
                        search.manual_pid = Some(pid)
                    }
                    if foreground {
                        search.result = Presence::Foreground(name);
                        if !manual || search.selected.is_some() {
                            return 0;
                        }
                    } else if search.result == Presence::Missing
                        || (!minimized && matches!(search.result, Presence::Minimized(_)))
                    {
                        search.result = if minimized {
                            Presence::Minimized(name)
                        } else {
                            Presence::Background(name)
                        };
                    }
                }
                1
            }
        }
        let mut search = Search {
            mode: binding,
            result: Self::Missing,
            selected: selection.identity(),
            manual_pid: None,
        };
        unsafe {
            EnumWindows(Some(find), (&mut search as *mut Search) as isize);
        }
        if search.result == Self::Missing
            && matches!(binding, Binding::Manual(_))
            && let Ok(state) = selection.0.lock()
            && let Some(pin) = &state.pin
            && lifetime(pin.handle.as_raw_handle()).is_some_and(|(_, exit)| exit != 0)
        {
            return Self::Exited;
        }
        search.result
    }
}

// Persist only the executable name. While the program is open, identify the
// chosen client by an owned process handle and creation time, including on Stop.
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Arc;
fn lifetime(h: HANDLE) -> Option<(u64, u64)> {
    unsafe {
        let (mut born, mut end, mut kernel, mut user) = (zeroed(), zeroed(), zeroed(), zeroed());
        let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        (GetProcessTimes(h, &mut born, &mut end, &mut kernel, &mut user) != 0)
            .then(|| (ticks(born), ticks(end)))
    }
}
struct Pin {
    window: usize,
    pid: u32,
    born: u64,
    handle: OwnedHandle,
}
impl Pin {
    fn new(pid: u32, h: Handle) -> Option<Self> {
        let born = lifetime(h.0)?.0;
        // Transfer the sole CloseHandle responsibility to OwnedHandle.
        let raw = std::mem::ManuallyDrop::new(h).0;
        Some(Self {
            window: 0,
            pid,
            born,
            handle: unsafe { OwnedHandle::from_raw_handle(raw) },
        })
    }
}
#[derive(Default)]
struct BindingState {
    pin: Option<Pin>,
    checking: bool,
    rejected: Option<((u32, u64), std::time::Instant)>,
}
#[derive(Clone, Default)]
pub struct Selection(Arc<Mutex<BindingState>>);
impl Selection {
    fn identity(&self) -> Option<(u32, u64)> {
        self.0
            .lock()
            .ok()?
            .pin
            .as_ref()
            .map(|pin| (pin.pid, pin.born))
    }
    pub fn selected(&self, name: &str, items: &[Process]) -> usize {
        if let Some((pid, born)) = self.identity() {
            return items
                .iter()
                .position(|item| item.pid == pid && item.born == born && same(&item.exe, name))
                .map_or(usize::MAX, |i| i + 1);
        }
        selected(name, items)
    }
    fn accept(&self, name: &str, pid: u32, handle: &Handle) -> (bool, bool) {
        let Some((born, _)) = lifetime(handle.0) else {
            return (false, false);
        };
        let Ok(mut state) = self.0.lock() else {
            return (false, false);
        };
        if let Some(p) = &state.pin {
            let raw = p.handle.as_raw_handle();
            if unsafe { WaitForSingleObject(raw, 0) } == WAIT_TIMEOUT {
                return (p.pid == pid && p.born == born, false);
            }
            // Never switch to another client that was alive alongside the old one.
            if lifetime(raw).is_none_or(|(_, exit)| exit == 0 || born <= exit) {
                return (false, false);
            }
        }
        if state.checking {
            return (false, true);
        }
        // Keep the worker's existing one-second retry alive after ambiguity.
        // A completion message must not immediately spawn another snapshot.
        if state
            .rejected
            .is_some_and(|(id, at)| retry_later(id, (pid, born), at.elapsed()))
        {
            return (false, true);
        }
        state.checking = true;
        let state_ref = self.0.clone();
        let name = name.to_owned();
        let result = std::thread::Builder::new()
            .name("Resolve client".into())
            .spawn(move || {
                updates::background_priority();
                let found = unique_client(&name, pid)
                    .then(|| inspect(pid))
                    .flatten()
                    .filter(|(_, path)| same(&name, exe(path)))
                    .and_then(|(h, _)| Pin::new(pid, h))
                    .filter(|p| {
                        p.born == born
                            && unsafe {
                                WaitForSingleObject(p.handle.as_raw_handle(), 0) == WAIT_TIMEOUT
                            }
                    });
                if let Ok(mut s) = state_ref.lock() {
                    s.checking = false;
                    if let Some(pin) = found {
                        s.pin = Some(pin);
                        s.rejected = None
                    } else {
                        s.rejected = Some(((pid, born), std::time::Instant::now()))
                    }
                }
                let h = OWNER.load(Ordering::Relaxed) as HWND;
                if !h.is_null() {
                    unsafe {
                        PostMessageW(h, RESOLVED, 0, 0);
                    }
                }
            });
        if result.is_err() {
            state.checking = false;
        }
        (false, true)
    }
}
fn retry_later(previous: (u32, u64), candidate: (u32, u64), elapsed: std::time::Duration) -> bool {
    previous == candidate && elapsed < std::time::Duration::from_millis(900)
}
fn unique_client(name: &str, pid: u32) -> bool {
    instances(name) == Some(Instances::One(pid))
}
#[derive(Debug, PartialEq, Clone, Copy)]
enum Instances {
    None,
    One(u32),
    Many,
}
fn instances(name: &str) -> Option<Instances> {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    unsafe {
        let snapshot = Handle::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0))?;
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snapshot.0, &mut entry) == 0 {
            return None;
        }
        let mut found = Instances::None;
        loop {
            if same(name, &text(&entry.szExeFile)) {
                if found != Instances::None {
                    return Some(Instances::Many);
                }
                found = Instances::One(entry.th32ProcessID);
            }
            if Process32NextW(snapshot.0, &mut entry) == 0 {
                return (GetLastError() == ERROR_NO_MORE_FILES).then_some(found);
            }
        }
    }
}

// Only the process handle and birth time identify an instance. The window is a
// display hint, never a new input target or a persisted profile field.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Client {
    window: usize,
    pid: u32,
    born: u64,
}
impl Client {
    pub(super) fn foreground(mode: &Binding) -> Option<Self> {
        if !matches!(mode, Binding::Diablo | Binding::Poe) {
            return None;
        }
        unsafe {
            let h = GetForegroundWindow();
            let pid = id(h);
            if pid == 0 || pid == GetCurrentProcessId() || IsIconic(h) != 0 {
                return None;
            }
            let (handle, path) = inspect(pid)?;
            matching(mode, &path, pid, &handle, true).0?;
            let born = lifetime(handle.0)?.0;
            (GetForegroundWindow() == h && id(h) == pid).then_some(Self {
                window: h as usize,
                pid,
                born,
            })
        }
    }
}

pub(super) enum Detail {
    Live {
        client: Client,
        title: String,
        exe: String,
        multiple: bool,
        handle: OwnedHandle,
    },
    Closed,
    Unavailable,
    Choose,
    Hidden,
}
impl Detail {
    pub(super) fn valid(&self) -> bool {
        let Self::Live { client, handle, .. } = self else {
            return true;
        };
        let h = client.window as HWND;
        unsafe {
            WaitForSingleObject(handle.as_raw_handle(), 0) == WAIT_TIMEOUT
                && id(h) == client.pid
                && IsWindowVisible(h) != 0
        }
    }
    pub(super) fn pid(&self) -> Option<u32> {
        match self {
            Self::Live { client, .. } => Some(client.pid),
            _ => None,
        }
    }
}

impl Selection {
    // Called once after hover. Reuse picker eligibility, without retrieving
    // shell icons or reading the metadata of unrelated applications.
    pub(super) fn detail(&self, target: &Binding, active: Option<Client>) -> Detail {
        let manual = matches!(target, Binding::Manual(_));
        let chosen = if manual {
            let Ok(state) = self.0.lock() else {
                return Detail::Unavailable;
            };
            if let Some(p) = &state.pin {
                match unsafe { WaitForSingleObject(p.handle.as_raw_handle(), 0) } {
                    WAIT_OBJECT_0 => return Detail::Closed,
                    WAIT_TIMEOUT => {}
                    _ => return Detail::Unavailable,
                }
                Some(Client {
                    window: p.window,
                    pid: p.pid,
                    born: p.born,
                })
            } else {
                None
            }
        } else if matches!(target, Binding::Diablo | Binding::Poe) && active.is_some() {
            active
        } else {
            return Detail::Hidden;
        };
        let unknown = || {
            if manual {
                Detail::Unavailable
            } else {
                Detail::Hidden
            }
        };
        let counts = if let Binding::Manual(name) = target {
            let Some(found) = instances(name) else {
                return unknown();
            };
            if chosen.is_none() {
                match found {
                    Instances::Many => return Detail::Choose,
                    Instances::None => return Detail::Closed,
                    _ => {}
                }
            }
            Some(found)
        } else {
            None
        };
        let pid = match (chosen, counts) {
            (Some(c), _) => c.pid,
            (_, Some(Instances::One(pid))) => pid,
            _ => return unknown(),
        };
        let Some((handle, path)) = inspect(pid) else {
            return unknown();
        };
        let Some(pin) = Pin::new(pid, handle) else {
            return unknown();
        };
        let name = exe(&path);
        if chosen.is_some_and(|c| c.born != pin.born)
            || manual && !same(target.manual(), name)
            || !manual
                && !games::known(&path)
                    .or_else(|| read_identity(&path))
                    .is_some_and(|title| games::accepts(target, title))
        {
            return unknown();
        }
        let window = if let Some(c) = chosen.filter(|c| c.window != 0) {
            c.window
        } else {
            let Some(candidate) =
                windows().and_then(|items| items.into_iter().find(|c| c.pid == pid))
            else {
                return unknown();
            };
            candidate.window
        };
        let h = window as HWND;
        if surface(h, pid).and_then(|s| s.rank()).is_none()
            || !manual && unsafe { IsIconic(h) != 0 }
        {
            return unknown();
        }
        let Some(title) = caption(h) else {
            return unknown();
        };
        Detail::Live {
            client: Client {
                window,
                pid,
                born: pin.born,
            },
            title,
            exe: name.into(),
            multiple: !manual || counts == Some(Instances::Many),
            handle: pin.handle,
        }
    }
}
#[derive(Default)]
pub struct Target {
    pub session: Option<(Arc<std::sync::atomic::AtomicU64>, u64)>,
    pub binding: Binding,
    pub selection: Option<Selection>,
    hwnd: usize,
    pid: u32,
    handle: Option<Handle>,
    ok: bool,
    pending: bool,
}
impl Target {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    // Compare and install the very same foreground sample. A separate probe
    // here could miss a switch between the probe and the cache update.
    pub fn refresh(&mut self) -> bool {
        unsafe {
            let h = GetForegroundWindow();
            let pid = id(h);
            let live = self
                .handle
                .as_ref()
                .is_some_and(|p| WaitForSingleObject(p.0, 0) == WAIT_TIMEOUT);
            let changed = self.changed_target(h as usize, pid, live);
            self.hwnd = h as usize;
            if !self.pending && self.pid == pid && live {
                return changed;
            }
            self.handle = None;
            self.ok = false;
            self.pending = false;
            self.pid = pid;
            if pid == 0 || pid == GetCurrentProcessId() {
                return changed;
            }
            if self.binding == Binding::Everywhere {
                self.handle = Handle::new(OpenProcess(0x100000, 0, pid));
                self.ok = true;
            } else if let Some((handle, path)) = inspect(pid) {
                if let Binding::Manual(name) = &self.binding {
                    if same(name, exe(&path))
                        && let Some(selection) = &self.selection
                    {
                        (self.ok, self.pending) = selection.accept(name, pid, &handle);
                    }
                } else {
                    let (title, pending) = matching(&self.binding, &path, pid, &handle, true);
                    self.ok = title.is_some();
                    self.pending = pending;
                }
                self.handle = Some(handle);
            }
            changed
        }
    }
    fn changed_target(&self, hwnd: usize, pid: u32, live: bool) -> bool {
        self.hwnd != 0 && (hwnd != self.hwnd || pid != self.pid || (!live && self.handle.is_some()))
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
            if (!global || self.handle.is_some())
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
        window: 0,
        pid,
        born: 1,
        path: String::new(),
        title: String::new(),
        exe: exe.into(),
        poe: false,
        icon: None,
    };
    let a = [p(3, "a.exe"), p(2, "Игра.exe")];
    assert_eq!(selected("", &a), 0);
    assert_eq!(
        selected("a.exe", &[p(8, "a.exe"), p(9, "A.exe")]),
        usize::MAX
    );
    assert_eq!(selected("игра.EXE", &a), 2);
    let b = [p(37, "Игра.exe"), p(3, "a.exe")];
    assert_eq!(selected("игра.EXE", &b), 1);
    assert_eq!(selected("игра.EXE", &b[1..]), usize::MAX);
    assert_eq!(selected("игра.EXE", &[]), usize::MAX);
}

#[test]
fn ambiguity_cache_expires_and_is_scoped_to_creation_time() {
    use std::time::Duration;
    assert!(retry_later((4, 10), (4, 10), Duration::ZERO));
    assert!(!retry_later((4, 10), (4, 11), Duration::ZERO));
    assert!(!retry_later((4, 10), (4, 10), Duration::from_secs(1)));
}

#[test]
fn focus_sample_tracks_window_and_process_lifetime() {
    let mut target = Target {
        hwnd: 10,
        pid: 20,
        ..Default::default()
    };
    assert!(!target.changed_target(10, 20, true));
    assert!(target.changed_target(11, 20, true));
    assert!(target.changed_target(10, 21, true));
    assert!(target.changed_target(0, 0, false));
    target.handle = Handle::new(unsafe { CreateEventW(null(), 0, 0, null()) });
    assert!(target.changed_target(10, 20, false));
}

#[test]
fn no_hint_from_an_unverified_foreground_or_arbitrary_desktop() {
    let selection = Selection::default();
    for target in [
        Binding::Unselected,
        Binding::Everywhere,
        Binding::Diablo,
        Binding::Poe,
    ] {
        assert!(matches!(selection.detail(&target, None), Detail::Hidden));
    }
    for detail in [
        Detail::Hidden,
        Detail::Closed,
        Detail::Choose,
        Detail::Unavailable,
    ] {
        assert_eq!(detail.pid(), None);
    }
    for class in [
        "shell_secondarytraywnd",
        "workerw",
        "applicationframewindow",
        "progman",
    ] {
        assert_eq!(
            Surface {
                class: class.into(),
                style: WS_VISIBLE,
                ..Default::default()
            }
            .rank(),
            None
        );
    }
}
