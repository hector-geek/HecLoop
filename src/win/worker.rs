use super::*;
use std::cell::Cell;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{Sender, channel},
    },
    thread::{self, JoinHandle},
};
use windows_sys::Win32::UI::Accessibility::*;
thread_local! {static NOTIFY:Cell<[HANDLE;2]>=const{Cell::new([null_mut();2])};}
unsafe extern "system" fn foreground(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    NOTIFY.with(|v| {
        Wake::notify(v.get());
    });
}
pub enum Command {
    Start(Profile, processes::Selection),
    Stop,
    Quit,
    PrepareInstall(Sender<bool>),
}
// STATE only wakes the UI. Delayed or duplicate messages cannot acknowledge
// a newer command, even if the two commands produced the same state.
const FAILED: u64 = 3;
fn ack(session: u64, status: u64) -> u64 {
    (session << 8) | status
}
fn read_ack(value: u64, session: u64) -> Option<usize> {
    let code = value & 255;
    (code == FAILED || value >> 8 == session).then_some(code as usize)
}
// The UI never waits for this retry loop. Retain ownership on failure so
// another explicit Stop can retry just the outstanding releases.
fn drain(engine: &mut Engine, sink: &mut impl Sink, mut pause: impl FnMut() -> bool) -> bool {
    engine.enabled = false;
    let started = std::time::Instant::now();
    for attempt in 0..12 {
        if attempt > 0 && (!pause() || started.elapsed() >= std::time::Duration::from_millis(200)) {
            break;
        }
        if engine.release(sink) {
            return true;
        }
    }
    false
}
pub struct Worker {
    reply: Arc<AtomicU64>,
    wake: Arc<Wake>,
    tx: Sender<(u64, Command)>,
    generation: Arc<AtomicU64>,
    join: Option<JoinHandle<()>>,
    hooks: [HWINEVENTHOOK; 2],
}
impl Worker {
    pub fn status(&self) -> Option<usize> {
        if self.join.as_ref().is_some_and(JoinHandle::is_finished) {
            return Some(3);
        }
        read_ack(
            self.reply.load(Ordering::Acquire),
            self.generation.load(Ordering::Acquire),
        )
    }
    pub fn try_send(&self, c: Command) -> bool {
        if self.join.as_ref().is_none_or(JoinHandle::is_finished) || self.status() == Some(3) {
            return false;
        }
        // Publish cancellation before waking the worker, even if it is
        // currently processing a simultaneous group of rows.
        let generation = if matches!(c, Command::PrepareInstall(_)) {
            self.generation.load(Ordering::Acquire)
        } else {
            self.generation
                .fetch_add(1, Ordering::AcqRel)
                .wrapping_add(1)
        };
        let stopping = matches!(c, Command::Stop);
        let sent = self.tx.send((generation, c)).is_ok();
        if !self.wake.wake() {
            // The bounded wait still observes this Stop. Keep its generation
            // and let the UI wait for the actual drain result, including failure.
            if stopping && sent {
                return true;
            }
            // Invalidate any queued Start even if the worker only wakes later.
            let stop = self
                .generation
                .fetch_add(1, Ordering::AcqRel)
                .wrapping_add(1);
            let _ = self.tx.send((stop, Command::Stop));
            return false;
        }
        sent
    }
    pub fn new(hwnd: HWND) -> Option<Self> {
        Self::with_wait(hwnd, frequency(), |count, handles, timeout| unsafe {
            WaitForMultipleObjects(count, handles, 0, timeout)
        })
    }
    fn with_wait(hwnd: HWND, hz: i64, wait: fn(u32, *const HANDLE, u32) -> u32) -> Option<Self> {
        unsafe {
            if !(1000..=100_000_000_000).contains(&hz) {
                return None;
            }
            let wake = Arc::new(Wake::new()?);
            let event = wake.clone();
            let (tx, rx) = channel();
            let generation = Arc::new(AtomicU64::new(0));
            let current = generation.clone();
            let window = hwnd as usize;
            let reply = Arc::new(AtomicU64::new(0));
            let published = reply.clone();
            let hooks = [
                (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            ]
            .map(|(first, last)| {
                SetWinEventHook(
                    first,
                    last,
                    null_mut(),
                    Some(foreground),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            });
            let fallback = hooks[0].is_null();
            NOTIFY.with(|v| v.set(wake.handles()));
            let spawned = thread::Builder::new()
                .name("Click Engine".into())
                .spawn(move || {
                    // A relative wait timeout remains the fallback if arming fails.
                    let timer = Handle::new(CreateWaitableTimerExW(null(), null(), 2, 0x100002))
                        .or_else(|| {
                            Handle::new(CreateWaitableTimerExW(null(), null(), 0, 0x100002))
                        });
                    let mut sink = processes::Target::default();
                    let mut engine = Engine::default();
                    let mut applied = 0;
                    let publish = |value: u64| {
                        if published.load(Ordering::Relaxed) != value {
                            published.store(value, Ordering::Release);
                            if PostMessageW(window as HWND, STATE, 0, 0) == 0 {
                                SetTimer(window as HWND, 29, 50, None);
                            }
                        }
                    };
                    let mut pending = None;
                    let mut quit = false;
                    let mut refresh = true;
                    let mut must_release = false;
                    let mut failed_release = false;
                    let retry = || {
                        thread::sleep(std::time::Duration::from_millis(10));
                        true
                    };
                    loop {
                        while let Ok((session, c)) = rx.try_recv() {
                            match c {
                                Command::Start(p, pin) => {
                                    engine.enabled = false;
                                    applied = session;
                                    pending = Some((p, pin, session))
                                }
                                Command::Stop => {
                                    failed_release = false;
                                    applied = session;
                                    engine.enabled = false;
                                    pending = None;
                                }
                                // Installation can only observe an idle engine.
                                Command::PrepareInstall(reply) => {
                                    let idle = !engine.enabled
                                        && pending.is_none()
                                        && !failed_release
                                        && engine.clean()
                                        && session == applied
                                        && current.load(Ordering::Acquire) == applied;
                                    // The per-request channel owns the result. The UI also
                                    // checks it on a short-lived timer if this wake is lost.
                                    if reply.send(idle).is_ok() {
                                        PostMessageW(window as HWND, RELEASED, 0, 0);
                                    }
                                }
                                Command::Quit => {
                                    quit = true;
                                    break;
                                }
                            }
                        }
                        if quit {
                            break;
                        }
                        if !engine.enabled || engine.release_error() {
                            let resume = engine.enabled;
                            if failed_release || !drain(&mut engine, &mut sink, retry) {
                                // Only a new Stop may resume this drain.
                                pending = None;
                                failed_release = true;
                                publish(ack(applied, 5));
                                if current.load(Ordering::Acquire) == applied
                                    && wait(2, event.handles().as_ptr(), 100) == WAIT_FAILED
                                {
                                    break;
                                }
                                continue;
                            }
                            must_release = false;
                            if current.load(Ordering::Acquire) != applied {
                                continue;
                            }
                            if resume {
                                engine.enabled = true;
                                engine.pause();
                                refresh = true;
                            } else {
                                sink.reset();
                            }
                            if let Some((p, pin, session)) = pending.take() {
                                sink.session = Some((current.clone(), session));
                                sink.selection = Some(pin);
                                let low = p.low_load();
                                sink.binding = p.target;
                                engine.start_mode(&p.rows, hz, counter(), low);
                                if !engine.enabled {
                                    publish(ack(applied, FAILED));
                                    break;
                                }
                                refresh = true;
                            }
                        }
                        if engine.enabled && refresh && sink.refresh() {
                            engine.pause();
                            must_release |= !engine.clean();
                        }
                        let (active, mut deadline) = if must_release && !engine.release(&mut sink) {
                            (
                                false,
                                Some(
                                    counter()
                                        + if engine.release_error() {
                                            hz / 5
                                        } else {
                                            hz / 50
                                        },
                                ),
                            )
                        } else {
                            must_release = false;
                            engine.tick(&mut sink, hz)
                        };
                        // Resolve outstanding releases before reporting a final failure.
                        if engine.release_error() {
                            continue;
                        }
                        let status = if must_release {
                            2
                        } else if active && engine.blocked() {
                            4
                        } else if !engine.enabled && engine.clean() {
                            0
                        } else if active {
                            1
                        } else {
                            2
                        };
                        let [primary, backup] = event.handles();
                        let mut handles = [primary, backup, null_mut(), null_mut()];
                        let mut count = 2;
                        if engine.enabled {
                            if let Some(h) = sink.process() {
                                handles[count] = h;
                                count += 1;
                            }
                            // Backstop foreground events lost during desktop switches and suspend.
                            if !active || fallback {
                                let check = counter() + if fallback { hz / 25 } else { hz };
                                deadline = Some(deadline.unwrap_or(check).min(check));
                            }
                        }
                        let mut timeout = INFINITE;
                        let mut timed_index = usize::MAX;
                        if let Some(d) = deadline {
                            let remaining = d - counter();
                            let due = relative(remaining, hz);
                            if let Some(t) = &timer
                                && SetWaitableTimer(t.0, &due, 0, None, null(), 0) != 0
                            {
                                timed_index = count;
                                handles[count] = t.0;
                                count += 1;
                            } else {
                                // Include the upper end of randomized waits. INFINITE is reserved.
                                timeout = ((i128::from(remaining.max(0)) * 1000 + i128::from(hz)
                                    - 1)
                                    / i128::from(hz))
                                .clamp(1, i128::from(INFINITE - 1))
                                    as u32;
                            }
                        } else if let Some(t) = &timer {
                            CancelWaitableTimer(t.0);
                        }
                        if current.load(Ordering::Acquire) != applied {
                            continue;
                        }
                        publish(ack(applied, status));
                        // A queued command must survive the loss of both events.
                        // Keep the original armed timer and avoid refreshing the
                        // target on watchdog ticks. Never infer an ACK from time.
                        let limit = if engine.enabled { 100 } else { 1000 };
                        let r = loop {
                            let result = wait(count as u32, handles.as_ptr(), timeout.min(limit));
                            if result != WAIT_TIMEOUT
                                || timeout != INFINITE
                                || current.load(Ordering::Acquire) != applied
                            {
                                break result;
                            }
                        };
                        if r == WAIT_FAILED {
                            break;
                        }
                        refresh = r as usize != timed_index
                            || !active
                            || fallback
                            || !engine.clean() && sink.focus_changed();
                    }
                    if !failed_release {
                        drain(&mut engine, &mut sink, retry);
                    }
                    if !quit {
                        publish(ack(applied, FAILED));
                    }
                });
            let Ok(join) = spawned else {
                NOTIFY.with(|v| v.set([null_mut(); 2]));
                for hook in hooks {
                    if !hook.is_null() {
                        UnhookWinEvent(hook);
                    }
                }
                return None;
            };
            Some(Self {
                reply,
                wake,
                tx,
                generation,
                join: Some(join),
                hooks,
            })
        }
    }
    pub fn changed(&self) {
        self.wake.wake();
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.try_send(Command::Quit);
        NOTIFY.with(|v| v.set([null_mut(); 2]));
        unsafe {
            for hook in self.hooks {
                if !hook.is_null() {
                    UnhookWinEvent(hook);
                }
            }
        }
        // Shutdown is acknowledged before window destruction. Never block
        // teardown on a thread stuck in an OS call.
        if let Some(j) = self.join.take()
            && j.is_finished()
        {
            let _ = j.join();
        }
    }
}

#[test]
fn only_current_commands_can_unlock_the_ui() {
    for i in 1..=100 {
        for status in [0, 1, 2, 4, 5, 7] {
            assert_eq!(read_ack(ack(i, status), i + 1), None);
            assert_eq!(read_ack(ack(i, status), i), Some(status as usize));
        }
        assert_eq!(read_ack(ack(i, FAILED), i + 1), Some(3));
    }
}
#[test]
fn broken_worker_rejects_start_and_stop() {
    let (tx, rx) = channel();
    drop(rx);
    let mut w = Worker {
        tx,
        wake: Arc::new(Wake::new().unwrap()),
        generation: Arc::new(AtomicU64::new(0)),
        reply: Arc::new(AtomicU64::new(0)),
        join: None,
        hooks: [null_mut(); 2],
    };
    assert!(!w.try_send(Command::Stop));
    let (go, wait) = channel::<()>();
    w.join = Some(thread::spawn(move || {
        let _ = wait.recv();
    }));
    assert!(!w.try_send(Command::Stop));
    assert_eq!(w.status(), None);
    w.reply.store(FAILED, Ordering::Release);
    assert!(!w.try_send(Command::Stop));
    drop(go);
}

#[test]
fn wait_failure_and_rejected_commands_are_terminal() {
    assert!(Worker::with_wait(null_mut(), 0, |_, _, _| WAIT_FAILED).is_none());
    let wait_error = Worker::with_wait(null_mut(), frequency(), |_, _, _| WAIT_FAILED).unwrap();
    let wait_for = |w: &Worker, code| {
        let start = std::time::Instant::now();
        while w.status() != Some(code) {
            assert!(start.elapsed().as_secs() < 4);
            std::thread::yield_now();
        }
    };
    wait_for(&wait_error, 3);
    assert!(!wait_error.try_send(Command::Stop));
    drop(wait_error);
    let w = Worker::new(null_mut()).unwrap();
    let mut p = Profile::new("Test");
    p.rows.clear();
    assert!(w.try_send(Command::Start(p, Default::default())));
    wait_for(&w, 3);
    assert!(!w.try_send(Command::Stop));
}

#[test]
fn rapid_commands_do_not_acknowledge_a_previous_session() {
    let w = Worker::new(null_mut()).unwrap();
    let p = Profile::new("Test");
    for _ in 0..100 {
        assert!(w.try_send(Command::Start(p.clone(), Default::default())));
        assert!(w.try_send(Command::Stop));
    }
    let until = std::time::Instant::now();
    while w.status() != Some(0) {
        assert!(until.elapsed().as_secs() < 5);
        std::thread::yield_now();
    }
    assert!(w.try_send(Command::Start(p, Default::default())));
    drop(w);
}

#[cfg(test)]
mod release_tests {
    use super::*;
    #[derive(Default)]
    struct Controlled {
        failures: usize,
        partial: bool,
        log: Vec<(usize, Kind, u32)>,
    }
    impl Sink for Controlled {
        fn eligible(&mut self, _: bool) -> bool {
            true
        }
        fn now(&self) -> i64 {
            1000
        }
        fn attempt(&mut self, key: usize, kind: Kind) -> Option<u32> {
            // Model the same occupied-key check as the Windows input sink.
            if kind == Kind::Down && self.log.contains(&(key, Kind::Down, 1)) {
                return None;
            }
            Some(self.send(key, kind))
        }
        fn send(&mut self, key: usize, kind: Kind) -> u32 {
            let n = match kind {
                Kind::Up if self.failures > 0 => {
                    self.failures -= 1;
                    0
                }
                Kind::Pair if !self.partial => 2,
                _ => 1,
            };
            self.log.push((key, kind, n));
            n
        }
    }
    fn held(keys: &[usize]) -> (Engine, Controlled) {
        let mut e = Engine::default();
        let mut s = Controlled::default();
        e.start(
            keys.iter()
                .map(|&key| Row {
                    key,
                    ms: 500,
                    on: true,
                    hold: true,
                })
                .collect::<Vec<_>>(),
            1000,
            0,
        );
        e.tick(&mut s, 1000);
        assert!(!e.clean());
        (e, s)
    }
    #[test]
    fn retry_only_owned_and_unreleased_inputs() {
        for keys in [
            &[26][..],
            &[26, 10],
            &[111],
            &[26, 111, 112],
            &[26, 26],
            &[26, 10, 111, 112],
        ] {
            for failures in [0, 1, 3, 7, 11] {
                let (mut e, mut s) = held(keys);
                let owned = s
                    .log
                    .iter()
                    .map(|&(k, kind, n)| {
                        assert_eq!((kind, n), (Kind::Down, 1));
                        k
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    owned.len(),
                    keys.iter().collect::<std::collections::HashSet<_>>().len()
                );
                s.failures = failures;
                assert!(drain(&mut e, &mut s, || true));
                assert!(e.clean() && !e.enabled);
                let count = s.log.len();
                assert!(drain(&mut e, &mut s, || panic!()));
                assert_eq!(s.log.len(), count);
                assert_eq!(count, 2 * owned.len() + failures);
                for key in owned {
                    assert_eq!(
                        s.log.iter().filter(|&&v| v == (key, Kind::Up, 1)).count(),
                        1
                    );
                }
            }
        }
    }
    #[test]
    fn shutdown_with_partial_pair_and_permanent_failure() {
        let mut e = Engine::default();
        let mut s = Controlled {
            partial: true,
            failures: 100,
            ..Default::default()
        };
        e.start(
            [Row {
                key: 10,
                ms: 500,
                on: true,
                hold: false,
            }],
            1000,
            0,
        );
        e.tick(&mut s, 1000);
        assert_eq!(s.log, [(10, Kind::Pair, 1), (10, Kind::Up, 0)]);
        assert!(!drain(&mut e, &mut s, || true));
        assert_eq!(s.log.len(), 14);
        assert!(!e.clean() && !e.enabled && e.release_error());
        s.failures = 0;
        assert!(drain(&mut e, &mut s, || panic!()));
        assert_eq!(s.log.last(), Some(&(10, Kind::Up, 1)));
    }
    #[test]
    fn fifteen_rows_release_q_and_mouse_only_once_before_idle() {
        let mut e = Engine::default();
        let mut sink = Controlled::default();
        let keys = [1, 2, 3, 4, 5, 26, 59, 10, 11, 12, 13, 14, 15, 111, 112];
        let rows = keys.map(|key| Row {
            key,
            ms: 1000,
            on: true,
            hold: matches!(key, 26 | 111 | 112),
        });
        e.start(rows, 1000, 0);
        e.tick(&mut sink, 1000);
        sink.failures = 1;
        assert!(!drain(&mut e, &mut sink, || false));
        assert!(!e.clean());
        assert!(drain(&mut e, &mut sink, || true));
        assert!(e.clean() && !e.enabled);
        for key in [26, 111, 112] {
            for event in [Kind::Down, Kind::Up] {
                assert_eq!(
                    sink.log.iter().filter(|&&a| a == (key, event, 1)).count(),
                    1
                );
            }
        }
        assert!(
            sink.log
                .iter()
                .filter(|e| e.1 == Kind::Up)
                .all(|e| matches!(e.0, 26 | 111 | 112))
        );
        let size = sink.log.len();
        for _ in 0..100 {
            e.tick(&mut sink, 1000);
        }
        assert_eq!(size, sink.log.len());
    }
    #[test]
    fn interrupted_drain_keeps_ownership_and_has_a_deadline() {
        let (mut e, mut s) = held(&[26, 112]);
        s.failures = 100;
        assert!(!drain(&mut e, &mut s, || false));
        assert_eq!(s.log.len(), 4);
        assert!(!drain(&mut e, &mut s, || {
            thread::sleep(std::time::Duration::from_millis(210));
            true
        }));
        assert_eq!(s.log.len(), 6);
        assert!(!e.clean());
    }
}

#[test]
fn stop_survives_an_undeliverable_state_message() {
    // Invalid window: neither a posted notification nor the window timer can
    // be relied on. The UI's transition watch still has the atomic result.
    let w = Worker::new(INVALID_HANDLE_VALUE).unwrap();
    for _ in 0..8 {
        assert!(w.try_send(Command::Start(Profile::new("Test"), Default::default())));
        assert!(w.try_send(Command::Stop));
        assert!(w.try_send(Command::Stop));
        let start = std::time::Instant::now();
        while w.status() != Some(0) {
            assert!(start.elapsed().as_secs() < 3);
            thread::yield_now();
        }
    }
}

#[test]
fn lost_wake_cannot_strand_a_stop() {
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};
    static WAITING: AtomicBool = AtomicBool::new(false);
    let w = Worker::with_wait(INVALID_HANDLE_VALUE, frequency(), |count, handles, ms| {
        WAITING.store(true, Ordering::Release);
        unsafe { WaitForMultipleObjects(count, handles, 0, ms) }
    })
    .unwrap();
    let t = Instant::now();
    while !WAITING.load(Ordering::Acquire) {
        assert!(t.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(1));
    }
    // Enqueue normally, but deliberately deliver neither notification.
    let generation = w.generation.fetch_add(1, Ordering::AcqRel) + 1;
    w.tx.send((generation, Command::Stop)).unwrap();
    let t = Instant::now();
    while w.status() != Some(0) {
        assert!(
            t.elapsed() < Duration::from_millis(1800),
            "lost both wake signals"
        );
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(w.reply.load(Ordering::Acquire), ack(generation, 0));
}
