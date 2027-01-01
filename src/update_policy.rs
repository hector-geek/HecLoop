//! Pure scheduling and installation decisions. Wall-clock seconds survive a restart.
//! Process grace uses monotonic milliseconds and is reset on suspend or target change.
use crate::{
    profiles::Binding,
    semver::Version,
    update::{CURRENT, version},
};
use serde_json::{Value, json};

pub const PERIOD: u64 = 30 * 60;
pub const GRACE_MS: u64 = 30_000;

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Schedule {
    pub success: u64,
    failed_at: u64,
    failures: u32,
    retry_after: u64,
    pub etag: Option<String>,
    pub offer: Option<Version>,
}

// Accept a single opaque entity tag. Never interpolate arbitrary registry or
// response text into a request header.
pub fn valid_tag(tag: &str) -> bool {
    let s = tag.strip_prefix("W/").unwrap_or(tag);
    tag.len() <= 512
        && s.len() >= 2
        && s.starts_with('"')
        && s.ends_with('"')
        && s[1..s.len() - 1]
            .bytes()
            .all(|c| c.is_ascii_graphic() && c != b'"')
}
impl Schedule {
    // On a backwards wall-clock jump keep the full cooldown, without
    // postponing retries indefinitely until an erroneous date catches up.
    pub fn rebase(&mut self, now: u64) -> bool {
        if self.failed_at <= now {
            return false;
        }
        self.failed_at = now;
        true
    }
    pub fn cooldown(&self, now: u64) -> u64 {
        self.retry_after
            .saturating_sub(now.saturating_sub(self.failed_at))
    }
    pub fn delay(&self, enabled: bool, now: u64) -> Option<u64> {
        if !enabled {
            return None;
        }
        let (start, interval) = if self.failures > 0 {
            (
                self.failed_at,
                (60u64 << (self.failures - 1).min(5))
                    .min(PERIOD)
                    .max(self.retry_after),
            )
        } else {
            (self.success, PERIOD)
        };
        // Rebase after a backwards system clock adjustment.
        Some(if now < start && self.failures > 0 {
            self.failed_at.saturating_sub(now).saturating_add(interval)
        } else if start == 0 || now < start {
            0
        } else {
            interval.saturating_sub(now - start)
        })
    }
    pub fn checked(&mut self, now: u64, etag: Option<String>, offer: Option<Version>) {
        self.success = now;
        self.etag = etag.filter(|t| valid_tag(t));
        self.offer = offer;
        // Metadata is not a successful download. Keep the streak until
        // verification and staging have completed or there is no offer.
        if offer.is_none() {
            self.reset_retry();
        }
    }
    pub fn failed(&mut self, now: u64) {
        self.fail_for(now, 0);
    }
    pub fn fail_for(&mut self, now: u64, seconds: u64) {
        // A failed manual retry cannot shorten the server's cooldown.
        let left = self
            .retry_after
            .saturating_sub(now.saturating_sub(self.failed_at));
        self.retry_after = seconds.max(left);
        self.failed_at = now;
        self.failures = (self.failures + 1).min(6);
    }
    pub fn reset_retry(&mut self) {
        self.retry_after = 0;
        self.failed_at = 0;
        self.failures = 0;
    }
    pub fn encode(&self) -> Vec<u8> {
        json!({"client":CURRENT,"success":self.success,"failed":self.failed_at,
            "count":self.failures,"retry_after":self.retry_after,"etag":self.etag,"offer":self.offer.map(|v|v.to_string())})
        .to_string()
        .into_bytes()
    }
    pub fn decode(bytes: &[u8]) -> Self {
        let Ok(d) = serde_json::from_slice::<Value>(bytes) else {
            return Self::default();
        };
        let success = d["success"].as_u64().unwrap_or_default();
        let mut s = Self {
            success,
            retry_after: d["retry_after"].as_u64().unwrap_or_default(),
            failed_at: d["failed"].as_u64().unwrap_or_default(),
            failures: d["count"].as_u64().unwrap_or_default().min(6) as u32,
            ..Default::default()
        };
        // The cached decision (including "no newer version") is client-specific.
        if success != 0 && d["client"] == CURRENT {
            if !d["offer"].is_null() {
                let Some(v) = d["offer"]
                    .as_str()
                    .and_then(|raw| version(raw).ok())
                    .filter(|v| Some(*v) > version(CURRENT).ok())
                else {
                    return s;
                };
                s.offer = Some(v);
            }
            s.etag = d["etag"]
                .as_str()
                .filter(|t| valid_tag(t))
                .map(String::from);
        }
        s
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Permission {
    Wait,
    ConfirmStop,
    Direct,
    Watch,
}
pub fn permission(
    target: &Binding,
    running: bool,
    suspended: bool,
    manual: bool,
    _startup: bool,
) -> Permission {
    if suspended {
        return Permission::Wait;
    }
    if running {
        return if manual {
            Permission::ConfirmStop
        } else {
            Permission::Wait
        };
    }
    if manual || matches!(target, Binding::Unselected) {
        Permission::Direct
    } else {
        Permission::Watch
    }
}

#[derive(Default)]
pub struct Grace(Option<u64>);
impl Grace {
    /// Only a conclusive, empty process snapshot may start or complete the timer.
    pub fn observe(&mut self, now_ms: u64, clear: bool) -> Option<u64> {
        if !clear {
            self.0 = None;
            return None;
        }
        let since = *self.0.get_or_insert(now_ms);
        Some(GRACE_MS.saturating_sub(now_ms.saturating_sub(since)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_deadline_across_restart_sleep_and_disable() {
        let mut s = Schedule::default();
        assert_eq!(s.delay(true, 101), Some(0));
        s.checked(101, None, None);
        let mut s = Schedule::decode(&s.encode());
        assert_eq!(s.delay(true, 1900), Some(1));
        assert_eq!(s.delay(true, 1901), Some(0));
        assert_eq!(s.delay(false, 1_000_000), None);
        assert_eq!(s.delay(true, 1_000_000), Some(0));
        s.checked(1_000_000, None, None);
        assert_eq!(s.delay(true, 1_000_000), Some(1800));
        assert_eq!(s.delay(true, 20), Some(0));
    }
    #[test]
    fn restart_respects_recent_success_and_persisted_download_backoff() {
        let mut s = Schedule::default();
        s.checked(100, None, None);
        let s2 = Schedule::decode(&s.encode());
        for t in 100..1900 {
            assert_eq!(s2.delay(true, t), Some(1900 - t));
        }
        assert_eq!(s2.delay(true, 1900), Some(0));
        assert_eq!(s.delay(false, 110), None);
        let mut t = 110;
        let v = version("50000.0.0").unwrap();
        for retry in [60, 120, 240, 480, 960, 1800, 1800] {
            s.checked(t, Some("\"abc\"".into()), Some(v));
            s.failed(t);
            s = Schedule::decode(&s.encode());
            assert_eq!(s.delay(true, t + 10), Some(retry - 10));
            assert_eq!(s.delay(true, t + retry), Some(0));
            t += retry;
        }
        s.reset_retry();
        s.checked(t, None, None);
        assert_eq!(s.delay(true, t), Some(PERIOD));
        s.fail_for(t, 90000);
        assert_eq!(
            Schedule::decode(&s.encode()).delay(true, t + 300),
            Some(89700)
        );
        assert!(s.delay(true, t - 2).unwrap() >= 90000);
        assert!(s.rebase(100));
        assert_eq!(s.delay(true, 101), Some(89999));
    }
    #[test]
    fn backoff_keeps_last_success_and_recovers() {
        let mut s = Schedule::default();
        s.checked(50, None, None);
        let mut now = 1850;
        for delay in [60, 120, 240, 480, 960, 1800, 1800] {
            s.failed(now);
            s = Schedule::decode(&s.encode());
            assert_eq!(s.success, 50);
            assert_eq!(s.delay(true, now), Some(delay));
            now += delay;
            assert_eq!(s.delay(true, now), Some(0));
        }
        s.checked(now, None, None);
        assert_eq!(s.delay(true, now), Some(1800));
    }
    #[test]
    fn cache_is_bound_to_the_response_and_cannot_inject_headers() {
        let mut s = Schedule::default();
        for tag in ["\"test\"", "W/\"abc\""] {
            s.checked(10, Some(tag.into()), Some(version("50000.9.2").unwrap()));
            assert_eq!(Schedule::decode(&s.encode()), s);
        }
        for bad in ["*", "x", "\"a\"\r\nX: y", "\"x\",\"y\"", "W/\"é\"", "\""] {
            assert!(!valid_tag(bad));
        }
        let encoded = String::from_utf8(s.encode())
            .unwrap()
            .replace(CURRENT, "0.0.0");
        assert!(Schedule::decode(encoded.as_bytes()).etag.is_none());
    }
    #[test]
    fn automation_including_armed_or_held_never_auto_stops() {
        for mode in [
            Binding::Diablo,
            Binding::Poe,
            Binding::Manual("game.exe".into()),
            Binding::Everywhere,
            Binding::Unselected,
        ] {
            assert_eq!(
                permission(&mode, true, false, false, false),
                Permission::Wait
            );
            assert_eq!(
                permission(&mode, true, false, true, false),
                Permission::ConfirmStop
            );
            assert_eq!(
                permission(&mode, false, true, true, false),
                Permission::Wait
            );
        }
        assert_eq!(
            permission(&Binding::Everywhere, false, false, false, false),
            Permission::Watch
        );
        assert_eq!(
            permission(&Binding::Everywhere, false, false, false, true),
            Permission::Watch
        );
        assert_eq!(
            permission(&Binding::Everywhere, false, false, true, false),
            Permission::Direct
        );
    }
    #[test]
    fn server_cooldown_survives_restart_and_manual_failure() {
        let mut s = Schedule::default();
        s.fail_for(100, 3600);
        s = Schedule::decode(&s.encode());
        s.failed(105);
        assert_eq!(s.delay(false, 105), None);
        assert_eq!(s.delay(true, 3699), Some(1));
        assert_eq!(s.delay(true, 3700), Some(0));
        s.checked(3700, None, None);
        assert_eq!(s.delay(true, 3700), Some(PERIOD));
    }
    #[test]
    fn last_client_exit_restart_and_uncertainty_reset_grace() {
        for restart in [5000, 15000, 29000] {
            let mut g = Grace::default();
            assert_eq!(g.observe(0, true), Some(GRACE_MS));
            assert_eq!(g.observe(restart, false), None);
            assert_eq!(g.observe(restart + 1, true), Some(GRACE_MS));
            assert_eq!(g.observe(30000, true), Some(restart + 1));
        }
        for mode in [
            Binding::Diablo,
            Binding::Poe,
            Binding::Manual("game.exe".into()),
        ] {
            assert_eq!(
                permission(&mode, false, false, false, false),
                Permission::Watch
            );
            assert_eq!(
                permission(&mode, false, false, true, false),
                Permission::Direct
            );
        }
        let mut g = Grace::default();
        for t in [0, 1000, 50000] {
            assert_eq!(g.observe(t, false), None);
        }
        assert_eq!(g.observe(60000, true), Some(30000));
        assert_eq!(g.observe(89999, true), Some(1));
        assert_eq!(g.observe(90000, false), None);
        assert_eq!(g.observe(90100, true), Some(30000));
        assert_eq!(g.observe(120100, true), Some(0));
        assert_eq!(g.observe(120101, false), None);
    }
}

#[test]
fn grace_checks_reappearance_before_during_and_after_expiry() {
    for returned in [29_000, 30_000, 31_000] {
        let mut grace = Grace::default();
        assert_eq!(grace.observe(0, true), Some(GRACE_MS));
        assert_eq!(grace.observe(returned, false), None);
        let closed = returned + 1;
        assert_eq!(grace.observe(closed, true), Some(GRACE_MS));
        assert_eq!(grace.observe(closed + GRACE_MS - 1, true), Some(1));
        assert_eq!(grace.observe(closed + GRACE_MS, true), Some(0));
    }
}

#[test]
fn confirmed_clear_interval_is_invalidated_by_any_returning_client() {
    for mode in [Binding::Everywhere, Binding::Poe, Binding::Diablo] {
        assert_eq!(
            permission(&mode, false, false, false, false),
            Permission::Watch
        );
        assert_eq!(
            permission(&mode, true, false, false, false),
            Permission::Wait
        );
        assert_eq!(
            permission(&mode, false, true, true, false),
            Permission::Wait
        );
        for delta in [1000, 10000, 20000, 29000, 29900, 29999, 30000, 30001, 31000] {
            let mut g = Grace::default();
            assert_eq!(g.observe(0, false), None);
            assert_eq!(g.observe(1, false), None);
            assert_eq!(g.observe(2, true), Some(GRACE_MS));
            assert_eq!(
                g.observe(2 + delta, true),
                Some(GRACE_MS.saturating_sub(delta))
            );
            assert_eq!(g.observe(2 + delta, false), None);
            assert_eq!(g.observe(3 + delta, true), Some(GRACE_MS));
            assert_eq!(g.observe(3 + delta + GRACE_MS - 1, true), Some(1));
            assert_eq!(g.observe(3 + delta + GRACE_MS, true), Some(0));
        }
    }
}
