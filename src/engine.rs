use crate::{
    keys::KEYS,
    profiles::{MAX_ACTION_ROWS, MIN_KEY_INTERVAL_MS, Row},
    scheduler::{Clock, GLOBAL_MIN_GAP_MS, TimingRng, ticks},
};
pub trait Sink {
    fn eligible(&mut self, mouse: bool) -> bool;
    fn send(&mut self, key: usize, kind: Kind) -> u32;
    // None indicates loss of eligibility before the system call.
    fn attempt(&mut self, key: usize, kind: Kind) -> Option<u32> {
        Some(self.send(key, kind))
    }
    fn attempt_before(&mut self, key: usize, kind: Kind, expiry: i64) -> Option<u32> {
        if self.now() >= expiry {
            return None;
        }
        self.attempt(key, kind)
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
// Per-key history outlives a session. Only accepted ordinary downs update it.
// IDs in the action catalog have distinct physical sources (including wheel directions).
struct History {
    at: [i64; KEYS.len()],
    last: i64,
}
impl Default for History {
    fn default() -> Self {
        Self {
            at: [i64::MIN; KEYS.len()],
            last: i64::MIN,
        }
    }
}

#[derive(Default)]
pub struct Engine {
    rows: [Row; MAX_ACTION_ROWS],
    clocks: [Clock; MAX_ACTION_ROWS],
    held: [bool; MAX_ACTION_ROWS],
    paused: [bool; MAX_ACTION_ROWS],
    low: bool,
    rng: TimingRng,
    history: History,
    // The clock keeps the original deadline. A retry never changes its age.
    retry_at: [i64; MAX_ACTION_ROWS],
    selected_ms: [u32; MAX_ACTION_ROWS],
    phase: [i64; MAX_ACTION_ROWS],
    count: usize,
    cursor: usize,
    pending: Option<usize>,
    failures: u8,
    release_failures: u8,
    pub enabled: bool,
}
impl Engine {
    pub fn start(&mut self, rows: impl AsRef<[Row]>, hz: i64, t: i64) {
        self.start_mode(rows, hz, t, false);
    }
    pub fn start_mode(&mut self, rows: impl AsRef<[Row]>, hz: i64, t: i64, low_load: bool) {
        if !self.clean() {
            return;
        }
        self.failures = 0;
        self.release_failures = 0;
        self.low = low_load;
        self.retry_at.fill(i64::MIN);
        self.selected_ms.fill(0);
        let rows = rows.as_ref();
        if rows.is_empty()
            || rows.len() > MAX_ACTION_ROWS
            || rows.iter().any(|r| r.on && r.key >= KEYS.len())
        {
            self.enabled = false;
            return;
        }
        self.count = rows.len();
        self.cursor %= self.count;
        self.rows.fill(Row::EMPTY);
        self.rows[..self.count].copy_from_slice(rows);
        self.phase.fill(0);
        self.paused.fill(false);
        self.clocks = self
            .rows
            .map(|r| Clock::new(t, hz, r.effective_ms(low_load)));
        if low_load {
            let repeats = || rows.iter().filter(|r| r.on && !r.hold);
            // Spread one cycle of the shortest base evenly, skipping holds.
            if let Some(ms) = repeats().map(|r| r.effective_ms(true)).min() {
                let count = repeats().count() as i64;
                let cycle = ticks(hz, ms);
                let mut rank = 0;
                for (i, row) in rows.iter().enumerate() {
                    if row.on && !row.hold {
                        self.phase[i] = (rank * cycle + count - 1) / count;
                        self.clocks[i].due = t.saturating_add(self.phase[i]);
                        rank += 1;
                    }
                }
            }
        } else {
            self.cursor = 0;
        }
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
    fn ready(&self, i: usize, hz: i64) -> i64 {
        self.clocks[i]
            .due
            .max(self.retry_at[i])
            .max(
                self.history
                    .last
                    .saturating_add(ticks(hz, GLOBAL_MIN_GAP_MS)),
            )
            .max(self.history.at[self.rows[i].key].saturating_add(ticks(hz, MIN_KEY_INTERVAL_MS)))
    }

    fn expired(&self, i: usize, hz: i64) -> i64 {
        self.clocks[i]
            .due
            .saturating_add(ticks(hz, self.rows[i].effective_ms(true)))
    }
    fn send_repeat(&mut self, s: &mut impl Sink, i: usize, hz: i64) -> (Option<u32>, i64) {
        let r = self.rows[i];
        let kind = if crate::keys::is_wheel(r.key) {
            Kind::Wheel
        } else {
            Kind::Pair
        };
        let result = if self.low {
            s.attempt_before(r.key, kind, self.expired(i, hz))
        } else {
            s.attempt(r.key, kind)
        };
        // SendInput reports acceptance of the pair, not a separate timestamp for
        // the down. Using its return time is conservative even on a slow call.
        let now = s.now();
        if let Some(n) = result {
            self.note(n == if kind == Kind::Wheel { 1 } else { 2 });
            if n > 0 {
                self.history.at[r.key] = now;
                self.history.last = now;
            }
            if n == 1 && kind == Kind::Pair && s.send(r.key, Kind::Up) != 1 {
                self.pending = Some(r.key);
                self.release_failures = 1;
            }
        }
        (result, now)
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
                return (false, Some(s.now().saturating_add(retry())));
            }
            if !self.enabled {
                return (false, None);
            }
        }
        if !s.eligible(false) {
            self.pause();
            let ok = self.release(s);
            return (false, (!ok).then(|| s.now().saturating_add(retry())));
        }
        let mut next = i64::MAX;
        let mut active = false;
        let mut sent = false;
        let mut delivered = 0u128;
        let mut now = s.now();
        let mut next_repeat = i64::MAX;
        let mut ready_rows = 0u16;
        let mut chosen = None;
        let mut oldest = i64::MAX;
        let mut candidates = 0_u128;
        let first = self.cursor;
        for offset in 0..self.count {
            let i = (first + offset) % self.count;
            let r = self.rows[i];
            if !r.on {
                continue;
            }
            let mouse = crate::keys::is_mouse(r.key);
            let due = self.clocks[i].due;
            if !self.low && !r.hold && due > now && !mouse {
                next_repeat = next_repeat.min(due);
                active = true;
                continue;
            }
            if (mouse || sent) && !s.eligible(mouse) {
                self.paused[i] = true;
                if !s.eligible(false) {
                    self.pause();
                    let ok = self.release(s);
                    return (false, (!ok).then(|| s.now().saturating_add(retry())));
                }
                if self.held[i] {
                    sent = true;
                    if s.send(r.key, Kind::Up) == 1 {
                        self.held[i] = false
                    } else {
                        self.release_failures = 1;
                        return (false, Some(now.saturating_add(retry())));
                    }
                }
                now = s.now();
                next = next.min(now.saturating_add(hz / 60));
                continue;
            }
            active = true;
            if r.hold {
                if !self.held[i] {
                    sent = true;
                    let n = s.attempt(r.key, Kind::Down);
                    now = s.now();
                    self.held[i] = n == Some(1);
                    if n.is_some() {
                        self.note(self.held[i]);
                    }
                    if !self.held[i] {
                        next = next.min(now.saturating_add(retry()));
                    }
                }
                // Keep a single deadline. A keyboard hold alone must not wait
                // forever if the foreground event was lost.
                next = next.min(now.saturating_add(if mouse { hz / 60 } else { hz / 5 }));
            } else if self.low {
                // On resume replace old work, without shortening an unelapsed draw.
                if self.paused[i] {
                    self.paused[i] = false;
                    self.clocks[i].due = due.max(now.saturating_add(self.phase[i]));
                    self.retry_at[i] = i64::MIN;
                } else if now >= self.expired(i, hz) {
                    // Discard the stale occurrence. Never catch up from a backlog.
                    // Duplicates restart in the same slot so their row number
                    // cannot become a permanent advantage after each expiry.
                    let slot = self
                        .rows
                        .iter()
                        .position(|other| other.on && !other.hold && other.key == r.key)
                        .unwrap_or(i);
                    self.clocks[i].due =
                        now.saturating_add(self.phase[slot].max(ticks(hz, GLOBAL_MIN_GAP_MS)));
                    self.retry_at[i] = i64::MIN;
                    self.selected_ms[i] = 0;
                }
                ready_rows |= 1 << i;
                // Nominate at most one row per physical input in circular order.
                // Otherwise an expired duplicate can always lose to the first row.
                let bit = 1u128 << r.key;
                if candidates & bit == 0 && self.ready(i, hz) <= now {
                    candidates |= bit;
                    if self.clocks[i].due < oldest {
                        oldest = self.clocks[i].due;
                        chosen = Some(i);
                    }
                }
            } else {
                if now >= due {
                    let bit = 1u128 << r.key;
                    if delivered & bit == 0 {
                        sent = true;
                        let (n, at) = self.send_repeat(s, i, hz);
                        now = at;
                        if n.is_some() {
                            delivered |= bit;
                        }
                        if self.paused[i] {
                            self.clocks[i] = Clock::new(now, hz, r.ms);
                            self.paused[i] = false;
                        }
                    }
                    // A partial pair already delivered Down. Consume this slot
                    // before retrying Up so recovery cannot replay the pair.
                    self.clocks[i].advance(now);
                    if self.pending.is_some() {
                        return (false, Some(now.saturating_add(retry())));
                    }
                }
                next_repeat = next_repeat.min(self.clocks[i].due);
            }
        }
        if let Some(i) = chosen {
            let r = self.rows[i];
            if !s.eligible(false) {
                self.pause();
                return (
                    false,
                    (!self.release(s)).then(|| s.now().saturating_add(retry())),
                );
            }
            if s.eligible(crate::keys::is_mouse(r.key))
                && self.ready(i, hz) <= s.now()
                && !self
                    .held
                    .iter()
                    .enumerate()
                    .any(|(j, held)| *held && self.rows[j].key == r.key)
            {
                let (n, at) = self.send_repeat(s, i, hz);
                if matches!(n, Some(1..)) {
                    let ms = self.rng.draw(r.ms);
                    self.selected_ms[i] = ms;
                    self.clocks[i].due = at.saturating_add(ticks(hz, ms));
                    self.retry_at[i] = i64::MIN;
                    self.cursor = (i + 1) % self.count;
                    if self.pending.is_some() {
                        return (false, Some(at.saturating_add(retry())));
                    }
                } else {
                    self.retry_at[i] = at.saturating_add(retry());
                }
            } else {
                self.retry_at[i] = s.now().saturating_add(retry());
            }
        }
        while ready_rows != 0 {
            let i = ready_rows.trailing_zeros() as usize;
            ready_rows &= ready_rows - 1;
            next_repeat = next_repeat.min(self.ready(i, hz));
        }
        next = next.min(next_repeat);
        (active, (next != i64::MAX).then_some(next))
    }
}

#[cfg(test)]
mod tests;
