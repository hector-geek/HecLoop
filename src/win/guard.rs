//! Installation is gated by process lifetime, independently of foreground input.
//! Only an eligible automatic package needs a watcher. A worker stop must not restart its grace period.
use super::*;
use hecloop::{
    games,
    update_policy::{GRACE_MS, Grace},
};
use std::{
    cell::RefCell,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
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
    pub deadline: Option<Instant>,
    stop: Arc<Wake>,
    rx: mpsc::Receiver<(Phase, Option<Instant>)>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.wake();
    }
}
impl Watch {
    pub fn start(h: HWND, binding: Binding, manual: bool, renew_grace: bool) -> Option<Self> {
        let stop = Arc::new(Wake::new()?);
        let cancel = stop.clone();
        let (tx, rx) = mpsc::channel();
        let addr = h as usize;
        let mode = binding.clone();
        std::thread::Builder::new()
            .name("Update safety".into())
            .spawn(move || {
                // A starved observer cannot establish a continuous grace period.
                // Leave it at normal priority. It sleeps on handles between checks.
                let notify = |phase| {
                    if tx.send(phase).is_ok() {
                        unsafe {
                            // The next process transition can be arbitrarily far away.
                            // Retry only a saturated queue, with a cancellable wait.
                            while PostMessageW(addr as HWND, UPDATE, 0, 0) == 0
                                && GetLastError() == ERROR_NOT_ENOUGH_QUOTA
                                && cancel.wait(100) == WAIT_TIMEOUT
                            {}
                        }
                    }
                };
                let mut attempt = 0;
                let mut observed = renew_grace;
                loop {
                    let result = monitor(&mode, &cancel, &mut observed, |phase| {
                        attempt = 0;
                        notify(phase);
                    });
                    let Err(phase) = result else { break };
                    // Uncertain snapshots cannot authorize an immediate install.
                    observed = true;
                    notify((phase, None));
                    let delay = retry_delay(attempt);
                    attempt = attempt.saturating_add(1);
                    if cancel.wait(delay) != WAIT_TIMEOUT {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            binding,
            manual,
            phase: Phase::Target,
            deadline: None,
            stop,
            rx,
        })
    }
    pub fn receive(&mut self) -> bool {
        let mut changed = false;
        // A blocked UI may receive Quiet, Target, Quiet in the same dispatch.
        // Keep the last transition, even when the final phase looks unchanged.
        loop {
            match self.rx.try_recv() {
                Ok((phase, deadline)) => {
                    self.phase = phase;
                    self.deadline = deadline;
                    changed = true;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    changed |= self.phase != Phase::Unknown;
                    self.phase = Phase::Unknown;
                    self.deadline = None;
                    break;
                }
            }
        }
        changed
    }
}

pub fn remaining(deadline: Instant, now: Instant) -> u64 {
    deadline
        .saturating_duration_since(now)
        .as_millis()
        .div_ceil(1000) as u64
}

#[cfg(test)]
pub(super) fn test_quiet_watch(deadline: Instant) -> Watch {
    Watch {
        binding: Binding::Diablo,
        manual: false,
        phase: Phase::Quiet,
        deadline: Some(deadline),
        stop: Arc::new(Wake::new().unwrap()),
        rx: mpsc::channel().1,
    }
}

#[test]
fn queued_watch_uses_the_observer_clock() {
    let t = Instant::now();
    let (tx, rx) = mpsc::channel();
    let mut w = Watch {
        binding: Binding::Diablo,
        manual: false,
        phase: Phase::Clear,
        deadline: None,
        stop: Arc::new(Wake::new().unwrap()),
        rx,
    };
    for msg in [
        (Phase::Quiet, Some(t + Duration::from_secs(30))),
        (Phase::Target, None),
        (Phase::Quiet, Some(t + Duration::from_secs(36))),
    ] {
        tx.send(msg).unwrap();
    }
    assert!(w.receive());
    assert_eq!(w.phase, Phase::Quiet);
    let end = w.deadline.unwrap();
    assert_eq!(remaining(end, t + Duration::from_millis(10800)), 26);
    assert_eq!(remaining(end, t + Duration::from_secs(39)), 0);
    tx.send((Phase::Clear, None)).unwrap();
    assert!(w.receive() && w.deadline.is_none());
    drop(tx);
    assert!(w.receive() && w.phase == Phase::Unknown);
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
fn matches_game(mode: &Binding, name: &str) -> bool {
    matches!(mode, Binding::Everywhere) || games::accepts(mode, name)
}
fn exact(mode: &Binding, file: &str) -> bool {
    match mode {
        Binding::Manual(name) => processes::same(name, file),
        _ => games::known(file).is_some_and(|name| matches_game(mode, name)),
    }
}
// A name match never needs a window, a title, or a query for the game path.
// Keep a real process handle until exit. Rescan for siblings and PID reuse.
fn blocker(mode: &Binding) -> Result<Option<Handle>, Phase> {
    scan(mode, true)
}
fn scan(mode: &Binding, inspect_resources: bool) -> Result<Option<Handle>, Phase> {
    if !matches!(
        mode,
        Binding::Poe | Binding::Diablo | Binding::Everywhere | Binding::Manual(_)
    ) {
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
                .is_some_and(|n| matches_game(mode, n))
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
    Elapsed(Instant),
    Restart,
}
// Only the bounded post-exit interval needs to catch a short, windowless
// restart. Outside it, keep the infrequent fallback for pending updates.
// Use a midpoint sample within each 100 ms safety step. This leaves
// scheduling headroom without increasing the previous 200 ms blind limit.
// A snapshot is not an event stream. Require a fresh observation period
// after a lost step, including elapsed time spent taking a snapshot.
fn snapshot_interval(timeout: u32) -> u32 {
    if timeout == INFINITE { 1500 } else { 100 }
}

fn observation_gap(timeout: u32, elapsed: u32, due: u32) -> bool {
    timeout != INFINITE && elapsed.saturating_sub(due) >= snapshot_interval(timeout)
}

fn sample_delay(timeout: u32) -> u32 {
    let step = snapshot_interval(timeout);
    if timeout == INFINITE { step } else { step / 2 }
}

// A process may have appeared before its identity is available. During
// grace this invalidates the entire interval. Force a full scan immediately.
// A persistent unknown, a failed snapshot or denial still takes the error path.
fn interrupted(sample: Result<bool, Phase>, timeout: u32) -> Result<bool, Phase> {
    match sample {
        Err(Phase::Unknown) if timeout != INFINITE => Ok(true),
        result => result,
    }
}

fn quiet(mode: &Binding, stop: &Wake, timeout: u32) -> Result<Wait, Phase> {
    unsafe {
        // Watch visible clients by event. While a verified file is pending,
        // check names only as a fallback for clients with no top-level window.
        let cadence = snapshot_interval(timeout);
        let delay = sample_delay(timeout);
        let mut last = 0u32;
        let mut next_snapshot = delay;
        let start = Instant::now();
        loop {
            let elapsed = start.elapsed().as_millis().min(u32::MAX as u128) as u32;
            if observation_gap(timeout, elapsed, last.saturating_add(cadence)) {
                // A late wake is not a failed snapshot. Discard the old
                // deadline but keep the hook and rescan immediately. Actual
                // enumeration errors still take the cancellable backoff.
                return Ok(Wait::Restart);
            }
            if elapsed >= timeout {
                return Ok(Wait::Elapsed(start + Duration::from_millis(last.into())));
            }
            if elapsed >= next_snapshot {
                let sample = scan(mode, false).map(|process| process.is_some());
                if interrupted(sample, timeout)? {
                    return Ok(Wait::Restart);
                }
                last = elapsed;
                next_snapshot = last.saturating_add(delay);
            }
            // Scanning takes time. Do not sleep a second full interval after it.
            // Still yield to cancellation and window events on a slow scan.
            let spent = start.elapsed().as_millis().min(u32::MAX as u128) as u32;
            let left = timeout.min(next_snapshot).saturating_sub(spent).max(1);
            match MsgWaitForMultipleObjects(2, stop.handles().as_ptr(), 0, left, QS_ALLINPUT) {
                WAIT_OBJECT_0 | 1 => return Ok(Wait::Cancelled),
                WAIT_TIMEOUT => continue,
                2 => {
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
                                    .is_some_and(|n| matches_game(mode, n)))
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
fn monitor(
    mode: &Binding,
    cancel: &Wake,
    observed: &mut bool,
    mut notify: impl FnMut((Phase, Option<Instant>)),
) -> Result<(), Phase> {
    // Register before the first snapshot and keep the hook until handoff or
    // cancellation. Clear grants eligibility, it does not retire the watch.
    let hook = unsafe {
        Hook(SetWinEventHook(
            EVENT_OBJECT_CREATE,
            EVENT_OBJECT_SHOW,
            null_mut(),
            Some(created),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        ))
    };
    if hook.0.is_null() {
        return Err(Phase::Unknown);
    }
    let clock = Instant::now();
    let mut grace = Grace::default();
    let mut last_sample: Option<Instant> = None;
    loop {
        if cancel.wait(0) != WAIT_TIMEOUT {
            return Ok(());
        }
        let client = blocker(mode)?;
        let now = clock.elapsed().as_millis() as u64;
        // Include a slow final resource check in the same coverage bound.
        if let Some(sample) = last_sample.take()
            && observation_gap(
                GRACE_MS as u32,
                sample.elapsed().as_millis().min(u32::MAX as u128) as u32,
                snapshot_interval(GRACE_MS as u32),
            )
        {
            grace.observe(now, false);
        }
        let left = grace.observe(now, client.is_none());
        if client.is_none() && (!*observed || left == Some(0)) {
            notify((Phase::Clear, None));
            match quiet(mode, cancel, INFINITE)? {
                Wait::Cancelled => return Ok(()),
                Wait::Elapsed(_) => continue,
                Wait::Restart => {
                    *observed = true;
                    grace.observe(now, false);
                    notify((Phase::Target, None));
                    continue;
                }
            }
        }
        *observed = true;
        if let Some(client) = client {
            notify((Phase::Target, None));
            let [primary, backup] = cancel.handles();
            let handles = [primary, backup, client.0];
            match unsafe { WaitForMultipleObjects(3, handles.as_ptr(), 0, INFINITE) } {
                WAIT_OBJECT_0 | 1 => return Ok(()),
                2 => continue,
                _ => return Err(Phase::Unknown),
            }
        }
        let left = left.ok_or(Phase::Unknown)?;
        let deadline = clock + Duration::from_millis(now + left);
        notify((Phase::Quiet, Some(deadline)));
        match quiet(mode, cancel, left as u32)? {
            Wait::Cancelled => return Ok(()),
            Wait::Elapsed(sample) => last_sample = Some(sample),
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
    fn brief_restarts_during_grace_have_bounded_observation() {
        let timeout = 30_000;
        let step = snapshot_interval(timeout);
        assert_eq!(snapshot_interval(INFINITE), 1500);
        assert!(!observation_gap(INFINITE, 90_000, 1500));
        for offset in 0..step {
            assert!((offset..offset + 140).contains(&step));
        }
        assert!(!observation_gap(timeout, step + 1, step));
        assert!(observation_gap(timeout, step * 2, step));
        assert!(observation_gap(timeout, timeout, timeout - step));
    }

    #[test]
    fn grace_uses_extra_samples_but_never_borrows_a_missed_period() {
        let timeout = 30_000;
        assert_eq!(sample_delay(INFINITE), 1500);
        assert_eq!(sample_delay(timeout), 50);
        for last in [0, 1050, 29_800] {
            let due = last + snapshot_interval(timeout);
            assert!(!observation_gap(timeout, last + 199, due));
            assert!(observation_gap(timeout, last + 200, due));
            assert!(observation_gap(timeout, last + 1000, due));
        }
    }

    #[test]
    fn unknown_identity_invalidates_grace_but_cannot_grant_clearance() {
        assert_eq!(interrupted(Err(Phase::Unknown), 30_000), Ok(true));
        assert_eq!(
            interrupted(Err(Phase::Unknown), INFINITE),
            Err(Phase::Unknown)
        );
        for error in [Phase::Snapshot, Phase::Denied, Phase::Exited] {
            assert_eq!(interrupted(Err(error), 30_000), Err(error));
        }
        assert_eq!(interrupted(Ok(false), 30_000), Ok(false));
        assert_eq!(interrupted(Ok(true), 30_000), Ok(true));
    }

    #[test]
    fn guard_selects_real_clients_by_mode() {
        for file in ["Diablo IV.exe", "PathOfExile.exe", "PathOfExile2.exe"] {
            assert!(exact(&Binding::Everywhere, file));
            assert_eq!(exact(&Binding::Diablo, file), file.starts_with("Diablo"));
            assert_eq!(exact(&Binding::Poe, file), file.starts_with("Path"));
            assert!(!exact(&Binding::Unselected, file));
        }
        assert!(!exact(&Binding::Everywhere, "Receiver.exe"));
        assert!(exact(
            &Binding::Manual("receiver.exe".into()),
            "Receiver.exe"
        ));
    }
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
        let stop = Wake::new().unwrap();
        let child = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120));
            let mut c = start();
            std::thread::sleep(std::time::Duration::from_millis(1000));
            assert!(c.wait().unwrap().success());
        });
        let observation = quiet(&mode, &stop, 3000);
        if let Err(phase) = observation {
            panic!("Unexpected observation error: {phase:?}");
        }
        assert!(matches!(observation, Ok(Wait::Restart)));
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
