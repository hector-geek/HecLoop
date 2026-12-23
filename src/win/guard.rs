//! Installation is gated by process lifetime, independently of foreground input.
//! No watcher exists while automation is armed or there is no eligible package.
use super::*;
use hecloop::{games, update_policy::Grace};
use std::{
    cell::RefCell,
    sync::{Arc, mpsc},
    time::Instant,
};
use windows_sys::Win32::{
    System::{Diagnostics::ToolHelp::*, RemoteDesktop::ProcessIdToSessionId},
    UI::Accessibility::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Target,
    Quiet,
    Unknown,
    Clear,
}
pub struct Watch {
    pub binding: Binding,
    pub manual: bool,
    pub phase: Phase,
    stop: Arc<Signal>,
    rx: mpsc::Receiver<Phase>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.wake()
    }
}
impl Watch {
    pub fn start(h: HWND, binding: Binding, manual: bool) -> Option<Self> {
        let stop = Arc::new(Signal::new()?);
        let cancel = stop.clone();
        let (tx, rx) = mpsc::channel();
        let addr = h as usize;
        let mode = binding.clone();
        std::thread::Builder::new()
            .name("Update safety".into())
            .spawn(move || {
                updates::background_priority();
                let notify = |phase| {
                    if tx.send(phase).is_ok() {
                        unsafe {
                            PostMessageW(addr as HWND, UPDATE, 0, 0);
                        }
                    }
                };
                if monitor(&mode, &cancel, notify).is_err() {
                    notify(Phase::Unknown);
                }
            })
            .ok()?;
        Some(Self {
            binding,
            manual,
            phase: Phase::Target,
            stop,
            rx,
        })
    }
    pub fn receive(&mut self) -> bool {
        let Some(phase) = self.rx.try_iter().last() else {
            return false;
        };
        self.phase = phase;
        true
    }
}

fn session(pid: u32) -> Result<u32, ()> {
    let mut id = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut id) } != 0)
        .then_some(id)
        .ok_or(())
}
fn exact(mode: &Binding, file: &str) -> bool {
    match mode {
        Binding::Manual(name) => processes::same(name, file),
        _ => games::known(file).is_some_and(|name| games::accepts(mode, name)),
    }
}
// A name match never needs a window, a title, or a query for the game path.
// Keep a real process handle until exit. Rescan for siblings and PID reuse.
fn blocker(mode: &Binding) -> Result<Option<Handle>, ()> {
    if !matches!(mode, Binding::Poe | Binding::Diablo | Binding::Manual(_)) {
        return Ok(None);
    }
    unsafe {
        let snapshot = Handle::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)).ok_or(())?;
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snapshot.0, &mut entry) == 0 {
            return Err(());
        }
        let own = GetCurrentProcessId();
        let mut candidates = Vec::new();
        loop {
            let pid = entry.th32ProcessID;
            if pid != 0 && pid != own {
                let file = text(&entry.szExeFile);
                if file.is_empty() {
                    return Err(());
                }
                if exact(mode, &file) {
                    return Handle::new(OpenProcess(PROCESS_SYNCHRONIZE, 0, pid))
                        .map(Some)
                        .ok_or(());
                }
                if !matches!(mode, Binding::Manual(_))
                    && games::known(&file).is_none()
                    && !games::excluded(&file)
                {
                    candidates.push((pid, file));
                }
            }
            if Process32NextW(snapshot.0, &mut entry) == 0 {
                if GetLastError() != ERROR_NO_MORE_FILES {
                    return Err(());
                }
                break;
            }
        }
        // Renamed clients may also match the product/version resources used by
        // the click engine. Exclude noninteractive system processes.
        let ours = session(own)?;
        for (pid, file) in candidates {
            if session(pid)? != ours {
                continue;
            }
            let Some((handle, path)) = processes::inspect(pid) else {
                if ["csrss.exe", "winlogon.exe", "dwm.exe", "fontdrvhost.exe"]
                    .iter()
                    .any(|sys| file.eq_ignore_ascii_case(sys))
                {
                    continue;
                }
                return Err(());
            };
            if !processes::same(&file, processes::exe(&path)) {
                return Err(());
            }
            if processes::checked_identity(&path)?.is_some_and(|n| games::accepts(mode, n)) {
                return Ok(Some(handle));
            }
        }
        Ok(None)
    }
}
pub fn clear(mode: &Binding) -> bool {
    matches!(blocker(mode), Ok(None))
}

// During the grace period a brief relaunch can start and stop between snapshots.
// Watch window creation on this thread, never on the input or painting thread.
thread_local! {static CREATED:RefCell<Vec<u32>>=const{RefCell::new(Vec::new())};}
unsafe extern "system" fn created(
    _: HWINEVENTHOOK,
    _: u32,
    h: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object == 0 && child == 0 && !h.is_null() && unsafe { GetAncestor(h, GA_ROOT) == h } {
        let pid = id(h);
        CREATED.with_borrow_mut(|ids| {
            if !ids.contains(&pid) {
                ids.push(pid)
            }
        });
    }
}
struct Hook(HWINEVENTHOOK);
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            UnhookWinEvent(self.0);
        }
    }
}
enum Wait {
    Cancelled,
    Elapsed,
    Restart,
}
fn quiet(mode: &Binding, stop: &Signal, timeout: u32) -> Result<Wait, ()> {
    unsafe {
        let hook = Hook(SetWinEventHook(
            EVENT_OBJECT_CREATE,
            EVENT_OBJECT_SHOW,
            null_mut(),
            Some(created),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        ));
        if hook.0.is_null() {
            return Err(());
        }
        let start = Instant::now();
        loop {
            let left = timeout.saturating_sub(start.elapsed().as_millis() as u32);
            match MsgWaitForMultipleObjects(1, &stop.raw(), 0, left, QS_ALLINPUT) {
                WAIT_OBJECT_0 => return Ok(Wait::Cancelled),
                WAIT_TIMEOUT => return Ok(Wait::Elapsed),
                1 => {
                    let mut msg = zeroed();
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {}
                    for pid in CREATED.take() {
                        let Some((_, path)) = processes::inspect(pid) else {
                            return Ok(Wait::Restart);
                        };
                        let file = processes::exe(&path);
                        if exact(mode, file)
                            || (!matches!(mode, Binding::Manual(_))
                                && !games::excluded(file)
                                && processes::checked_identity(&path)?
                                    .is_some_and(|n| games::accepts(mode, n)))
                        {
                            return Ok(Wait::Restart);
                        }
                    }
                }
                _ => return Err(()),
            }
        }
    }
}
fn monitor(mode: &Binding, cancel: &Signal, notify: impl Fn(Phase)) -> Result<(), ()> {
    let clock = Instant::now();
    let mut grace = Grace::default();
    loop {
        if unsafe { WaitForSingleObject(cancel.raw(), 0) } != WAIT_TIMEOUT {
            return Ok(());
        }
        let client = blocker(mode)?;
        let now = clock.elapsed().as_millis() as u64;
        let left = grace.observe(now, client.is_none());
        if let Some(client) = client {
            notify(Phase::Target);
            let handles = [cancel.raw(), client.0];
            match unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) } {
                WAIT_OBJECT_0 => return Ok(()),
                1 => continue,
                _ => return Err(()),
            }
        }
        let left = left.ok_or(())?;
        if left == 0 {
            notify(Phase::Clear);
            return Ok(());
        }
        notify(Phase::Quiet);
        match quiet(mode, cancel, left as u32)? {
            Wait::Cancelled => return Ok(()),
            Wait::Elapsed => (),
            Wait::Restart => {
                grace.observe(now, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn no_window_client() {
        if std::env::var_os("HECLOOP_TEST_CLIENT").is_some() {
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).unwrap();
        }
    }

    #[test]
    fn manual_binding_needs_every_matching_process_to_exit() {
        let exe = std::env::current_exe().unwrap();
        let mode = Binding::Manual(exe.file_name().unwrap().to_str().unwrap().to_uppercase());
        let start = || {
            Command::new(&exe)
                .args(["--exact", "win::guard::tests::no_window_client"])
                .env("HECLOOP_TEST_CLIENT", "1")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        };
        let mut first = start();
        let mut second = start();
        assert!(blocker(&mode).unwrap().is_some());
        assert!(first.wait().unwrap().success());
        let last = blocker(&mode).unwrap().unwrap();
        assert_eq!(unsafe { WaitForSingleObject(last.0, 0) }, WAIT_TIMEOUT);
        assert!(second.wait().unwrap().success());
        assert_eq!(unsafe { WaitForSingleObject(last.0, 1000) }, WAIT_OBJECT_0);
        assert!(clear(&mode));
    }
}
