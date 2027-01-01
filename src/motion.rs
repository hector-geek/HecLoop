// Transitions are sampled by the UI timer. Neither the input thread nor the
// scheduler drives frames. Tests supply their own monotonic clock.
use crate::layout::Control::{self, *};
use std::borrow::Cow;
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

// Only visibility has deadlines. Text and geometry are one current snapshot.
#[derive(Default)]
pub struct HoverHint<T> {
    content: Option<T>,
    show_at: Option<Instant>,
    hide_at: Option<Instant>,
    panel: Option<Fade>,
}

#[derive(Default)]
pub struct HintUpdate {
    pub repaint: bool,
    pub reschedule: bool,
}

pub const HINT_SHOW_MS: u32 = 50;
pub const HINT_FADE_IN_MS: u32 = 100;
pub const HINT_HIDE_MS: u32 = 150;
pub const HINT_FADE_OUT_MS: u32 = 100;
impl<T: PartialEq> HoverHint<T> {
    pub fn active(&self) -> bool {
        self.content.is_some()
    }
    pub fn shown(&self) -> Option<&T> {
        self.content.as_ref().filter(|_| self.show_at.is_none())
    }
    pub fn first_show(&self) -> Option<Instant> {
        self.show_at
    }
    pub fn level(&self, now: Instant) -> f32 {
        self.panel
            .map_or(self.shown().is_some() as u8 as f32, |f| f.at(now))
    }
    fn fading_out(&self) -> bool {
        self.panel.is_some_and(|f| f.to == 0.)
    }
    pub fn target(&mut self, value: Option<T>, now: Instant, animate: bool) -> HintUpdate {
        self.target_on_surface(value, now, animate, None, None)
    }
    // A separate tray detail can hand its current opacity to the menu.
    pub fn target_on_surface(
        &mut self,
        value: Option<T>,
        now: Instant,
        animate: bool,
        detail_alpha: Option<f32>,
        first_show: Option<Instant>,
    ) -> HintUpdate {
        let mut update = HintUpdate::default();
        let Some(value) = value else {
            if self.show_at.take().is_some() {
                self.content = None;
                update.reschedule = true;
            } else if self.active() && self.hide_at.is_none() && !self.fading_out() {
                self.hide_at = Some(now + Duration::from_millis(HINT_HIDE_MS.into()));
                update.reschedule = true;
            }
            return update;
        };

        let reversing = self.fading_out();
        let restore = if reversing {
            Some(self.level(now))
        } else {
            detail_alpha
        };
        update.reschedule = self.hide_at.take().is_some();
        if let Some(from) = restore {
            self.show_at = None;
            self.panel = (animate && from < 1.).then_some(Fade {
                start: now,
                duration: Duration::from_millis(HINT_FADE_IN_MS.into()),
                from,
                to: 1.,
            });
            update.reschedule |= reversing || self.panel.is_some();
            update.repaint = true;
        } else if !self.active() {
            self.show_at = Some(
                first_show.unwrap_or_else(|| now + Duration::from_millis(HINT_SHOW_MS.into())),
            );
            update.reschedule = true;
        }
        // A change during the initial wait or fade keeps the original clock.
        if self.content.as_ref() != Some(&value) {
            self.content = Some(value);
            update.repaint = self.show_at.is_none();
        }
        update
    }
    pub fn due(&self, now: Instant) -> bool {
        self.show_at.or(self.hide_at).is_some_and(|at| now >= at)
    }
    // Sample the scheduled start even if Windows delivered the timer late.
    pub fn tick(&mut self, now: Instant, animate: bool) -> bool {
        let damage = self.panel.is_some() || self.due(now);
        if self.due(now) {
            if let Some(start) = self.show_at.take() {
                self.panel = animate.then_some(Fade {
                    start,
                    duration: Duration::from_millis(HINT_FADE_IN_MS.into()),
                    from: 0.,
                    to: 1.,
                });
            } else if let Some(start) = self.hide_at.take() {
                self.panel = animate.then_some(Fade {
                    start,
                    duration: Duration::from_millis(HINT_FADE_OUT_MS.into()),
                    from: self.level(start),
                    to: 0.,
                });
                if !animate {
                    self.content = None;
                }
            }
        }
        if self.panel.is_some_and(|f| !animate || f.done(now)) {
            if self.fading_out() {
                self.content = None;
            }
            self.panel = None;
        }
        damage
    }
    pub fn delay(&self, now: Instant) -> Option<u32> {
        let deadline = self.show_at.or(self.hide_at).map(|at| {
            at.saturating_duration_since(now)
                .as_nanos()
                .div_ceil(1_000_000)
                .max(1) as u32
        });
        if self.panel.is_some() {
            Some(deadline.unwrap_or(15).min(15))
        } else {
            deadline
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum CardPart {
    CheckHover,
    CheckMuted,
    Busy,
    AutoHover,
    AutoPress,
    Switch,
    Label,
    Status,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    HelpCard(CardPart),
    Press(Control),
    Palette,
    Help,
    HelpPage(usize),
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
    pub hint: HoverHint<Cow<'static, str>>,
    fades: Vec<(Part, Fade)>,
    pub enabled: bool,
}
impl Motion {
    pub fn rows_only(&self) -> bool {
        self.fades.iter().all(|(part, _)| {
            part.control()
                .is_some_and(|c| matches!(c, Add | Subtract) || row(c).is_some())
        })
    }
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
    // A replacement caption samples its outgoing ink before starting a new fade.
    pub fn replace_caption(&mut self, part: CardPart, now: Instant) {
        let key = Part::HelpCard(part);
        self.fades.retain(|(k, _)| *k != key);
        self.animate(key, true, 150, now);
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
    }
    pub fn delay(&self, now: Instant) -> Option<u32> {
        let delay = self.hint.delay(now);
        if self.fades.is_empty() {
            delay
        } else {
            Some(delay.unwrap_or(15).min(15))
        }
    }
    pub fn tick(&mut self, now: Instant, mut damage: impl FnMut(Part)) {
        if self.hint.tick(now, self.enabled) {
            damage(Part::Footer);
        }
        self.fades.retain(|(key, fade)| {
            damage(*key);
            !fade.done(now)
        });
    }
    pub fn clear_hint(&mut self) {
        self.hint = HoverHint::default();
    }
    pub fn reset(&mut self) {
        self.clear_hint();
        self.fades.clear()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_hover_updates_the_visible_snapshot_without_a_clock() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut hint = HoverHint::default();
        assert!(hint.target(Some("A"), start, true).reschedule);
        assert_eq!(hint.delay(start), Some(50));
        let changed = hint.target(Some("B"), at(35), true);
        assert!(!changed.repaint && !changed.reschedule);
        assert_eq!(hint.delay(at(35)), Some(15));
        assert!(!hint.tick(at(49), true));
        assert!(hint.shown().is_none());
        assert!(hint.tick(at(50), true));
        assert_eq!(hint.shown(), Some(&"B"));
        assert_eq!(hint.level(at(100)), 0.5);
        hint.tick(at(150), true);
        for (ms, text) in [
            (160, "A"),
            (170, "B"),
            (180, "A"),
            (181, "B"),
            (182, "C"),
            (183, "D"),
        ] {
            let change = hint.target(Some(text), at(ms), true);
            assert!(change.repaint && !change.reschedule);
            assert_eq!(hint.shown(), Some(&text));
            assert_eq!(hint.level(at(ms)), 1.);
            assert_eq!(hint.delay(at(ms)), None);
        }
        assert!(!hint.tick(at(250), true));
        assert_eq!(hint.shown(), Some(&"D"));
        let same = hint.target(Some("D"), at(260), true);
        assert!(!same.repaint && !same.reschedule);
        let gap = hint.target(None, at(300), true);
        assert!(!gap.repaint && gap.reschedule);
        assert!(!hint.target(None, at(380), true).reschedule);
        assert_eq!(hint.delay(at(380)), Some(70));
        let back = hint.target(Some("D"), at(400), true);
        assert!(!back.repaint && back.reschedule);
        assert_eq!(hint.level(at(400)), 1.);
        assert!(!hint.tick(at(450), true));
        assert_eq!(hint.delay(at(450)), None);
    }

    #[test]
    fn a_switch_during_show_and_a_reversed_hide_preserve_panel_opacity() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut hint = HoverHint::default();
        hint.target(Some("A"), start, true);
        hint.tick(at(50), true);
        let before = hint.level(at(65));
        assert!(hint.target(Some("B"), at(65), true).repaint);
        assert_eq!(hint.shown(), Some(&"B"));
        assert_eq!(hint.level(at(65)), before);
        hint.tick(at(125), true);
        assert_eq!(hint.shown(), Some(&"B"));
        assert_eq!(hint.level(at(125)), ease(0.75));
        hint.tick(at(150), true);
        assert_eq!(hint.level(at(150)), 1.);
        hint.target(None, at(170), true);
        assert!(!hint.tick(at(319), true));
        assert_eq!(hint.level(at(319)), 1.);
        hint.tick(at(320), true);
        let sampled = hint.level(at(370));
        assert_eq!(sampled, 0.5);
        assert!(hint.target(Some("C"), at(370), true).repaint);
        assert_eq!(hint.shown(), Some(&"C"));
        assert_eq!(hint.level(at(370)), sampled);
        hint.tick(at(420), true);
        assert_eq!(hint.shown(), Some(&"C"));
        assert!(hint.level(at(420)) > sampled);
        hint.tick(at(430), true);
        assert_eq!(hint.shown(), Some(&"C"));
        hint.tick(at(470), true);
        assert_eq!(hint.level(at(470)), 1.);
        hint.target(None, at(500), true);
        hint.tick(at(650), true);
        assert_eq!(hint.level(at(700)), 0.5);
        hint.tick(at(750), true);
        assert_eq!(hint.shown(), None);
        assert_eq!(hint.delay(at(750)), None);
    }

    #[test]
    fn late_timer_samples_the_original_deadline() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut hint = HoverHint::default();
        hint.target(Some("A"), start, true);
        hint.tick(at(100), true);
        assert_eq!(hint.level(at(100)), 0.5);
        hint.tick(at(150), true);
        assert_eq!(hint.delay(at(150)), None);
        hint.target(None, at(200), true);
        hint.tick(at(400), true);
        assert_eq!(hint.level(at(400)), 0.5);
        hint.tick(at(460), true);
        assert!(!hint.active());
    }
    #[test]
    fn hover_frames_do_not_repaint_unchanged_footer_content() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut motion = Motion {
            enabled: true,
            ..Default::default()
        };
        motion.hint.target(Some("Key".into()), start, true);
        motion.tick(at(50), |_| {});
        motion.tick(at(150), |_| {});
        motion.point(Some(Key(0)), Some(Key(1)), at(200));
        let same = motion.hint.target(Some("Key".into()), at(200), true);
        assert!(!same.repaint && !same.reschedule);
        let mut rows = 0;
        for ms in (200..=305).step_by(15) {
            motion.tick(at(ms), |part| {
                assert!(!matches!(part, Part::Footer));
                if matches!(part, Part::Row(_)) {
                    rows += 1;
                }
            });
            assert_eq!(motion.hint.level(at(ms)), 1.);
        }
        assert!(rows > 0);
        assert_eq!(motion.delay(at(305)), None);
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
            assert!(s.hint.shown().is_none());
            s.reset();
            assert_eq!(s.delay(mid), None);
        }
    }
    #[test]
    fn reduced_motion_keeps_deadlines_and_cancels_stale_events() {
        let mut s = Motion::default();
        let start = Instant::now();
        let at = |n| start + Duration::from_millis(n);
        s.hint.target(Some("one".into()), start, false);
        assert_eq!(s.delay(start), Some(50));
        s.hint.target(None, at(42), false);
        s.tick(at(50), |_| panic!("stale show"));
        s.hint.target(Some("two".into()), at(200), false);
        assert!(!s.hint.target(Some("two".into()), at(240), false).reschedule);
        s.tick(at(250), |p| assert!(matches!(p, Part::Footer)));
        assert_eq!(s.hint.shown().unwrap(), "two");
        assert_eq!(s.hint.level(at(250)), 1.);
        s.hint.target(None, at(370), false);
        let back = s.hint.target(Some("three".into()), at(510), false);
        assert!(back.repaint && back.reschedule);
        assert_eq!(s.hint.shown().unwrap(), "three");
        assert_eq!(s.delay(at(510)), None);
        s.tick(at(520), |_| panic!("stale hide"));
        s.hint.target(None, at(620), false);
        s.tick(at(770), |_| {});
        assert!(s.hint.shown().is_none());
        s.hint.target(Some("stale".into()), at(830), false);
        s.clear_hint();
        s.tick(at(1000), |_| panic!("priority override"));
        assert_eq!(s.delay(at(1000)), None);
    }
}

#[test]
fn modal_reverses_from_its_current_opacity() {
    let mut motion = Motion {
        enabled: true,
        ..Default::default()
    };
    let start = Instant::now();
    motion.animate(Part::Help, true, 140, start);
    let mid = start + Duration::from_millis(72);
    let a = motion.value(Part::Help, true, mid);
    assert!(a > 0. && a < 1.);
    motion.animate(Part::Help, false, 140, mid);
    assert_eq!(motion.value(Part::Help, false, mid), a);
    assert_eq!(
        motion.value(Part::Help, false, mid + Duration::from_millis(140)),
        0.
    );
    motion.reset();
    motion.enabled = false;
    motion.animate(Part::Help, true, 140, start);
    assert_eq!(motion.value(Part::Help, true, start), 1.);
    assert_eq!(motion.delay(start), None);
}
