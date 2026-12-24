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
            due: start + (period + 999) / 1000,
        }
    }
    pub fn advance(&mut self, now: i64) {
        if self.due > now {
            return;
        }
        let elapsed = (now - self.start) as i128 * 1000;
        let left = self.period as i128 - elapsed % self.period as i128;
        // Keep the phase under ordinary jitter. A late wake just before the
        // next boundary must not produce an accelerated catch-up pair.
        if left * 2 < self.period as i128 {
            self.start = now;
            self.due = now + (self.period + 999) / 1000;
        } else {
            self.due = now + ((left + 999) / 1000) as i64;
        }
    }
}
pub fn relative(ticks: i64, hz: i64) -> i64 {
    -((ticks.max(0) as i128 * 10_000_000 + hz as i128 - 1) / hz as i128).max(1) as i64
}
