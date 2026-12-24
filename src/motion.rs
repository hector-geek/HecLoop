// Transitions are sampled by the UI timer. Neither the input thread nor the
// scheduler drives frames. Tests supply their own monotonic clock.
use crate::layout::Control::{self, *};
use std::time::{Duration, Instant};

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
#[derive(Clone, Copy)]
struct Fade {
    start: Instant,
    duration: Duration,
    from: f32,
    to: f32,
}
impl Fade {
    fn at(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.start).as_secs_f32()
            / self.duration.as_secs_f32())
        .min(1.);
        self.from + (self.to - self.from) * ease(t)
    }
    fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= self.duration
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Press(Control),
    Palette,
    Help,
    Details,
    Dialog,
    Run,
    TrayRow(usize),
    Hover(Control),
    Row(usize),
    Toggle(Control),
    Footer,
    Menu,
}
impl Part {
    pub fn control(self) -> Option<Control> {
        match self {
            Self::Hover(c) | Self::Press(c) | Self::Toggle(c) => Some(c),
            Self::Row(i) => Some(On(i)),
            _ => None,
        }
    }
}
pub fn row(c: Control) -> Option<usize> {
    match c {
        On(i) | Key(i) | Interval(i) | Hold(i) | Remove(i) => Some(i),
        _ => None,
    }
}
#[derive(Default)]
pub struct Motion {
    pub hint: Option<Control>,
    hide: Option<Instant>,
    fades: Vec<(Part, Fade)>,
    pub enabled: bool,
}
impl Motion {
    pub fn value(&self, part: Part, settled: bool, now: Instant) -> f32 {
        self.fades
            .iter()
            .find(|(key, _)| *key == part)
            .map_or(settled as u8 as f32, |(_, f)| f.at(now))
    }
    pub fn animate(&mut self, part: Part, on: bool, ms: u64, now: Instant) {
        if !self.enabled {
            return;
        }
        let to = on as u8 as f32;
        let mut fade = Fade {
            start: now,
            duration: Duration::from_millis(ms),
            from: 1. - to,
            to,
        };
        if let Some((_, current)) = self.fades.iter_mut().find(|(key, _)| *key == part) {
            if current.to != to {
                fade.from = current.at(now);
                *current = fade;
            }
        } else {
            self.fades.push((part, fade));
        }
    }
    pub fn point(&mut self, old: Option<Control>, next: Option<Control>, now: Instant) {
        if old != next {
            if let Some(c) = old {
                self.animate(Part::Hover(c), false, 90, now)
            }
            if let Some(c) = next {
                self.animate(Part::Hover(c), true, 90, now)
            }
            if old.and_then(row) != next.and_then(row) {
                if let Some(i) = old.and_then(row) {
                    self.animate(Part::Row(i), false, 90, now)
                }
                if let Some(i) = next.and_then(row) {
                    self.animate(Part::Row(i), true, 90, now)
                }
            }
        }
        if next.is_some() {
            self.hide = None;
            if self.hint.is_none()
                || self
                    .fades
                    .iter()
                    .any(|(k, f)| *k == Part::Footer && f.to == 0.)
            {
                self.animate(Part::Footer, true, 125, now)
            }
            self.hint = next;
        } else if self.hint.is_some() && old.is_some() {
            self.hide = Some(now + Duration::from_millis(180));
        }
    }
    pub fn delay(&self, now: Instant) -> Option<u32> {
        if !self.fades.is_empty() {
            Some(15)
        } else {
            self.hide
                .map(|when| when.saturating_duration_since(now).as_millis().max(1) as u32)
        }
    }
    pub fn tick(&mut self, now: Instant, mut damage: impl FnMut(Part)) {
        if let Some(due) = self.hide
            && now >= due
        {
            self.hide = None;
            if self.enabled {
                self.animate(Part::Footer, false, 125, due)
            } else {
                self.hint = None;
                damage(Part::Footer)
            }
        }
        self.fades.retain(|(key, fade)| {
            damage(*key);
            let done = fade.done(now);
            if done && *key == Part::Footer && fade.to == 0. {
                self.hint = None
            }
            !done
        });
    }
    pub fn clear_hint(&mut self) {
        self.hint = None;
        self.hide = None;
        self.fades.retain(|(k, _)| *k != Part::Footer);
    }
    pub fn reset(&mut self) {
        self.hint = None;
        self.hide = None;
        self.fades.clear()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gap_and_direction_change_keep_existing_opacity() {
        let mut s = Motion {
            enabled: true,
            ..Default::default()
        };
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        s.point(None, Some(Key(1)), t);
        s.point(Some(Key(1)), Some(Key(2)), at(70));
        s.point(Some(Key(2)), None, at(130));
        s.tick(at(300), |_| {});
        assert_eq!(s.value(Part::Footer, true, at(300)), 1.);
        s.point(None, Some(Info), at(301));
        assert_eq!(s.hint, Some(Info));
        s.point(Some(Info), None, at(401));
        s.tick(at(640), |_| {});
        let alpha = s.value(Part::Footer, true, at(640));
        assert!((0.2..0.8).contains(&alpha));
        s.point(None, Some(Manage), at(640));
        assert_eq!(alpha, s.value(Part::Footer, true, at(640)));
        s.point(Some(Manage), None, at(800));
        s.tick(at(1110), |_| {});
        assert_eq!(s.hint, None);
        assert_eq!(s.delay(at(1110)), None)
    }
    #[test]
    fn repeated_input_and_reversal_do_not_queue_frames() {
        let t = Instant::now();
        let mid = t + Duration::from_millis(90);
        for part in [
            Part::Palette,
            Part::Details,
            Part::Toggle(Lang(true)),
            Part::Run,
            Part::Press(Start),
            Part::TrayRow(1),
        ] {
            let mut s = Motion {
                enabled: true,
                ..Default::default()
            };
            s.animate(part, true, 180, t);
            s.animate(part, true, 180, mid);
            assert_eq!(s.value(part, true, mid), 0.5);
            s.animate(part, false, 180, mid);
            assert_eq!(s.value(part, false, mid), 0.5);
            let mut calls = 0;
            s.tick(mid + Duration::from_millis(200), |_| calls += 1);
            assert_eq!(calls, 1);
            assert_eq!(s.delay(mid), None);
            s.point(None, Some(Info), mid);
            s.clear_hint();
            assert_eq!(s.hint, None);
            s.reset();
            assert_eq!(s.delay(mid), None);
        }
    }
    #[test]
    fn no_animation_still_bridges_gaps() {
        let mut s = Motion::default();
        let now = Instant::now();
        s.point(None, Some(Setting(2)), now);
        assert!(s.delay(now).is_none());
        s.point(Some(Setting(2)), None, now);
        assert_eq!(s.delay(now), Some(180));
        s.tick(now + Duration::from_millis(180), |_| {});
        assert_eq!(s.hint, None);
        assert_eq!(s.delay(now), None)
    }
}
