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
thread_local! {static NOTIFY:Cell<HANDLE>=const{Cell::new(null_mut())};}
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
        if !v.get().is_null() {
            unsafe {
                SetEvent(v.get());
            }
        }
    });
}
#[expect(
    clippy::large_enum_variant,
    reason = "Keep the start snapshot inline to avoid another allocation when toggling input"
)]
pub enum Command {
    Start(Profile, processes::Selection),
    Stop,
    Quit,
    PrepareInstall,
}
pub struct Worker {
    wake: Arc<Signal>,
    tx: Sender<(u64, Command)>,
    generation: Arc<AtomicU64>,
    join: Option<JoinHandle<()>>,
    hooks: [HWINEVENTHOOK; 2],
}
impl Worker {
    pub fn send(&self, c: Command) {
        self.try_send(c);
    }
    pub fn try_send(&self, c: Command) -> bool {
        // Publish cancellation before waking the worker, even if it is
        // currently processing a simultaneous group of rows.
        let generation = if matches!(c, Command::PrepareInstall) {
            self.generation.load(Ordering::Acquire)
        } else {
            self.generation
                .fetch_add(1, Ordering::AcqRel)
                .wrapping_add(1)
        };
        let sent = self.tx.send((generation, c)).is_ok();
        self.wake.wake();
        sent
    }
    pub fn new(hwnd: HWND) -> Option<Self> {
        unsafe {
            let hz = frequency();
            if !(1000..=100_000_000_000).contains(&hz) {
                return None;
            }
            let wake = Arc::new(Signal::new()?);
            let event = wake.clone();
            let (tx, rx) = channel();
            let generation = Arc::new(AtomicU64::new(0));
            let current = generation.clone();
            let window = hwnd as usize;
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
            NOTIFY.with(|v| v.set(wake.raw()));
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
                    let mut last = 0;
                    let mut pending = None;
                    let mut quit = false;
                    let mut preparing = false;
                    let mut refresh = true;
                    let mut must_release = false;
                    loop {
                        while let Ok((session, c)) = rx.try_recv() {
                            match c {
                                Command::Start(p, pin) => {
                                    engine.enabled = false;
                                    last = 0;
                                    pending = Some((p, pin, session))
                                }
                                Command::Stop => {
                                    engine.enabled = false;
                                    pending = None;
                                }
                                // Installation can only observe an idle engine.
                                Command::PrepareInstall => {
                                    if engine.enabled || pending.is_some() {
                                        PostMessageW(window as HWND, RELEASED, 1, 0);
                                    } else {
                                        preparing = true;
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
                        if !engine.enabled && engine.release(&mut sink) {
                            sink.reset();
                            if let Some((p, pin, session)) = pending.take() {
                                sink.session = Some((current.clone(), session));
                                sink.selection = Some(pin);
                                sink.binding = p.target;
                                engine.start_mode(p.rows, hz, counter(), p.low_load_mode_enabled);
                                refresh = true;
                            }
                        }
                        if engine.enabled && refresh {
                            if sink.focus_changed() {
                                engine.pause();
                                must_release |= !engine.clean();
                            }
                            sink.refresh();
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
                        // A deferred start must not get stranded if the previous release
                        // succeeded on the second try while processing this wake.
                        if pending.is_some() && engine.clean() {
                            continue;
                        }
                        if preparing && !engine.enabled && engine.clean() {
                            preparing = false;
                            PostMessageW(window as HWND, RELEASED, 0, 0);
                        }
                        let status = if engine.release_error() {
                            5
                        } else if active && engine.blocked() {
                            4
                        } else if !engine.enabled && engine.clean() {
                            0
                        } else if active {
                            1
                        } else {
                            2
                        };
                        let mut handles = [event.raw(), null_mut(), null_mut()];
                        let mut count = 1;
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
                        if status != last {
                            PostMessageW(window as HWND, STATE, status, 0);
                            last = status
                        }
                        let r = WaitForMultipleObjects(count as u32, handles.as_ptr(), 0, timeout);
                        if r == WAIT_FAILED {
                            PostMessageW(window as HWND, STATE, 3, 0);
                            break;
                        }
                        refresh = r as usize != timed_index
                            || !active
                            || fallback
                            || !engine.clean() && sink.focus_changed();
                    }
                    engine.enabled = false;
                    for _ in 0..12 {
                        if engine.release(&mut sink) {
                            break;
                        }
                        WaitForSingleObject(event.raw(), 10);
                    }
                });
            let Ok(join) = spawned else {
                NOTIFY.with(|v| v.set(null_mut()));
                for hook in hooks {
                    if !hook.is_null() {
                        UnhookWinEvent(hook);
                    }
                }
                return None;
            };
            Some(Self {
                wake,
                tx,
                generation,
                join: Some(join),
                hooks,
            })
        }
    }
    pub fn changed(&self) {
        self.wake.wake()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.send(Command::Quit);
        NOTIFY.with(|v| v.set(null_mut()));
        unsafe {
            for hook in self.hooks {
                if !hook.is_null() {
                    UnhookWinEvent(hook);
                }
            }
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
