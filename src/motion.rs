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
    Dialog,
    Run,
    TrayRow(usize),
    Hover(Control),
    Row(usize),
    Toggle(Control),
    Footer,
    Erase,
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
        self.hint = next;
    }
    pub fn delay(&self, _now: Instant) -> Option<u32> {
        (!self.fades.is_empty()).then_some(15)
    }
    pub fn tick(&mut self, now: Instant, mut damage: impl FnMut(Part)) {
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
        self.fades.retain(|(k, _)| *k != Part::Footer);
    }
    pub fn reset(&mut self) {
        self.hint = None;
        self.fades.clear()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn footer_follows_pointer_without_a_timer() {
        let t = Instant::now();
        let mut s = Motion {
            enabled: true,
            ..Default::default()
        };
        s.point(None, Some(Info), t);
        assert_eq!(s.hint, Some(Info));
        s.point(Some(Info), Some(Manage), t);
        assert_eq!(s.hint, Some(Manage));
        s.point(Some(Manage), None, t);
        assert_eq!(s.hint, None);
        s.tick(t + Duration::from_millis(125), |_| {});
        assert_eq!(s.delay(t), None)
    }
    #[test]
    fn repeated_input_and_reversal_do_not_queue_frames() {
        let t = Instant::now();
        let mid = t + Duration::from_millis(90);
        for part in [
            Part::Palette,
            Part::Help,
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
    fn reduced_motion_clears_hint_on_leave() {
        let mut s = Motion::default();
        let now = Instant::now();
        s.point(None, Some(Setting(2)), now);
        assert!(s.delay(now).is_none());
        s.point(Some(Setting(2)), None, now);
        assert_eq!(s.delay(now), None);
        assert_eq!(s.hint, None);
        s.tick(now + Duration::from_millis(180), |_| {});
        assert_eq!(s.hint, None);
        assert_eq!(s.delay(now), None)
    }
}
