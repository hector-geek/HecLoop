use hecloop::{engine::*, keys::*, profiles::*, scheduler::*};
#[test]
fn indices_and_migration() {
    let p = Profile::new("Проверка 🦀");
    assert_eq!(
        p.rows.map(|r| KEYS[r.key].0),
        [
            "1", "2", "3", "4", "5", "6", "Q", "Space", "LButton", "RButton"
        ]
    );
    assert_eq!(HOT[p.hot], ("MButton", 4));
    assert!(p.rows.iter().all(|r| !r.on));
    for k in 0..KEYS.len() {
        for ms in [
            1, 2, 5, 9, 10, 16, 33, 50, 100, 234, 500, 1000, 5000, 600000,
        ] {
            let mut q = p.clone();
            q.rows[9].key = k;
            q.rows[9].ms = ms;
            q.hot = k % 109;
            q.target = Binding::Diablo;
            assert_eq!(Profile::from_legacy(&q.legacy()), Some(q.clone()));
            assert_eq!(Profile::import(&q.export()), Some(q));
        }
    }
}
#[test]
fn invalid_binary() {
    let mut b = Config::default().encode();
    for n in 0..b.len() {
        assert!(Config::decode(&b[..n]).is_none());
        b[n] ^= 1;
        assert!(Config::decode(&b).is_none());
        b[n] ^= 1;
    }
    let p = Profile::new("x");
    for k in [4, 44, 84, 124, 164, 168, 250] {
        let mut b = p.legacy();
        b[k..k + 4].fill(255);
        if k >= 168 {
            b[k..k + 2].copy_from_slice(&0xd800u16.to_le_bytes());
        }
        assert!(Profile::from_legacy(&b).is_none());
    }
}
#[test]
fn profile_management() {
    let mut c = Config::default();
    c.edit().rows[0].ms = 10;
    let mut p = c.active().clone();
    p.name = "Copy".into();
    p.target = Binding::Manual("Test.exe".into());
    c.put(p.clone(), false).unwrap();
    c.edit().rows[0].ms = 55;
    assert_eq!(c.put(Profile::new("copy"), false), Err(Issue::Duplicate));
    assert_eq!(Config::decode(&c.encode()).unwrap(), c);
    p.name = "New".into();
    c.put(p, true).unwrap();
    c.delete();
    assert_eq!(c.active().rows[0].ms, 10);
    for i in 1..24 {
        c.put(Profile::new(&i.to_string()), false).unwrap();
    }
    assert_eq!(c.put(Profile::new("24"), false), Err(Issue::Full));
    assert_eq!(Config::decode(&c.encode()), Some(c));
}
#[test]
fn conflicts() {
    let mut p = Profile::new("abc");
    p.target = Binding::Everywhere;
    assert_eq!(p.check(), Err(Issue::Empty));
    p.rows[0].on = true;
    p.rows[1] = p.rows[0];
    assert!(p.check().is_ok());
    p.rows[1].hold = true;
    assert_eq!(p.check(), Err(Issue::Duplicate));
    p.rows[1].key = 116;
    assert_eq!(p.check(), Err(Issue::Wheel));
    p.rows[1].key = 113;
    assert_eq!(p.check(), Err(Issue::Conflict));
}
#[test]
fn deadlines() {
    for hz in [32768, 3579545, 10000000, 24000001, 100000000] {
        for ms in 1..=14 {
            let mut c = Clock::new(0, hz, ms);
            for k in 1..=10000 {
                assert_eq!(c.due, (hz * k * ms as i64 + 999) / 1000);
                c.advance(c.due);
            }
            let day = hz * 86400;
            c.advance(day);
            assert!(c.due > day && c.due - day <= (hz * ms as i64 + 999) / 1000);
        }
    }
    assert_eq!(relative(0, 1000), -1);
    assert_eq!(relative(1, 1000), -10000);
}
#[derive(Default)]
struct Mock {
    t: i64,
    focus: bool,
    mouse: bool,
    fail: bool,
    sent: Vec<(usize, Kind)>,
}
impl Sink for Mock {
    fn eligible(&mut self, m: bool) -> bool {
        self.focus && (!m || self.mouse)
    }
    fn now(&self) -> i64 {
        self.t
    }
    fn send(&mut self, k: usize, kind: Kind) -> u32 {
        self.sent.push((k, kind));
        match kind {
            Kind::Pair if !self.fail => 2,
            Kind::Up if self.fail => 0,
            _ => 1,
        }
    }
}
#[test]
fn partial_and_stop() {
    for i in (0..KEYS.len()).filter(|i| !is_wheel(*i)) {
        let mut s = Mock {
            focus: true,
            mouse: true,
            fail: true,
            ..Mock::default()
        };
        let mut e = Engine::default();
        let mut p = Profile::new("a");
        p.rows[0].on = true;
        p.rows[0].key = i;
        e.start(p.rows, 1000, 0);
        s.t = 100;
        e.tick(&mut s, 1000);
        assert!(!e.clean());
        e.enabled = false;
        assert!(!e.release(&mut s));
        s.fail = false;
        assert!(e.release(&mut s));
        assert_eq!(s.sent.last(), Some(&(i, Kind::Up)));
    }
}
#[test]
fn run_pause_repeat() {
    let mut s = Mock {
        focus: true,
        mouse: true,
        ..Mock::default()
    };
    let mut p = Profile::new("a");
    for r in &mut p.rows {
        r.on = true;
        r.ms = 1;
    }
    p.rows[1].hold = true;
    let mut e = Engine::default();
    for _ in 0..10000 {
        s.sent.clear();
        e.start(p.rows, 1000, 0);
        s.t = 1;
        e.tick(&mut s, 1000);
        assert_eq!(s.sent.len(), 10);
        s.focus = false;
        assert_eq!(e.tick(&mut s, 1000), (false, None));
        assert!(e.clean());
        s.focus = true;
        s.mouse = false;
        s.t = 60000;
        e.tick(&mut s, 1000);
        assert_eq!(s.sent.len(), 19);
        s.mouse = true;
        e.enabled = false;
        assert!(e.release(&mut s));
    }
}
#[test]
fn dpi_layout() {
    use hecloop::layout::*;
    for dpi in [96, 120, 144, 168, 192] {
        for (w, h) in [
            (1280, 720),
            (1366, 768),
            (1920, 1080),
            (1920, 1200),
            (2560, 1440),
            (2560, 1600),
            (3840, 2160),
            (644, 455),
            (1080, 754),
        ] {
            let l = Layout::new(w, h, dpi as u32);
            let mut seen = Vec::new();
            for (c, d) in &l.items {
                let r = d.scaled(l.scale);
                assert!(
                    r.x >= 0 && r.y >= 0 && r.x + r.w <= w + 1 && r.y + r.h <= h + 1,
                    "{c:?}"
                );
                assert!(seen.iter().all(|other| !r.overlaps(*other)), "{c:?}");
                seen.push(r);
            }
        }
        for w in (644..=1744).step_by(50) {
            for h in (455..=1055).step_by(50) {
                let l = Layout::new(w * dpi / 96, h * dpi / 96, dpi as u32);
                assert_eq!(l.items.len(), 60);
                let ru = l.at(Control::Lang(false));
                let en = l.at(Control::Lang(true));
                assert_eq!(ru.x + ru.w, en.x);
                assert_eq!(ru.w, en.w);
                let light = l.at(Control::Theme(false));
                let dark = l.at(Control::Theme(true));
                assert!(l.at(Control::Manage).x + 48 <= light.x);
                assert_eq!(
                    (light.w, light.h, dark.x, dark.x + dark.w + 8),
                    (ru.w, ru.h, light.x + ru.w, ru.x)
                );
                assert_eq!(l.at(Control::Process).w, l.at(Control::Hot).w);
                for i in 0..7 {
                    assert!(l.at(Control::Setting(i)).h >= 34);
                }
                for (i, (c, d)) in l.items.iter().enumerate() {
                    assert!(d.x >= 0 && d.y >= 0 && d.x + d.w <= l.w && d.y + d.h <= l.h);
                    assert_eq!(l.hit(d.x + d.w / 2, d.y + d.h / 2), Some(*c));
                    for (e, r) in &l.items[..i] {
                        assert!(!d.overlaps(*r), "{c:?} {e:?} {d:?} {r:?}");
                    }
                }
            }
        }
    }
}
#[test]
fn ten_rows_and_lost_focus_between_events() {
    struct Switch {
        calls: u32,
    }
    impl Sink for Switch {
        fn now(&self) -> i64 {
            2000
        }
        fn eligible(&mut self, _: bool) -> bool {
            self.calls == 0
        }
        fn send(&mut self, _: usize, _: Kind) -> u32 {
            self.calls += 1;
            2
        }
    }
    let mut p = Profile::new("test");
    for r in &mut p.rows {
        r.on = true;
    }
    let mut e = Engine::default();
    e.start(p.rows, 1000, 0);
    let mut sink = Switch { calls: 0 };
    assert_eq!(e.tick(&mut sink, 1000), (false, None));
    assert_eq!(sink.calls, 1);
}
#[test]
fn held_button_fails_to_release() {
    let mut p = Profile::new("test");
    p.rows[8].on = true;
    p.rows[8].hold = true;
    let mut e = Engine::default();
    e.start(p.rows, 1000, 0);
    let mut s = Mock {
        focus: true,
        mouse: true,
        ..Mock::default()
    };
    e.tick(&mut s, 1000);
    s.mouse = false;
    s.fail = true;
    e.tick(&mut s, 1000);
    assert!(!e.clean());
    e.enabled = false;
    s.fail = false;
    assert_eq!(e.tick(&mut s, 1000), (false, None));
    assert!(e.clean());
}

#[test]
fn tray_work_areas_mixed_dpi() {
    use hecloop::layout::*;
    for (x, y, w, h) in [
        (0, 0, 1920, 1080),
        (-1920, 170, 1920, 1080),
        (1920, -200, 3840, 2160),
        (0, -768, 1366, 768),
        (-800, -600, 800, 600),
    ] {
        for dpi in [96, 120, 144, 168, 192] {
            for (left, top, right, bottom) in [
                (0, 0, 0, 48),
                (0, 60, 0, 0),
                (60, 0, 0, 0),
                (0, 0, 64, 0),
                (0, 0, 0, 0),
            ] {
                let work = rect(x + left, y + top, w - left - right, h - top - bottom);
                for px in [x, x + w / 2, x + w - 1] {
                    for py in [y, y + h / 2, y + h - 1] {
                        let (menu, s) = place_menu(work, (px, py), dpi);
                        assert!(menu.w > 0 && menu.h > 0);
                        assert!(work.has(menu.x, menu.y));
                        assert!(work.has(menu.x + menu.w - 1, menu.y + menu.h - 1));
                        assert!(s <= dpi as f32 / 96.);
                        assert_eq!(
                            (menu.w, menu.h),
                            (
                                (MENU_WIDTH as f32 * s).round() as i32,
                                (MENU_HEIGHT as f32 * s).round() as i32
                            )
                        );
                    }
                }
            }
        }
    }
}
#[test]
fn help_fits_both_columns_and_footer() {
    use hecloop::layout::*;
    for dpi in [96, 120, 144, 168, 192] {
        for (w, h) in [
            (644, 455),
            (960, 700),
            (1080, 754),
            (1366, 720),
            (1920, 1048),
            (3840, 2112),
        ] {
            let layout = Layout::new(w, h, dpi);
            let d = layout.help().inset(-6).scaled(layout.scale);
            assert!(d.x >= 0 && d.y >= 0 && d.x + d.w <= w && d.y + d.h <= h);
            let f = layout.footer().scaled(layout.scale);
            assert!(!d.overlaps(f) && f.y + f.h <= h);
            let [a, b] = layout
                .help_buttons()
                .map(|r| r.inset(-3).scaled(layout.scale));
            assert!(!a.overlaps(b));
            for r in [a, b] {
                assert!(d.has(r.x, r.y) && d.has(r.x + r.w - 1, r.y + r.h - 1));
            }
        }
    }
}

#[test]
fn resume_has_a_full_period_and_never_replays_missed_ticks() {
    for index in [0, 111, 116] {
        let mut p = Profile::new("demo");
        p.rows[0].key = index;
        p.rows[0].on = true;
        p.rows[0].ms = 234;
        let mut e = Engine::default();
        let mut s = Mock {
            focus: true,
            mouse: true,
            ..Mock::default()
        };
        e.start(p.rows, 1000, 0);
        s.t = 234;
        e.tick(&mut s, 1000);
        s.t = 280;
        s.focus = index >= 111;
        s.mouse = false;
        e.tick(&mut s, 1000);
        s.t = 234 * 100 - 1;
        s.focus = true;
        s.mouse = true;
        e.tick(&mut s, 1000);
        assert_eq!(s.sent.len(), 2);
        for _ in 0..233 {
            s.t += 1;
            e.tick(&mut s, 1000);
        }
        assert_eq!(s.sent.len(), 2);
        s.t += 1;
        e.tick(&mut s, 1000);
        assert_eq!(s.sent.len(), 3);
    }
}

#[test]
fn binding_matrix() {
    use Binding::*;
    let modes = [
        Everywhere,
        Poe,
        Diablo,
        Manual("App.exe".into()),
        Unselected,
    ];
    let mut initial = Config::default();
    assert_eq!(initial.active().name, "General");
    assert_eq!(initial.active().target, Unselected);
    initial.top = true;
    initial.edit().rows[0].on = true;
    for source in &modes {
        for dest in &modes {
            let mut cfg = initial.clone();
            cfg.edit().target = source.clone();
            let target = &mut cfg.edit().target;
            if let Some(i) = Binding::SWITCHES.iter().position(|m| m == dest) {
                target.toggle(i);
            } else {
                *target = dest.clone();
            }
            let want = if source == dest && Binding::SWITCHES.contains(dest) {
                Unselected
            } else {
                dest.clone()
            };
            let mut expected = initial.clone();
            expected.edit().target = want.clone();
            assert_eq!(cfg, expected);
            assert_eq!(
                cfg.active().check(),
                if want == Unselected {
                    Err(Issue::NoTarget)
                } else {
                    Ok(())
                }
            );
            let mut copy = Profile::import(&cfg.active().export()).unwrap();
            copy.name = "Diablo".into();
            cfg.put(copy, false).unwrap();
            assert_eq!(cfg.active().target, want);
            cfg.put(Profile::new("Blank"), false).unwrap();
            assert_eq!(cfg.active().target, Unselected);
            let mut saved = Config::decode(&cfg.encode()).unwrap();
            assert_eq!(saved, cfg);
            for index in [0, 1] {
                saved.current = index;
                assert_eq!(saved.active().target, want);
            }
        }
    }
}

#[test]
fn direct_switch_between_two_eligible_windows() {
    let mut p = Profile::new("Scope");
    p.rows[0].on = true;
    p.rows[1].on = true;
    p.rows[1].hold = true;
    let mut e = Engine::default();
    let mut sink = Mock {
        focus: true,
        ..Mock::default()
    };
    e.start(p.rows, 1000, 0);
    e.tick(&mut sink, 1000);
    assert_eq!(sink.sent, [(2, Kind::Down)]);
    sink.t = 999;
    e.pause();
    assert!(e.release(&mut sink));
    let (active, next) = e.tick(&mut sink, 1000);
    assert!(active);
    assert_eq!(next, Some(1099));
    assert_eq!(
        sink.sent,
        [
            (2, Kind::Down),
            (2, Kind::Up),
            (1, Kind::Pair),
            (2, Kind::Down)
        ]
    );
    e.enabled = false;
    assert!(e.release(&mut sink));
    sink.t = 3500;
    e.tick(&mut sink, 1000);
    assert_eq!(sink.sent.len(), 5);
    assert_eq!(sink.sent[4], (2, Kind::Up));
}
#[test]
fn deleting_slot_zero_keeps_the_remaining_profiles_and_modes() {
    let mut c = Config::default();
    assert!(!c.can_delete());
    c.delete();
    assert_eq!(c, Config::default());
    let mut first = Profile::new("Два");
    first.target = Binding::Poe;
    first.rows[0].ms = 317;
    c.put(first.clone(), false).unwrap();
    c.put(Profile::new("Third"), false).unwrap();
    c.current = 0;
    c.delete();
    assert_eq!(c.active(), &first);
    assert_eq!(Config::decode(&c.encode()), Some(c.clone()));
    c.delete();
    assert_eq!(c.active().name, "Third");
    assert!(!c.can_delete());
    assert_eq!(Config::decode(&c.encode()), Some(c));
}

#[test]
fn f1_keyboard_action_and_activation_keep_legacy_ids() {
    assert_eq!(KEYS[36], ("F2", 113));
    assert_eq!(KEYS[117].0, "WheelDown");
    assert_eq!(KEYS[F1_ACTION], ("F1", 112));
    assert_eq!(HOT[0], KEYS[F1_ACTION]);
    assert!(!is_mouse(F1_ACTION) && !is_wheel(F1_ACTION));
    let mut p = Profile::new("F1");
    p.target = Binding::Everywhere;
    p.rows[0] = Row {
        key: F1_ACTION,
        ms: 9,
        on: true,
        hold: true,
    };
    assert_eq!(p.check(), Ok(()));
    assert_eq!(Profile::import(&p.export()), Some(p.clone()));
    p.hot = 0;
    assert_eq!(p.check(), Err(Issue::Conflict));
    p.rows[0].key = 1;
    assert_eq!(p.check(), Ok(()));
}

#[test]
fn patch_upgrade_discards_only_the_previous_clients_offer() {
    use hecloop::update::{CURRENT, latest, version};
    use hecloop::update_policy::Schedule;
    let installed = version("3.2.3").unwrap();
    assert!(version("3.2.2").unwrap() < installed);
    assert!(version(CURRENT).unwrap() >= installed);
    let old =
        br#"{"client":"3.2.2","success":100000,"count":0,"offer":"3.2.3","etag":"\"stable\""}"#;
    let schedule = Schedule::decode(old);
    assert_eq!(schedule.offer, None);
    assert_eq!(schedule.etag, None);
    assert_eq!(schedule.delay(true, 101799), Some(1));
    assert_eq!(schedule.delay(true, 101800), Some(0));
    assert_eq!(schedule.delay(false, 101800), None);
    for tag in ["v3.2.2", "v3.2.3"] {
        let response = serde_json::json!({"draft":false,"prerelease":false,"published_at":"2026-01-01","tag_name":tag});
        assert_eq!(latest(response.to_string().as_bytes()), Ok(None));
    }
}

#[test]
fn hold_deadline_covers_missed_focus_and_does_not_delay_repeats() {
    let mut p = Profile::new("Hold");
    p.rows[0].on = true;
    p.rows[0].hold = true;
    let mut e = Engine::default();
    let mut s = Mock {
        focus: true,
        ..Default::default()
    };
    e.start(p.rows, 1000, 0);
    assert_eq!(e.tick(&mut s, 1000), (true, Some(200)));
    s.focus = false;
    s.t = 200;
    assert_eq!(e.tick(&mut s, 1000), (false, None));
    assert!(e.clean());
    assert_eq!(s.sent, [(1, Kind::Down), (1, Kind::Up)]);
    p.rows[1].on = true;
    p.rows[1].ms = 5;
    s.focus = true;
    e.start(p.rows, 1000, 200);
    assert_eq!(e.tick(&mut s, 1000).1, Some(205));
    s.focus = false;
    s.fail = true;
    for _ in 0..3 {
        e.tick(&mut s, 1000);
    }
    assert!(e.release_error());
    let old = s.sent.len();
    s.focus = true;
    e.tick(&mut s, 1000);
    assert_eq!(&s.sent[old..], &[(1, Kind::Up)]);
    s.fail = false;
    e.tick(&mut s, 1000);
    assert!(!e.release_error());
    assert_eq!(s.sent[old + 1..], [(1, Kind::Up), (1, Kind::Down)]);
}

#[test]
fn input_refusals_require_a_streak_and_clear_on_success() {
    struct Denied(i64, bool);
    impl Sink for Denied {
        fn eligible(&mut self, _: bool) -> bool {
            true
        }
        fn send(&mut self, _: usize, _: Kind) -> u32 {
            if self.1 { 0 } else { 2 }
        }
        fn now(&self) -> i64 {
            self.0
        }
    }
    let mut p = Profile::new("Input");
    p.rows[0].on = true;
    let mut e = Engine::default();
    e.start(p.rows, 1000, 0);
    let mut s = Denied(0, true);
    for i in 1..=4 {
        s.0 = i * 100;
        s.1 = i != 4;
        e.tick(&mut s, 1000);
        assert_eq!(e.blocked(), i == 3);
        s.0 += 1;
        e.tick(&mut s, 1000);
        assert_eq!(e.blocked(), i == 3);
    }
}

#[test]
fn delete_each_slot_preserves_surviving_selections() {
    let mut base = Config::default();
    assert_eq!(base.active().check(), Err(Issue::NoTarget));
    for i in 1..SLOTS {
        base.put(Profile::new(&i.to_string()), false).unwrap();
    }
    for p in base.profiles.iter_mut().flatten() {
        p.target = Binding::Manual("same.exe".into());
    }
    for slot in 0..SLOTS {
        let mut c = base.clone();
        c.current = slot;
        let mut pins = std::array::from_fn::<_, SLOTS, _>(Some);
        let mut next = c.clone();
        next.delete();
        c.transfer_selections(&next, &mut pins);
        assert_eq!(pins[0], Some(usize::from(slot == 0)));
        assert_eq!(pins[slot.max(1)], None);
        assert_eq!(Config::decode(&next.encode()), Some(next));
    }
}

// Freeze names and Windows VK codes in the exact order used by 3.2.4.
// Include a terminator per name so adjacent names cannot be ambiguous.
#[test]
fn assignment_tables_keep_every_persisted_id() {
    let fingerprint = |table: &[(&str, u16)]| {
        let mut bytes = Vec::new();
        for (name, vk) in table {
            bytes.extend(name.as_bytes());
            bytes.push(0);
            bytes.extend(vk.to_le_bytes());
        }
        hecloop::update::digest(&bytes)
    };
    assert_eq!(
        fingerprint(&KEYS),
        "703f8628e95d863a9aed18c14ee3b71e87e8199ddca2368fcd9a159577940d50"
    );
    assert_eq!(
        fingerprint(&HOT[..109]),
        "d3c4c2301443545a43f6d959f15256027113c659a0c0fdeca83691be12f03cf5"
    );
    assert_eq!(HOT.len(), 111);
    for (id, name) in [
        (0, "F1"),
        (10, "F11"),
        (11, "F12"),
        (66, "ScrollLock"),
        (68, "Pause"),
        (106, "MButton"),
        (109, "WheelUp"),
        (110, "WheelDown"),
    ] {
        assert_eq!(HOT[id].0, name);
    }
    assert_eq!(KEYS[118].0, "F1");
    assert_eq!(Profile::new("General").hot, 106);
}

#[test]
fn exact_menus_search_and_unique_physical_sources() {
    use Catalog::*;
    use std::collections::HashSet;
    assert_eq!(ACTIONS.len(), 97);
    assert_eq!(ACTIVATIONS.len(), 37);
    let mut ids: Vec<usize> = (0..119)
        .filter(|i| !matches!(i,47..=58|67|78..=84|114|115))
        .collect();
    ids.pop();
    ids.insert(36, 118);
    ids.rotate_right(5);
    assert_eq!(ACTIONS.as_slice(), ids);
    let hot: Vec<_> = [106, 109, 110]
        .into_iter()
        .chain(0..11)
        .chain(70..76)
        .chain([68, 66])
        .chain(80..95)
        .collect();
    assert_eq!(ACTIVATIONS.as_slice(), hot);
    for cat in [Action, Activation] {
        let mut sources = HashSet::new();
        for &id in cat.ids() {
            assert!(sources.insert(cat.source(id).unwrap()));
            for en in [true, false] {
                let name = cat.name(id, en);
                assert!(cat.matches(id, &name.to_lowercase()));
                assert!(!name.contains("XButton"));
            }
        }
        for name in [
            "xbutton",
            "g4",
            "g5",
            "f13",
            "f24",
            "capslock",
            "numlock",
            "printscreen",
        ] {
            assert!(!cat.ids().iter().any(|&id| cat.matches(id, name)));
        }
        for name in [
            "mbutton",
            "middle mouse",
            "средняя кнопка",
            "wheelup",
            "колесо вниз",
            "pgup",
            "page down",
            "numpad0",
            "numpad 9",
        ] {
            assert_eq!(
                cat.ids()
                    .iter()
                    .filter(|&&id| cat.matches(id, name))
                    .count(),
                1
            );
        }
    }
    for name in ["Pause", "Scroll Lock"] {
        assert!(
            ACTIVATIONS
                .iter()
                .any(|&i| Activation.name(i, true) == name)
        );
        assert!(!ACTIONS.iter().any(|&i| Action.name(i, true) == name));
    }
    assert!(Action.supports(46));
    assert!(!Activation.supports(11));
}

#[test]
fn conflict_matrix_on_edit_restore_import_and_start() {
    let mut p = Profile::new("Example");
    p.target = Binding::Everywhere;
    p.rows[0].on = true;
    for &hot in &ACTIVATIONS {
        p.hot = hot;
        for &key in &ACTIONS {
            p.rows[0].key = key;
            let same = HOT[hot].0 == KEYS[key].0;
            assert_eq!(
                p.check_hot(hot),
                if same {
                    Err(Issue::HotConflict)
                } else {
                    Ok(())
                }
            );
            assert_eq!(p.check(), if same { Err(Issue::Conflict) } else { Ok(()) });
        }
    }
    for (hot, key) in [
        (0, 118),
        (106, 113),
        (109, 116),
        (110, 117),
        (109, 117),
        (110, 116),
    ] {
        p.rows[0].key = key;
        p.hot = hot;
        let imported = Profile::import(&p.export()).unwrap();
        let mut cfg = Config::default();
        cfg.put(imported, false).unwrap();
        let back = Config::decode(&cfg.encode()).unwrap();
        assert_eq!(back.active(), &p);
        assert_eq!(back.active().check().is_err(), HOT[hot].0 == KEYS[key].0);
        assert_eq!(back.encode()[4], if hot >= 109 { 3 } else { 2 });
    }
    p.hot = MIDDLE;
    p.rows[0].hold = true;
    for key in [116, 117] {
        p.rows[0].key = key;
        assert_eq!(p.check(), Err(Issue::Wheel));
    }
    p.hot = 0;
    for key in [111, 112, 113] {
        p.rows[0].key = key;
        assert!(p.check().is_ok());
    }
}

#[test]
fn known_legacy_choices_are_repairable_and_unknown_ids_fail_closed() {
    let mut c = Config::default();
    c.edit().target = Binding::Everywhere;
    c.edit().rows[0].on = true;
    for key in 0..119 {
        c.edit().rows[4].key = key;
        let p = Profile::import(&c.active().export()).unwrap();
        assert_eq!(p, c.active().clone());
        assert_eq!(p.check(), Ok(()));
        if !Catalog::Action.supports(key) {
            assert!(!Catalog::Action.matches(key, ""));
            assert!(Catalog::Action.label(key, true).contains("Unsupported"));
            let mut enabled = p.clone();
            enabled.rows[4].on = true;
            assert_eq!(enabled.check(), Err(Issue::UnsupportedAction(4)));
        }
    }
    for hot in 0..109 {
        c.edit().hot = hot;
        let cfg = Config::decode(&c.encode()).unwrap();
        assert_eq!(cfg, c);
        assert_eq!(
            cfg.active().check(),
            if Catalog::Activation.supports(hot) {
                Ok(())
            } else {
                Err(Issue::UnsupportedHot)
            }
        );
        assert_eq!(Profile::import(&c.active().export()).unwrap(), *c.active());
    }
    for (hot, key) in [(111, 1), (0, 119), (u32::MAX as usize, 0)] {
        c.edit().hot = hot;
        c.edit().rows[0].key = key;
        assert!(Config::decode(&c.encode()).is_none());
        assert!(Profile::import(&c.active().export()).is_none());
    }
}
