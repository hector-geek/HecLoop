use hecloop::{engine::*, keys::*, profiles::*, scheduler::*};
#[test]
fn indices_and_migration() {
    let mut p = Profile::new("Проверка 🦀");
    p.rows.insert(
        5,
        Row {
            key: 6,
            ..Row::EMPTY
        },
    );
    p.choose_target(Binding::Diablo, false);
    assert_eq!(
        p.rows.iter().map(|r| KEYS[r.key].0).collect::<Vec<_>>(),
        [
            "1", "2", "3", "4", "5", "6", "Q", "Space", "LButton", "RButton"
        ]
    );
    assert_eq!(HOT[p.hot], ("MButton", 4));
    assert!(p.rows.iter().all(|r| !r.on));
    for k in 0..KEYS.len() {
        for ms in [
            1, 2, 5, 9, 10, 16, 33, 50, 100, 234, 400, 500, 1000, 5000, 600000,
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
    let mut p = Profile::new("x");
    p.rows.push(p.rows[0]);
    p.choose_target(Binding::Diablo, false);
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
        e.start(&p.rows, 1000, 0);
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
    p.rows.insert(
        5,
        Row {
            key: 6,
            ..Row::EMPTY
        },
    );
    for r in &mut p.rows {
        r.on = true;
        r.ms = 1;
    }
    p.rows[1].hold = true;
    let mut e = Engine::default();
    for _ in 0..10000 {
        s.sent.clear();
        e.start(&p.rows, 1000, 0);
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
                assert_eq!(l.items.len(), 65 + SETTING_COUNT);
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
                for i in 0..SETTING_COUNT {
                    assert!(l.at(Control::Setting(i)).h >= 30);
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
    e.start(&p.rows, 1000, 0);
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
    e.start(&p.rows, 1000, 0);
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
        e.start(&p.rows, 1000, 0);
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
    assert_eq!(initial.active().target, Binding::Unselected);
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
            assert_eq!(cfg.active().target, Binding::Unselected);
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
    e.start(&p.rows, 1000, 0);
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
    e.start(&p.rows, 1000, 0);
    assert_eq!(e.tick(&mut s, 1000), (true, Some(200)));
    s.focus = false;
    s.t = 200;
    assert_eq!(e.tick(&mut s, 1000), (false, None));
    assert!(e.clean());
    assert_eq!(s.sent, [(1, Kind::Down), (1, Kind::Up)]);
    p.rows[1].on = true;
    p.rows[1].ms = 5;
    s.focus = true;
    e.start(&p.rows, 1000, 200);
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
    e.start(&p.rows, 1000, 0);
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
    base.edit().choose_target(Binding::Everywhere, false);
    assert_eq!(base.active().check(), Err(Issue::Empty));
    base.edit().choose_target(Binding::Unselected, false);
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
        assert_eq!(back.encode()[4], SNAPSHOT_VERSION);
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

#[test]
fn temporary_floor_never_changes_the_saved_value() {
    for ms in [1, 50, 100, 250, 399, 400, 401, 500, 750, 1000, MAX_MS] {
        let mut row = Row {
            ms,
            ..Row::default()
        };
        assert_eq!(row.effective_ms(false), ms);
        assert_eq!(row.effective_ms(true), ms.max(400));
        assert_eq!(
            parse_interval(&ms.to_string(), true),
            (ms >= 400).then_some(ms)
        );
        assert_eq!(parse_interval(&ms.to_string(), false), Some(ms));
        row.hold = true;
        assert_eq!(row.effective_ms(true), ms);
    }
    for s in [
        "",
        "0",
        "5 00",
        "500.0",
        "+500",
        "-5",
        "600001",
        "0000500",
        "999999999999",
    ] {
        assert_eq!(parse_interval(s, false), None);
        assert_eq!(parse_interval(s, true), None);
    }
}

#[test]
fn low_load_profiles_duplicate_round_trip_and_revert() {
    for binding in [
        Binding::Unselected,
        Binding::Everywhere,
        Binding::Diablo,
        Binding::Poe,
        Binding::Manual("Sample.exe".into()),
    ] {
        let mut c = Config::default();
        c.edit().target = binding;
        c.edit().rows[0].ms = 1;
        c.edit().rows[1].ms = 400;
        c.edit().rows[2].ms = 500;
        let old = c.encode();
        let tkc = c.active().export();
        assert!(!Profile::import(&tkc).unwrap().low_load_mode_enabled);
        c.edit().low_load_mode_enabled = true;
        let mut saved = c.active().export();
        assert_eq!(Profile::import(&saved).as_ref(), Some(c.active()));
        saved[8] ^= 128;
        assert!(Profile::import(&saved).is_none());
        let mut copy = c.active().clone();
        copy.name = "Copy".into();
        c.put(copy, false).unwrap();
        assert!(c.active().low_load_mode_enabled);
        c.edit().rows[0].ms = 750;
        c.put(Profile::new("Fresh"), false).unwrap();
        assert!(!c.active().low_load_mode_enabled);
        let bytes = c.encode();
        assert_eq!(bytes[4], SNAPSHOT_VERSION);
        let mut restored = Config::decode(&bytes).unwrap();
        assert_eq!(restored, c);
        restored.delete();
        restored.current = 1;
        assert_eq!(restored.active().rows[0].ms, 750);
        restored.delete();
        assert!(restored.active().low_load_mode_enabled);
        for (row, ms, bounds) in [
            (0, 1, (400, 480)),
            (1, 400, (400, 480)),
            (2, 500, (400, 600)),
        ] {
            let saved = restored.active().rows[row];
            assert_eq!(saved.ms, ms);
            assert_eq!(interval_bounds(saved.ms), bounds);
            assert_eq!(saved.effective_ms(false), ms);
        }
        restored.edit().low_load_mode_enabled = false;
        assert_eq!(restored.active().export(), tkc);
        assert_eq!(restored.encode(), old);
    }
}

fn repeats(n: usize, ms: u32) -> [Row; MAX_ACTION_ROWS] {
    std::array::from_fn(|key| Row {
        key,
        ms,
        on: key < n,
        hold: false,
    })
}

#[test]
fn coincident_rows_keep_independent_clocks() {
    let mut rows = repeats(2, 100);
    rows[1].key = 0;
    rows[1].ms = 200;
    let mut e = Engine::default();
    let mut sink = Mock {
        focus: true,
        ..Default::default()
    };
    e.start(rows, 1000, 0);
    for (t, count) in [
        (100, 1),
        (200, 2),
        (300, 3),
        (400, 4),
        (500, 5),
        (100_099, 6),
        (100_100, 6),
    ] {
        sink.t = t;
        e.tick(&mut sink, 1000);
        assert_eq!(sink.sent.len(), count, "t={t}");
    }
}
#[test]
fn late_wake_rebases_once_and_standard_mode_keeps_the_full_range() {
    let mut e = Engine::default();
    let mut s = Mock {
        focus: true,
        ..Default::default()
    };
    e.start(repeats(1, 100), 1000, 0);
    for t in [199, 200, 201, 298] {
        s.t = t;
        e.tick(&mut s, 1000);
        assert_eq!(s.sent.len(), 1);
    }
    for ms in [1, 400, 500, 600000] {
        e.start(repeats(1, ms), 1000, 0);
        s.t = i64::from(ms) - 1;
        s.sent.clear();
        assert_eq!(e.tick(&mut s, 1000).1, Some(i64::from(ms)));
        assert!(s.sent.is_empty());
        s.t += 1;
        assert_eq!(e.tick(&mut s, 1000).1, Some(2 * i64::from(ms)));
        assert_eq!(s.sent.len(), 1);
    }
}

#[test]
fn low_load_spacing_handles_repeated_keys_holds_and_release_failures() {
    let mut r = repeats(4, 1);
    r[1].key = 0;
    r[3].hold = true;
    let mut e = Engine::default();
    let mut s = Mock {
        focus: true,
        ..Default::default()
    };
    e.start_mode(r, 1000, 0, true);
    assert_eq!(e.tick(&mut s, 1000).1, Some(200));
    // Low Load now starts the first row at activation, after acquiring holds.
    assert_eq!(s.sent, [(3, Kind::Down), (0, Kind::Pair)]);
    let mut last = [Some(0), None, None];
    let mut prev = 0;
    for t in 1..=10000 {
        s.sent.clear();
        s.t = t;
        e.tick(&mut s, 1000);
        if let Some(&(key, kind)) = s.sent.first() {
            assert_eq!(s.sent.len(), 1);
            assert_eq!(kind, Kind::Pair);
            assert!(t - prev >= i64::from(GLOBAL_MIN_GAP_MS));
            prev = t;
            if let Some(old) = last[key].replace(t) {
                assert!(t - old >= 400);
            }
        }
    }
    assert!(last[0].is_some() && last[2].is_some());
    s.focus = false;
    s.fail = true;
    e.tick(&mut s, 1000);
    assert!(!e.clean());
    s.fail = false;
    e.enabled = false;
    e.tick(&mut s, 1000);
    assert!(e.clean());
    assert_eq!(s.sent.last(), Some(&(3, Kind::Up)));
}

#[test]
fn million_events_through_the_engine_with_virtual_time() {
    for low in [false, true] {
        let mut e = Engine::default();
        let mut s = Mock {
            focus: true,
            ..Default::default()
        };
        let mut total = 0;
        for n in [1, 5, 9, 10, 15] {
            for mixed in [false, true] {
                let mut rows = repeats(n, 100);
                if mixed {
                    for (i, row) in rows.iter_mut().enumerate() {
                        row.ms = [
                            1, 50, 100, 250, 399, 400, 401, 750, 1000, 2000, 499, 500, 501, 777,
                            888,
                        ][i];
                    }
                }
                let mut profile = Profile::new("Timing");
                profile.rows = rows.to_vec();
                profile.low_load_mode_enabled = low;
                let original = profile.export();
                let mut counts = [0u32; MAX_ACTION_ROWS];
                let mut serviced = [0; MAX_ACTION_ROWS];
                let mut last = [None; MAX_ACTION_ROWS];
                let mut prev = -30;
                e.start_mode(&profile.rows, 1000, s.t, profile.low_load_mode_enabled);
                let gap = i64::from(GLOBAL_MIN_GAP_MS);
                // Include time for skipped stale wakes without reducing the required send count.
                let wakes = if low { 100_200 } else { 100_000 };
                for wake in 0..wakes {
                    s.sent.clear();
                    let (_, deadline) = e.tick(&mut s, 1000);
                    let due = deadline.unwrap();
                    assert!(due > s.t);
                    let mut seen = 0;
                    assert!(s.sent.len() <= if low { 1 } else { n });
                    for &(key, kind) in &s.sent {
                        assert_eq!(kind, Kind::Pair);
                        assert!(key < n);
                        assert_eq!(seen & (1 << key), 0);
                        seen |= 1 << key;
                        if low {
                            assert!(s.t - prev >= gap);
                            prev = s.t;
                            if let Some(t) = last[key].replace(s.t) {
                                assert!(s.t - t >= 400);
                            }
                        }
                        assert!(wake - serviced[key] <= 2500);
                        serviced[key] = wake;
                        counts[key] += 1;
                        total += 1;
                    }
                    s.t = due + if wake % 997 == 0 { 91_000 } else { 0 };
                }
                assert!(counts[..n].iter().all(|&v| v >= 40), "{counts:?}");
                assert!(serviced[..n].iter().all(|v| wakes - v <= 2500));
                assert_eq!(original, profile.export());
                e.enabled = false;
                s.sent.clear();
                s.t += 800_000;
                assert_eq!(e.tick(&mut s, 1000), (false, None));
                assert!(s.sent.is_empty() && e.clean());
            }
        }
        assert!(total >= 599_994);
    }
}

#[test]
fn rapid_sessions_cancel_deadlines_and_release_only_owned_holds() {
    let mut engine = Engine::default();
    let mut sink = Mock {
        focus: true,
        mouse: true,
        ..Default::default()
    };
    for cycle in 0..10_000 {
        let low = cycle % 2 == 0;
        let key = cycle % 10;
        let held = if low { 111 } else { 112 };
        let mut rows = repeats(2, 1);
        rows[0].key = key;
        rows[1].key = held;
        rows[1].hold = true;
        engine.start_mode(rows, 1000, sink.t, low);
        engine.tick(&mut sink, 1000);
        if low {
            assert_eq!(sink.sent, [(held, Kind::Down), (key, Kind::Pair)]);
        } else {
            assert_eq!(sink.sent, [(held, Kind::Down)]);
        }
        sink.sent.clear();
        let next = engine.tick(&mut sink, 1000).1.unwrap();
        if low {
            assert_eq!(next, sink.t + 16); // held mouse watchdog
            sink.t += 480;
        } else {
            sink.t = next;
        }
        engine.tick(&mut sink, 1000);
        assert_eq!(sink.sent, [(key, Kind::Pair)]);
        sink.sent.clear();
        engine.enabled = false;
        sink.fail = cycle % 11 == 0;
        engine.tick(&mut sink, 1000);
        assert_eq!(sink.sent, [(held, Kind::Up)]);
        if sink.fail {
            assert!(!engine.clean());
            engine.start_mode(repeats(10, 1), 1000, sink.t, low);
            assert!(!engine.enabled);
            sink.fail = false;
            sink.t += 20;
            engine.tick(&mut sink, 1000);
            assert_eq!(sink.sent, [(held, Kind::Up); 2]);
        }
        assert!(engine.clean());
        sink.sent.clear();
        sink.t += 100_000;
        assert_eq!(engine.tick(&mut sink, 1000), (false, None));
        assert!(sink.sent.is_empty());
    }
}

#[test]
fn dynamic_rows_survive_edits_and_storage() {
    let mut c = Config::default();
    let first = c.active().clone();
    assert_eq!(first.target, Binding::Unselected);
    assert!(first.automatic && !first.low_load() && first.enabled_rows() == 0);
    assert_eq!(
        first.rows.iter().map(|r| KEYS[r.key].0).collect::<Vec<_>>(),
        ["1", "2", "3", "4", "5", "Q", "Space", "LButton", "RButton"]
    );
    c.put(Profile::new("Work"), false).unwrap();
    c.edit().choose_target(Binding::Everywhere, false);
    for i in 0..6 {
        assert!(c.edit().append());
        assert_eq!(c.active().rows[9 + i], Row::EMPTY);
    }
    assert!(!c.edit().append());
    let unassigned = Row {
        on: true,
        ..Row::EMPTY
    };
    assert!(c.active().check_row(9, unassigned).is_err());
    for (i, r) in c.edit().rows.iter_mut().enumerate() {
        *r = Row {
            key: i,
            ms: 50 + i as u32,
            on: true,
            hold: i % 2 == 0,
        }
    }
    assert_eq!(c.active().check(), Ok(()));
    for n in (1..=15).rev() {
        let src = c.active().clone();
        assert_eq!(src.enabled_rows(), n);
        assert_eq!(Profile::import(&src.export()), Some(src.clone()));
        assert_eq!(Config::decode(&c.encode()), Some(c.clone()));
        for i in 0..n {
            let mut copy = src.clone();
            assert_eq!(copy.remove(i), n > 1);
            if n > 1 {
                let mut expected = src.rows.clone();
                expected.remove(i);
                assert_eq!(copy.rows, expected);
                assert_eq!(copy.enabled_rows(), n - 1);
            }
            assert_eq!(Profile::import(&copy.export()), Some(copy));
        }
        assert_eq!(c.edit().remove(n - 1), n > 1);
    }
    let one = c.clone();
    for _ in 0..1000 {
        assert!(c.edit().append());
        assert!(c.edit().remove(1));
        assert!(!c.edit().remove(1));
        assert!(!c.edit().remove(0));
        assert_eq!(c, one);
    }
    assert_eq!(c.profiles[0].as_ref(), Some(&first));
}
#[test]
fn named_profiles_and_explicit_targets() {
    use hecloop::search::Badge;
    for (target, badge, examples) in [
        (
            Binding::Diablo,
            Badge::Diablo,
            &[
                "Diablo",
                "Diablo II",
                "Diablo 2 Resurrected",
                "D2R",
                "D2 LoD",
                "Diablo III",
                "D3 RoS",
                "Diablo IV",
                "D4 Sorcerer",
                "Д4 Варвар",
                "diablo_iv",
                "D4-hero",
            ][..],
        ),
        (
            Binding::Poe,
            Badge::Poe,
            &[
                "Path of Exile",
                "Path of Exile 2",
                "PoE",
                "PoE2",
                "PoE 2",
                "PoE 2 Witch",
                "PoE2 Witch",
                "poe-2",
                "pOe_2",
            ][..],
        ),
        (
            Binding::Unselected,
            Badge::Neutral,
            &[
                "General",
                "Work",
                "Test",
                "D2R PoE",
                "poetry",
                "notdiablo",
                "D40",
                "Poetic",
                "Topoe2",
            ][..],
        ),
    ] {
        for name in examples {
            let mut p = Profile::new(name);
            assert_eq!(p.target, target, "{name}");
            assert_eq!(Badge::for_profile(&Binding::Unselected, name), badge);
            assert_eq!(p.enabled_rows(), 0);
            for name in ["D4", "PoE", "Work"] {
                p.name = name.to_owned();
                p.infer_target();
                assert_eq!(p.target, Profile::new(name).target)
            }
            for binding in [
                Binding::Unselected,
                Binding::Everywhere,
                Binding::Diablo,
                Binding::Manual("Office.exe".into()),
            ] {
                p.choose_target(binding.clone(), false);
                p.name = "PoE2".into();
                p.infer_target();
                let copy = Profile::import(&p.export()).unwrap();
                assert_eq!(copy.target, binding);
                assert!(!copy.automatic && !copy.requires_low_load());
            }
        }
    }
}
#[test]
fn low_load_follows_target_without_modifying_preference() {
    use Binding::*;
    let cases = [
        (Everywhere, false),
        (Diablo, false),
        (Manual("Editor.exe".into()), false),
        (Poe, true),
        (Manual("PathOfExile2Steam.exe".into()), true),
        (Manual("PathOfExile_x64.exe".into()), true),
        (Manual("PathOfExile2Launcher.exe".into()), false),
        (Unselected, false),
    ];
    for prior in [true, false] {
        for first in &cases {
            for second in &cases {
                let mut p = Profile::new("PoE2");
                p.low_load_mode_enabled = prior;
                for (target, forced) in [first, second] {
                    p.choose_target(target.clone(), false);
                    p = Profile::import(&p.export()).unwrap();
                    assert_eq!(p.requires_low_load(), *forced);
                    assert_eq!(p.low_load(), prior || *forced);
                    assert_eq!(p.low_load_mode_enabled, prior);
                    assert_eq!(p.rows[0].ms, 100);
                    assert_eq!(
                        p.rows[0].effective_ms(p.low_load()),
                        if prior || *forced { 400 } else { 100 }
                    );
                }
                p.choose_target(Manual("Client.exe".into()), true);
                assert!(Profile::import(&p.export()).unwrap().requires_low_load());
                p.choose_target(Everywhere, false);
                assert_eq!(p.low_load(), prior);
            }
        }
    }
}
#[test]
fn adaptive_controls_and_interruptible_reflow() {
    use hecloop::layout::{Control::*, *};
    for dpi in [96, 120, 144, 168, 192] {
        for (w, h) in [
            (960, 700),
            (1080, 754),
            (1280, 720),
            (1366, 768),
            (1600, 900),
            (1920, 1080),
            (2560, 1440),
            (3840, 2160),
            (1080, 1920),
            (3440, 1440),
            (5120, 1440),
            (2560, 1600),
            (1920, 1200),
        ] {
            for n in 1..=15 {
                let frame = Layout::for_rows(w, h, dpi, n);
                let base = Layout::for_rows(w, h, dpi, 1);
                assert_eq!(base.settings, frame.settings);
                assert_eq!(base.right, frame.right);
                assert_eq!(base.at(Key(0)), frame.at(Key(0)));
                for i in 0..n {
                    let mut shown = frame.clone();
                    shown.reveal(i);
                    let d = shown.at(Key(i));
                    assert_eq!(shown.hit(d.x + 2, d.y + 2), Some(Key(i)));
                    assert!(d.y + d.h <= shown.left.y + shown.left.h);
                    for c in [On(i), Interval(i), Hold(i), Remove(i)] {
                        assert_eq!(shown.at(c).y, d.y)
                    }
                }
                for (index, &(c, d)) in frame.items.iter().enumerate() {
                    if !frame.interactive(c) {
                        continue;
                    }
                    assert_eq!(frame.hit(d.x + d.w / 2, d.y + d.h / 2), Some(c));
                    assert!(
                        frame.items[..index]
                            .iter()
                            .all(|(c, r)| !frame.interactive(*c) || !d.overlaps(*r)),
                        "{c:?} {n} {w}x{h}"
                    );
                    assert!(frame.groups.iter().all(|h| !h.overlaps(d)));
                    let px = d.scaled(frame.scale);
                    assert!(px.x >= 0 && px.y >= 0 && px.x + px.w <= w + 1 && px.y + px.h <= h + 1);
                }
                assert_eq!(frame.scrollbar().is_some(), n > frame.capacity);
                assert!(frame.footer().y + frame.footer().h <= frame.h);
            }
        }
    }
    for n in 1..=15 {
        for m in 1..=15 {
            let from = Layout::for_rows(1080, 754, 96, n);
            let to = Layout::for_rows(1080, 754, 96, m);
            let mut frame = to.clone();
            let flow = Reflow {
                from,
                to,
                removed: None,
                start: std::time::Instant::now(),
            };
            for elapsed in (0..=280).step_by(7) {
                flow.sample(&mut frame, elapsed);
                assert_eq!(frame.count, m);
                if (n <= 5) != (m <= 5) {
                    for index in 0..SETTING_COUNT {
                        let control = frame.at(Setting(index));
                        assert!(frame.groups.iter().all(|r| !r.overlaps(control)));
                        assert!((0..index).all(|j| !frame.at(Setting(j)).overlaps(control)));
                    }
                }
                for i in 0..m {
                    let d = frame.at(Key(i));
                    if frame.interactive(Key(i)) {
                        assert_eq!(frame.hit(d.x + 1, d.y + 1), Some(Key(i)));
                    }
                }
                if elapsed == 0 && m > n {
                    assert_eq!(frame.opacity[n], 0.);
                }
            }
            assert_eq!(frame.items, flow.to.items);
            assert_eq!(frame.groups, flow.to.groups);
            assert_eq!(frame.left, flow.to.left);
        }
    }
    let mut current = Layout::for_rows(1080, 754, 96, 5);
    for i in 0..1000 {
        let to = Layout::for_rows(1080, 754, 96, 6 - i % 2);
        let mut next = to.clone();
        let flow = Reflow {
            from: current,
            to,
            removed: None,
            start: std::time::Instant::now(),
        };
        flow.sample(&mut next, 0);
        assert_eq!(next.left, flow.from.left);
        flow.sample(&mut next, 57);
        if i % 4 >= 2 {
            flow.sample(&mut next, 280);
            assert_eq!(next.items, flow.to.items)
        }
        current = next;
    }
}

#[test]
fn repeated_row_edits_retarget_the_visible_layout_and_persist_once() {
    use hecloop::layout::{Control::*, *};
    let mut config = Config::default();
    let mut visible = Layout::for_rows(1080, 754, 96, DEFAULT_ACTION_ROWS);
    let mut edit = |target: usize, remove: Option<usize>| {
        let p = config.edit();
        let removed = remove.map(|index| (index, p.rows[index]));
        if let Some(index) = remove {
            assert!(p.remove(index));
        } else {
            assert!(p.append());
        }
        assert_eq!(p.rows.len(), target);
        let saved = Config::decode(&config.encode()).unwrap();
        assert_eq!(config, saved);
        let to = Layout::for_rows(1080, 754, 96, target);
        let mut frame = to.clone();
        let flow = Reflow {
            from: std::mem::take(&mut visible),
            to,
            removed,
            start: std::time::Instant::now(),
        };
        flow.sample(&mut frame, 0);
        assert_eq!(frame.left, flow.from.left);
        for i in 0..target {
            let old = i + usize::from(remove.is_some_and(|k| k <= i));
            if old < flow.from.count && flow.from.interactive(Key(old)) {
                assert_eq!(frame.at(Key(i)), flow.from.at(Key(old)));
            }
        }
        flow.sample(&mut frame, 75);
        for i in 0..target {
            for c in [On(i), Key(i), Interval(i), Hold(i), Remove(i)] {
                if frame.interactive(c) {
                    let r = frame.at(c);
                    assert_eq!(frame.hit(r.x + r.w / 2, r.y + r.h / 2), Some(c));
                }
            }
        }
        visible = frame;
    };
    for n in (1..DEFAULT_ACTION_ROWS).rev() {
        edit(n, Some(n - 1));
    }
    for n in 2..=MAX_ACTION_ROWS {
        edit(n, None);
    }
    for n in (1..MAX_ACTION_ROWS).rev() {
        edit(n, Some(n / 2));
    }
    assert!(!config.edit().remove(0));
    assert_eq!(config.active().rows.len(), 1);
}

#[test]
fn row_fades_and_movement_share_one_timeline() {
    use hecloop::layout::*;
    for n in 1..MAX_ACTION_ROWS {
        for (a, b) in [(n, n + 1), (n + 1, n)] {
            let flow = Reflow {
                from: Layout::for_rows(1080, 754, 96, a),
                to: Layout::for_rows(1080, 754, 96, b),
                removed: (b < a).then_some((b, Row::EMPTY)),
                start: std::time::Instant::now(),
            };
            assert_eq!(flow.duration_ms(), if b < a { 150 } else { 160 });
            let mut frame = flow.to.clone();
            flow.sample(&mut frame, flow.duration_ms());
            assert_eq!(frame.items, flow.to.items);
            assert_eq!(frame.opacity, flow.to.opacity);
        }
    }
    assert_eq!(Reflow::deleted_alpha(0), 1.);
    assert_eq!(Reflow::deleted_alpha(160), 0.);
}

#[test]
fn unselected_profiles_cannot_start_and_manual_targets_survive() {
    for name in ["General", "PoE and D4", "Тест 123", ""] {
        let mut p = Profile::new(name);
        assert_eq!(p.target, Binding::Unselected);
        if name.is_empty() {
            continue;
        }
        p.rows[0].on = true;
        assert_eq!(p.check(), Err(Issue::NoTarget));
        p.choose_target(Binding::Everywhere, false);
        p.name = "Diablo".into();
        p.infer_target();
        assert_eq!(p.target, Binding::Everywhere);
        assert_eq!(Profile::import(&p.export()), Some(p));
    }
    let mut legacy = Config::default();
    legacy.edit().target = Binding::Everywhere;
    assert_eq!(Config::decode(&legacy.encode()), Some(legacy));
}

#[test]
fn fixed_header_and_activation_spacing_at_every_count() {
    use hecloop::layout::{Control::*, *};
    for dpi in [96, 120, 144, 168, 192] {
        for (w, h) in [
            (960, 700),
            (1080, 754),
            (1280, 720),
            (1366, 768),
            (1600, 900),
            (1920, 1080),
            (1920, 1200),
            (2560, 1440),
            (2560, 1600),
            (3840, 2160),
        ] {
            let first = Layout::for_rows(w, h, dpi, 1);
            for count in 1..=15 {
                let l = Layout::for_rows(w, h, dpi, count);
                assert_eq!(l.scale, first.scale);
                for control in [Add, Subtract] {
                    let r = first.at(control);
                    assert_eq!(l.at(control), r);
                    assert_eq!(l.hit(r.x + 15, r.y + 15), Some(control));
                }
                let button = l.at(Start);
                let gap = l.at(Hot).y - 26 - (button.y + button.h);
                assert!(gap >= 10);
                assert!(l.at(Hot).y + l.at(Hot).h <= l.at(Process).y - 31);
            }
        }
    }
}

#[test]
fn refined_panels_share_the_baseline_and_distribute_space() {
    use hecloop::layout::{Control::Setting, Layout};
    for dpi in [96, 120, 144, 168, 192] {
        for (w, h) in [
            (960, 700),
            (1280, 900),
            (1440, 960),
            (1920, 1048),
            (2560, 1600),
            (3840, 2160),
        ] {
            for n in 1..=15 {
                let l = Layout::for_rows(w, h, dpi, n);
                assert_eq!(l.left.y + l.left.h, l.settings.y + l.settings.h);
                let row = |i| l.at(Setting(i));
                let pad = l.groups[0].y - l.settings.y;
                assert_eq!(pad, l.settings.y + l.settings.h - row(7).y - row(7).h);
                for i in 0..8 {
                    let r = row(i);
                    assert!((r.h - row(0).h).abs() <= 1 && r.h >= 24);
                    if i % 4 != 3 {
                        assert_eq!(r.y + r.h, row(i + 1).y);
                    }
                }
            }
        }
    }
}

#[test]
fn stable_version_boundaries() {
    use hecloop::update::{CURRENT, version};
    let current = version(CURRENT).unwrap();
    assert_eq!(current, version("3.6.0").unwrap());
    for before in ["3.4.1", "3.5.0", "3.5.1"] {
        assert!(version(before).unwrap() < current);
    }
    for (a, b) in [
        ("3.6.0", "3.6.1"),
        ("3.6.0", "3.7.0"),
        ("3.6.0", "4.0.0"),
        ("3.9.0", "3.10.0"),
        ("3.6.9", "3.6.10"),
    ] {
        assert!(version(a).unwrap() < version(b).unwrap());
    }
    for invalid in [
        "",
        "3.6",
        "3.6.0-rc",
        "v3.6.0",
        "3.6.0.0",
        "3.6.01",
        "3.6.65536",
    ] {
        assert!(version(invalid).is_err());
    }
}
#[test]
fn stable_api_requires_a_newer_published_tag() {
    use hecloop::update::*;
    use serde_json::json;
    for raw in [
        "3.4.1", "3.5.0", "3.5.1", "3.6.0", "3.6.1", "3.7.0", "4.0.0",
    ] {
        let v = version(raw).unwrap();
        let assets: Vec<_> = [MANIFEST, SIGNATURE, EXE]
            .map(|name| json!({"name":name,"state":"uploaded","browser_download_url":url(v,name)}))
            .into();
        let mut doc = json!({"draft":false,"prerelease":false,"published_at":"2026-01-01T00:00:00Z","tag_name":format!("v{v}"),"assets":assets});
        assert_eq!(
            latest(doc.to_string().as_bytes()),
            Ok((v > version(CURRENT).unwrap()).then_some(v))
        );
        for tag in ["", "v3.6", "v4.0.0-rc", "4.0.0"] {
            doc["tag_name"] = json!(tag);
            assert_eq!(latest(doc.to_string().as_bytes()), Err(Error::Invalid));
        }
    }
}

#[test]
fn snapshot_remains_independent_of_application_version() {
    let mut config = Config {
        rect: [64, 72, 1200, 780],
        dark: false,
        en: true,
        top: true,
        tray: true,
        ..Config::default()
    };
    let mut profile = Profile::new("Проверка Ω");
    profile.choose_target(Binding::Manual("Window.exe".into()), false);
    profile.rows.resize(15, Row::EMPTY);
    profile.rows[0].ms = 501;
    profile.rows[0].hold = true;
    profile.rows[0].on = true;
    profile.hot = 2;
    config.profiles[1] = Some(profile);
    config.current = 1;
    let bytes = config.encode();
    assert_eq!(&bytes[..4], b"TKC3");
    let restored = Config::decode(&bytes).unwrap();
    assert_eq!(restored, config);
    assert_eq!(restored.encode(), bytes);
}
