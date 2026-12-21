use crate::{profiles::Row, scheduler::Clock};
pub trait Sink {
    fn eligible(&mut self, mouse: bool) -> bool;
    fn send(&mut self, key: usize, kind: Kind) -> u32;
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
    pub enabled: bool,
    pub sent: u64,
    pub failures: u64,
}
impl Engine {
    pub fn start(&mut self, rows: [Row; 10], hz: i64, t: i64) {
        self.rows = rows;
        self.paused.fill(false);
        self.clocks = rows.map(|r| Clock::new(t, hz, r.ms));
        self.enabled = true;
    }
    pub fn pause(&mut self) {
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
        self.clean()
    }
    pub fn tick(&mut self, s: &mut impl Sink, hz: i64) -> (bool, Option<i64>) {
        let retry = || hz / 50;
        if !self.enabled || self.pending.is_some() {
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
            let mouse = r.key >= 111;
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
                    }
                }
                next = next.min(now + hz / 60);
                continue;
            }
            active = true;
            if r.hold {
                if !self.held[i] {
                    sent = true;
                    self.held[i] = s.send(r.key, Kind::Down) == 1;
                    if !self.held[i] {
                        self.failures += 1;
                        next = next.min(now + retry());
                    }
                }
                if mouse {
                    next = next.min(now + hz / 60)
                }
            } else {
                if now >= self.clocks[i].due {
                    let kind = if r.key >= 116 {
                        Kind::Wheel
                    } else {
                        Kind::Pair
                    };
                    sent = true;
                    // A missed deadline on focus loss can fall just before the next
                    // phase boundary. Send once and start a fresh period on return.
                    let n = s.send(r.key, kind);
                    if self.paused[i] {
                        self.clocks[i] = Clock::new(s.now(), hz, r.ms);
                        self.paused[i] = false;
                    }
                    if n == 0 {
                        self.failures += 1;
                    } else if n == 1 && kind == Kind::Pair {
                        self.failures += 1;
                        if s.send(r.key, Kind::Up) != 1 {
                            self.pending = Some(r.key);
                            self.clocks[i].advance(s.now());
                            return (false, Some(s.now() + retry()));
                        }
                    } else {
                        self.sent += 1;
                    }
                    self.clocks[i].advance(s.now());
                }
                next = next.min(self.clocks[i].due);
            }
        }
        (active, (next != i64::MAX).then_some(next))
    }
}
