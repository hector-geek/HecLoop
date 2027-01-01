// Maintain the phase until a pause or a severely delayed wake requires a fresh origin.
#[derive(Clone, Copy, Default, Debug)]
pub struct Clock {
    start: i64,
    period: i64,
    pub due: i64,
}
impl Clock {
    pub fn new(start: i64, hz: i64, ms: u32) -> Self {
        let period = hz * ms as i64;
        Self {
            start,
            period,
            due: start.saturating_add((period + 999) / 1000),
        }
    }
    pub fn advance(&mut self, now: i64) {
        if self.due > now {
            return;
        }
        let elapsed = (i128::from(now) - i128::from(self.start)) * 1000;
        let left = self.period as i128 - elapsed % self.period as i128;
        // Keep the phase under ordinary jitter. A late wake just before the
        // next boundary must not produce an accelerated catch-up pair.
        // After a missed period the old phase is no longer a useful
        // baseline. Count the next full interval from the accepted send.
        let late = (i128::from(now) - i128::from(self.due)) * 1000;
        if late >= self.period as i128 || left * 2 < self.period as i128 {
            self.start = now;
            self.due = now.saturating_add((self.period + 999) / 1000);
        } else {
            self.due = now.saturating_add(((left + 999) / 1000) as i64);
        }
    }
}
pub fn relative(ticks: i64, hz: i64) -> i64 {
    -((ticks.max(0) as i128 * 10_000_000 + hz as i128 - 1) / hz as i128).max(1) as i64
}

use crate::profiles::MIN_KEY_INTERVAL_MS;
pub const RANDOMIZATION_PERCENT: u32 = 20;
pub const GLOBAL_MIN_GAP_MS: u32 = 30;

pub fn interval_bounds(configured: u32) -> (u32, u32) {
    // 600000 ms limits user input, not the upper end of the draw.
    let base = u64::from(configured.max(MIN_KEY_INTERVAL_MS));
    let pct = u64::from(RANDOMIZATION_PERCENT);
    let min = (base * (100 - pct)).div_ceil(100);
    let max = base * (100 + pct) / 100;
    (
        MIN_KEY_INTERVAL_MS.max(min as u32),
        max.min(u32::MAX.into()) as u32,
    )
}

// The worker validates its QPC frequency (at most 100 GHz).
pub(crate) fn ticks(hz: i64, ms: u32) -> i64 {
    (hz * i64::from(ms) + 999) / 1000
}

// SplitMix64 for timing only. Seed once per worker, independently of profile
// data. Reject the incomplete residue group instead of clamping a draw.
pub(crate) struct TimingRng(pub u64);
impl Default for TimingRng {
    fn default() -> Self {
        use std::hash::{BuildHasher, RandomState};
        Self(RandomState::new().hash_one(0_u64))
    }
}
impl TimingRng {
    pub(crate) fn draw(&mut self, configured: u32) -> u32 {
        let (lo, hi) = interval_bounds(configured);
        let width = hi - lo + 1;
        let cutoff = width.wrapping_neg() % width;
        loop {
            self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
            let x = (z ^ (z >> 31)) as u32;
            if x >= cutoff {
                return lo + x % width;
            }
        }
    }
}
