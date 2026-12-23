use crate::{profiles::Row, scheduler::Clock};
pub trait Sink {
    fn eligible(&mut self, mouse: bool) -> bool;
    fn send(&mut self, key: usize, kind: Kind) -> u32;
    // None indicates loss of eligibility before the system call.
    fn attempt(&mut self, key: usize, kind: Kind) -> Option<u32> {
        Some(self.send(key, kind))
    }
    fn now(&self) -> i64;
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Down,
    Up,
    Pair,
    Wheel,
}
#[derive(Default)]
pub struct Engine {
    rows: [Row; 10],
    clocks: [Clock; 10],
    held: [bool; 10],
    paused: [bool; 10],
    pending: Option<usize>,
    failures: u8,
    release_failures: u8,
    pub enabled: bool,
}
impl Engine {
    pub fn start(&mut self, rows: [Row; 10], hz: i64, t: i64) {
        if !self.clean() {
            return;
        }
        self.failures = 0;
        self.release_failures = 0;
        self.rows = rows;
        self.paused.fill(false);
        self.clocks = rows.map(|r| Clock::new(t, hz, r.ms));
        self.enabled = true;
    }
    pub fn blocked(&self) -> bool {
        self.failures >= 3
    }
    pub fn release_error(&self) -> bool {
        self.release_failures >= 3
    }
    fn note(&mut self, ok: bool) {
        self.failures = if ok {
            0
        } else {
            self.failures.saturating_add(1)
        };
    }
    pub fn pause(&mut self) {
        self.failures = 0;
        self.paused.fill(true);
    }
    pub fn clean(&self) -> bool {
        self.pending.is_none() && !self.held.iter().any(|x| *x)
    }
    pub fn release(&mut self, s: &mut impl Sink) -> bool {
        if let Some(k) = self.pending
            && s.send(k, Kind::Up) == 1
        {
            self.pending = None;
        }
        for (i, h) in self.held.iter_mut().enumerate() {
            if *h && s.send(self.rows[i].key, Kind::Up) == 1 {
                *h = false;
            }
        }
        let ok = self.clean();
        self.release_failures = if ok {
            0
        } else {
            self.release_failures.saturating_add(1)
        };
        ok
    }
    pub fn tick(&mut self, s: &mut impl Sink, hz: i64) -> (bool, Option<i64>) {
        let retry_ticks = if self.release_error() || self.blocked() {
            hz / 5
        } else {
            hz / 50
        };
        let retry = || retry_ticks;
        if !self.enabled || self.pending.is_some() || self.release_failures != 0 {
            if !self.release(s) {
                return (false, Some(s.now() + retry()));
            }
            if !self.enabled {
                return (false, None);
            }
        }
        if !s.eligible(false) {
            self.pause();
            let ok = self.release(s);
            return (false, (!ok).then(|| s.now() + retry()));
        }
        let mut next = i64::MAX;
        let mut active = false;
        let mut sent = false;
        for i in 0..10 {
            let r = self.rows[i];
            if !r.on {
                continue;
            }
            let mouse = crate::keys::is_mouse(r.key);
            let now = s.now();
            if !r.hold && self.clocks[i].due > now && !mouse {
                next = next.min(self.clocks[i].due);
                active = true;
                continue;
            }
            if (mouse || sent) && !s.eligible(mouse) {
                self.paused[i] = true;
                if !s.eligible(false) {
                    self.pause();
                    let ok = self.release(s);
                    return (false, (!ok).then(|| s.now() + retry()));
                }
                if self.held[i] {
                    sent = true;
                    if s.send(r.key, Kind::Up) == 1 {
                        self.held[i] = false
                    } else {
                        self.release_failures = 1;
                        return (false, Some(now + retry()));
                    }
                }
                next = next.min(now + hz / 60);
                continue;
            }
            active = true;
            if r.hold {
                if !self.held[i] {
                    sent = true;
                    let n = s.attempt(r.key, Kind::Down);
                    self.held[i] = n == Some(1);
                    if n.is_some() {
                        self.note(self.held[i]);
                    }
                    if !self.held[i] {
                        next = next.min(now + retry());
                    }
                }
                // Keep a single deadline. A keyboard hold alone must not wait
                // forever if the foreground event was lost.
                next = next.min(now + if mouse { hz / 60 } else { hz / 5 });
            } else {
                if now >= self.clocks[i].due {
                    let kind = if crate::keys::is_wheel(r.key) {
                        Kind::Wheel
                    } else {
                        Kind::Pair
                    };
                    sent = true;
                    // A missed deadline on focus loss can fall just before the next
                    // phase boundary. Send once and start a fresh period on return.
                    let n = s.attempt(r.key, kind);
                    if let Some(count) = n {
                        self.note(count == if kind == Kind::Pair { 2 } else { 1 });
                    }
                    if self.paused[i] {
                        self.clocks[i] = Clock::new(s.now(), hz, r.ms);
                        self.paused[i] = false;
                    }
                    if n == Some(1) && kind == Kind::Pair && s.send(r.key, Kind::Up) != 1 {
                        self.pending = Some(r.key);
                        self.release_failures = 1;
                        self.clocks[i].advance(s.now());
                        return (false, Some(s.now() + retry()));
                    }
                    self.clocks[i].advance(s.now());
                }
                next = next.min(self.clocks[i].due);
            }
        }
        (active, (next != i64::MAX).then_some(next))
    }
}
