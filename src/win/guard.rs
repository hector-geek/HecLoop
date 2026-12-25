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
    Denied,
    Exited,
    Snapshot,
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
                            // Clear is terminal: no later process event will wake the UI.
                            // Retry only a saturated queue, with a cancellable wait.
                            while PostMessageW(addr as HWND, UPDATE, 0, 0) == 0
                                && GetLastError() == ERROR_NOT_ENOUGH_QUOTA
                                && WaitForSingleObject(cancel.raw(), 100) == WAIT_TIMEOUT
                            {
                            }
                        }
                    }
                };
                let mut attempt = 0;
                loop {
                    let result = monitor(&mode, &cancel, |phase| {
                        attempt = 0;
                        notify(phase);
                    });
                    let Err(phase) = result else { break };
                    notify(phase);
                    let delay = retry_delay(attempt);
                    attempt = attempt.saturating_add(1);
                    if unsafe { WaitForSingleObject(cancel.raw(), delay) } != WAIT_TIMEOUT {
                        break;
                    }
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

fn retry_delay(attempt: usize) -> u32 {
    [5000, 15000, 30000, 60000][attempt.min(3)]
}
fn process_error() -> Phase {
    match unsafe { GetLastError() } {
        ERROR_ACCESS_DENIED => Phase::Denied,
        ERROR_INVALID_PARAMETER | ERROR_NOT_FOUND => Phase::Exited,
        _ => Phase::Unknown,
    }
}
fn session(pid: u32) -> Result<u32, Phase> {
    let mut id = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut id) } != 0)
        .then_some(id)
        .ok_or_else(process_error)
}
fn exact(mode: &Binding, file: &str) -> bool {
    match mode {
        Binding::Manual(name) => processes::same(name, file),
        _ => games::known(file).is_some_and(|name| games::accepts(mode, name)),
    }
}
// A name match never needs a window, a title, or a query for the game path.
// Keep a real process handle until exit. Rescan for siblings and PID reuse.
fn blocker(mode: &Binding) -> Result<Option<Handle>, Phase> {
    scan(mode, true)
}
fn scan(mode: &Binding, inspect_resources: bool) -> Result<Option<Handle>, Phase> {
    if !matches!(mode, Binding::Poe | Binding::Diablo | Binding::Manual(_)) {
        return Ok(None);
    }
    unsafe {
        let snapshot =
            Handle::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)).ok_or(Phase::Snapshot)?;
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snapshot.0, &mut entry) == 0 {
            return Err(Phase::Snapshot);
        }
        let own = GetCurrentProcessId();
        let mut candidates = Vec::new();
        loop {
            let pid = entry.th32ProcessID;
            if pid != 0 && pid != own {
                let file = text(&entry.szExeFile);
                if file.is_empty() {
                    return Err(Phase::Unknown);
                }
                if exact(mode, &file) {
                    return Handle::new(OpenProcess(PROCESS_SYNCHRONIZE, 0, pid))
                        .map(Some)
                        .ok_or_else(process_error);
                }
                if inspect_resources
                    && !matches!(mode, Binding::Manual(_))
                    && games::known(&file).is_none()
                    && !games::excluded(&file)
                {
                    candidates.push((pid, file));
                }
            }
            if Process32NextW(snapshot.0, &mut entry) == 0 {
                if GetLastError() != ERROR_NO_MORE_FILES {
                    return Err(Phase::Snapshot);
                }
                break;
            }
        }
        if candidates.is_empty() {
            return Ok(None);
        }
        // Renamed clients may also match the product/version resources used by
        // the click engine. Exclude noninteractive system processes.
        let ours = session(own)?;
        for (pid, file) in candidates {
            if session(pid)? != ours {
                continue;
            }
            let Some((handle, path)) = processes::inspect(pid) else {
                let error = process_error();
                if ["csrss.exe", "winlogon.exe", "dwm.exe", "fontdrvhost.exe"]
                    .iter()
                    .any(|sys| file.eq_ignore_ascii_case(sys))
                {
                    continue;
                }
                return Err(error);
            };
            if !processes::same(&file, processes::exe(&path)) {
                return Err(Phase::Unknown);
            }
            if processes::checked_identity(&path)
                .map_err(|_| Phase::Unknown)?
                .is_some_and(|n| games::accepts(mode, n))
            {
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
fn quiet(mode: &Binding, stop: &Signal, timeout: u32) -> Result<Wait, Phase> {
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
        // A name-only fallback also covers windowless clients. It exists
        // only during the finite grace period, even when hooks are unavailable.
        let _hook = hook;
        let mut next_snapshot = 500;
        let start = Instant::now();
        loop {
            let elapsed = start.elapsed().as_millis() as u32;
            if elapsed >= timeout {
                return Ok(Wait::Elapsed);
            }
            if elapsed >= next_snapshot {
                if scan(mode, false)?.is_some() {
                    return Ok(Wait::Restart);
                }
                next_snapshot = elapsed + 500;
            }
            let left = timeout.min(next_snapshot) - elapsed;
            match MsgWaitForMultipleObjects(1, &stop.raw(), 0, left, QS_ALLINPUT) {
                WAIT_OBJECT_0 => return Ok(Wait::Cancelled),
                WAIT_TIMEOUT => continue,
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
                                && processes::checked_identity(&path)
                                    .map_err(|_| Phase::Unknown)?
                                    .is_some_and(|n| games::accepts(mode, n)))
                        {
                            return Ok(Wait::Restart);
                        }
                    }
                }
                _ => return Err(Phase::Unknown),
            }
        }
    }
}
fn monitor(mode: &Binding, cancel: &Signal, mut notify: impl FnMut(Phase)) -> Result<(), Phase> {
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
                _ => return Err(Phase::Unknown),
            }
        }
        let left = left.ok_or(Phase::Unknown)?;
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
        fn start() -> std::process::Child {
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "win::guard::tests::no_window_client"])
                .env("HECLOOP_TEST_CLIENT", "1")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        }
        assert_eq!(
            [0, 1, 2, 3, 4].map(retry_delay),
            [5000, 15000, 30000, 60000, 60000]
        );
        let stop = Signal::new().unwrap();
        let child = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120));
            let mut c = start();
            std::thread::sleep(std::time::Duration::from_millis(1000));
            assert!(c.wait().unwrap().success());
        });
        assert!(matches!(quiet(&mode, &stop, 3000), Ok(Wait::Restart)));
        child.join().unwrap();
        assert!(clear(&mode));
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
