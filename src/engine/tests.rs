use super::*;
use crate::scheduler::interval_bounds;

struct Receiver {
    t: i64,
    focus: bool,
    events: Vec<(usize, Kind)>,
    result: Option<u32>,
    reject_up: bool,
}
impl Default for Receiver {
    fn default() -> Self {
        Self {
            t: 0,
            focus: true,
            events: Vec::new(),
            result: None,
            reject_up: false,
        }
    }
}
impl Sink for Receiver {
    fn now(&self) -> i64 {
        self.t
    }
    fn eligible(&mut self, _: bool) -> bool {
        self.focus
    }
    fn send(&mut self, k: usize, kind: Kind) -> u32 {
        if kind == Kind::Up && self.reject_up {
            return 0;
        }
        let n = self
            .result
            .take()
            .unwrap_or(if kind == Kind::Pair { 2 } else { 1 });
        if n > 0 {
            self.events.push((k, kind));
        }
        n
    }
}
fn setup(n: usize, ms: u32) -> (Engine, Receiver) {
    let rows: [Row; MAX_ACTION_ROWS] = std::array::from_fn(|key| Row {
        key,
        ms,
        hold: false,
        on: key < n,
    });
    let mut e = Engine::default();
    e.rng.0 = 452;
    e.start_mode(rows, 1000, 0, true);
    (e, Receiver::default())
}
fn step(e: &mut Engine, s: &mut Receiver, t: i64) -> i64 {
    s.t = t;
    s.events.clear();
    e.tick(s, 1000).1.unwrap()
}

#[test]
fn repeated_assignments_share_capacity_without_starvation() {
    for n in 2..=MAX_ACTION_ROWS {
        let (mut e, mut s) = setup(n, 400);
        for r in &mut e.rows {
            r.key = 1;
        }
        let mut hits = [0; MAX_ACTION_ROWS];
        let mut t = 0;
        let mut last = -400;
        for _ in 0..10000 {
            let next = step(&mut e, &mut s, t);
            if !s.events.is_empty() {
                assert!(t - last >= 400);
                last = t;
                hits[(e.cursor + MAX_ACTION_ROWS - 1) % MAX_ACTION_ROWS] += 1;
            }
            t = next;
        }
        println!("{n}: {hits:?}");
        assert!(hits[..n].iter().all(|&h| h > 0));
    }
}

#[test]
fn exact_bounds_for_all_intervals_and_frequency_rounding() {
    for (ms, lo, hi) in [
        (1, 400, 480),
        (10, 400, 480),
        (100, 400, 480),
        (250, 400, 480),
        (399, 400, 480),
        (400, 400, 480),
        (401, 400, 481),
        (450, 400, 540),
        (499, 400, 598),
        (500, 400, 600),
        (501, 401, 601),
        (600, 480, 720),
        (750, 600, 900),
        (1000, 800, 1200),
        (2000, 1600, 2400),
        (5000, 4000, 6000),
        (10000, 8000, 12000),
        (599999, 480000, 719998),
        (600000, 480000, 720000),
    ] {
        assert_eq!(interval_bounds(ms), (lo, hi));
    }
    // Independently derive the symmetric integer radius from the fraction 1/5.
    for ms in 1..=600_000 {
        let base = ms.max(400);
        let radius = base / 5;
        let (lo, hi) = interval_bounds(ms);
        assert_eq!((lo, hi), ((base - radius).max(400), base + radius));
        assert!(lo <= hi);
        for hz in [1000, 1001, 3_579_545, 100_000_000_000] {
            let t = ticks(hz, hi);
            let rem = t * 1000 - i64::from(hi) * hz;
            assert!((0..1000).contains(&rem));
        }
    }
    assert_eq!(
        Clock::new(i64::MAX - 100, 100_000_000_000, 720_000).due,
        i64::MAX
    );
}

#[test]
fn inclusive_draws_are_uniform_without_a_spike_at_the_floor() {
    for ms in [100, 400, 450, 500, 501, 1000, 600000] {
        let mut rng = TimingRng(71);
        let (lo, hi) = interval_bounds(ms);
        let width = (hi - lo + 1) as usize;
        let mut hist = vec![0_u32; width];
        let n = if ms == 600000 { 4_000_000 } else { 1_000_000 };
        let mut sum = 0_u64;
        for _ in 0..n {
            let v = rng.draw(ms);
            assert!((lo..=hi).contains(&v));
            hist[(v - lo) as usize] += 1;
            sum += u64::from(v);
        }
        let expected = n as f64 / width as f64;
        let chi2 = hist
            .iter()
            .map(|v| (f64::from(*v) - expected).powi(2) / expected)
            .sum::<f64>();
        println!(
            "base={} n={n} range={lo}..{hi} endpoints={}/{} mean={:.4} chi2={chi2:.3} df={}",
            ms.max(400),
            hist[0],
            hist[width - 1],
            sum as f64 / n as f64,
            width - 1
        );
        assert!(hist[0] > 0 && hist[width - 1] > 0);
        assert!(chi2 < width as f64 + 9.0 * (2. * width as f64).sqrt());
        assert!((f64::from(hist[0]) - expected).abs() < 8. * expected.sqrt());
    }
}

#[test]
fn low_load_uses_the_saved_interval_above_the_floor() {
    for (ms, upper) in [(100, 480), (400, 480), (500, 600)] {
        let (mut e, mut s) = setup(1, ms);
        let mut now = 0;
        let mut shortest = i64::MAX;
        let mut longest = 0;
        for _ in 0..4096 {
            let next = step(&mut e, &mut s, now);
            assert_eq!(s.events, [(0, Kind::Pair)]);
            shortest = shortest.min(next - now);
            longest = longest.max(next - now);
            now = next;
        }
        assert_eq!((shortest, longest), (400, upper));
        assert_eq!(e.rows[0].ms, ms);
    }
}

#[test]
fn initial_phases_and_round_robin_on_ties() {
    let (mut e, mut s) = setup(5, 100);
    for i in 0..5 {
        assert_eq!(e.clocks[i as usize].due, i * 80);
        step(&mut e, &mut s, i * 80);
        assert_eq!(s.events, [(i as usize, Kind::Pair)]);
    }
    for count in [2, 3, 10] {
        let (mut e, mut s) = setup(count, 1000);
        for start in 0..count {
            e.cursor = start;
            let origin = start as i64 * 2000;
            for clock in &mut e.clocks {
                clock.due = origin;
            }
            for j in 0..count {
                let t = origin + j as i64 * 30;
                step(&mut e, &mut s, t);
                assert_eq!(s.events, [((j + start) % count, Kind::Pair)]);
                let rng = e.rng.0;
                step(&mut e, &mut s, t);
                assert!(s.events.is_empty());
                assert_eq!(rng, e.rng.0);
            }
        }
    }
}

#[test]
fn conflict_keeps_original_age_draw_and_uses_the_accepted_send() {
    let (mut e, mut s) = setup(2, 1000);
    e.history.at[0] = 1000;
    e.clocks[0].due = 1920;
    e.selected_ms[0] = 920;
    e.clocks[1].due = 1910;
    assert_eq!(step(&mut e, &mut s, 1910), 1940);
    assert_eq!(s.events, [(1, Kind::Pair)]);
    let state = e.rng.0;
    for t in [1910, 1911, 1920, 1929, 1939] {
        assert_eq!(step(&mut e, &mut s, t), 1940);
        assert!(s.events.is_empty());
        assert_eq!(
            (e.clocks[0].due, e.selected_ms[0], e.rng.0),
            (1920, 920, state)
        );
    }
    step(&mut e, &mut s, 1940);
    assert_eq!(s.events, [(0, Kind::Pair)]);
    assert_eq!(e.clocks[0].due, 1940 + i64::from(e.selected_ms[0]));
    assert_eq!(e.rows[0].ms, 1000);
    for gap in [0, 1, 29, 30, 31] {
        let (mut e, mut s) = setup(2, 500);
        step(&mut e, &mut s, 0);
        e.clocks[1].due = gap;
        step(&mut e, &mut s, gap);
        assert_eq!(s.events.len(), usize::from(gap >= 30));
    }
}

#[test]
fn expiry_is_measured_from_original_not_deferred_deadline() {
    for age in [399, 400, 401, 1_000_000] {
        let (mut e, mut s) = setup(1, 400);
        e.clocks[0].due = 1000;
        e.retry_at[0] = 1300;
        let next = step(&mut e, &mut s, 1000 + age);
        assert_eq!(s.events.len(), usize::from(age < 400));
        assert!(next > 1000 + age);
        step(&mut e, &mut s, next);
        assert_eq!(s.events.len(), 1);
    }
}

#[test]
fn history_survives_changes_but_standard_has_no_floor() {
    let (mut e, mut s) = setup(1, 1);
    step(&mut e, &mut s, 0);
    let rows = e.rows;
    e.start_mode(rows, 1000, 1, true);
    assert_eq!(step(&mut e, &mut s, 2), 400);
    assert!(s.events.is_empty());
    let mut other = rows;
    other[0].key = 111;
    e.start_mode(other, 1000, 3, true);
    assert_eq!(step(&mut e, &mut s, 5), 30);
    step(&mut e, &mut s, 30);
    assert_eq!(s.events, [(111, Kind::Pair)]);
    e.start(other, 1000, 31);
    let state = e.rng.0;
    for t in 32..44 {
        assert_eq!(step(&mut e, &mut s, t), t + 1);
        assert_eq!(s.events.len(), 1);
    }
    assert_eq!(e.rng.0, state);
    e.start_mode(other, 1000, 44, true);
    assert_eq!(step(&mut e, &mut s, 50), 443);
    step(&mut e, &mut s, 443);
    assert_eq!(s.events.len(), 1);
}

#[test]
fn failure_partial_pair_hold_and_stop_during_long_wait() {
    let (mut e, mut s) = setup(2, 500);
    s.result = Some(0);
    let state = e.rng.0;
    step(&mut e, &mut s, 0);
    assert_eq!((e.history.last, e.rng.0), (i64::MIN, state));
    e.clocks[1].due = 1;
    s.result = Some(1);
    s.reject_up = true;
    step(&mut e, &mut s, 1);
    assert_eq!(e.history.last, 1);
    assert_eq!(e.pending, Some(1));
    step(&mut e, &mut s, 31);
    assert!(s.events.is_empty());
    s.reject_up = false;
    e.enabled = false;
    assert_eq!(e.tick(&mut s, 1000), (false, None));
    assert_eq!(s.events, [(1, Kind::Up)]);
    for key in [1, 111, 112, 113] {
        let (mut e, mut s) = setup(2, 600000);
        e.rows[1].hold = true;
        e.rows[1].key = key;
        step(&mut e, &mut s, 0);
        assert_eq!(s.events, [(key, Kind::Down), (0, Kind::Pair)]);
        e.clocks[0].due = 720000;
        step(&mut e, &mut s, 1);
        assert!(s.events.is_empty());
        e.enabled = false;
        e.tick(&mut s, 1000);
        assert_eq!(s.events, [(key, Kind::Up)]);
        s.events.clear();
        s.t = 720001;
        assert_eq!(e.tick(&mut s, 1000), (false, None));
        assert!(s.events.is_empty() && e.clean());
    }
}

#[test]
fn standard_intervals_and_ten_synchronous_rows_never_draw() {
    for ms in [1, 5, 9, 10, 16, 33, 100, 234, 400, 500, 1000, 600000] {
        let (mut e, mut s) = setup(10, ms);
        let seed = e.rng.0;
        e.start(e.rows, 1000, 0);
        for i in 1..=100 {
            let t = i * i64::from(ms);
            assert_eq!(step(&mut e, &mut s, t), t + i64::from(ms));
            assert_eq!(s.events.len(), 10);
        }
        assert_eq!(e.rng.0, seed);
    }
}

// Count successful sends, not clock advances. Only the sink and QPC are
// simulated. Keep the generator, admission, arbitration and expiry code real.
#[test]
fn million_accepted_low_load_repeats() {
    let mut accepted = 0;
    let mut oldest_age = 0;
    let mut skipped = 0;
    let mut overdue = 0;
    let mut errors = 0;
    let mut blocked = 0;
    let mut deferred = 0;
    let mut peak = 0;
    let mut min_same = i64::MAX;
    let mut min_other = i64::MAX;
    let mut min_row = i64::MAX;
    let mut conflicts = 0;
    let mut longest_delay = 0;
    let mut draws = 0;
    let mut total_delta = 0;
    let mut pauses = 0;
    let mut restarts = 0;
    let mut last_actual = [None; KEYS.len()];
    let mut last_any = None;
    let mut t = 0;
    let mut e = Engine::default();
    let mut s = Receiver::default();
    for n in 1..=MAX_ACTION_ROWS {
        let seed = 0x3301 + n as u64;
        e.rng.0 = seed;
        let mut rows: [Row; MAX_ACTION_ROWS] = std::array::from_fn(|i| Row {
            on: i < n,
            key: [1, 111, 2, 3, 4, 5, 116, 7, 8, 1, 9, 10, 11, 12, 13][i],
            ms: [
                100, 400, 401, 450, 499, 750, 1000, 2000, 5000, 500, 501, 600, 777, 1000, 3000,
            ][i],
            hold: false,
        });
        if (2..MAX_ACTION_ROWS).contains(&n) {
            rows[n] = Row {
                on: true,
                hold: true,
                key: 112,
                ms: 500,
            };
        }
        if n == 1 {
            rows[0].ms = 600000;
        }
        let original = rows;
        e.start_mode(rows, 1000, t, true);
        let mut hits = [0; MAX_ACTION_ROWS];
        let mut prev_at = [None; MAX_ACTION_ROWS];
        let mut previous_choice = [0; MAX_ACTION_ROWS];
        let mut wake = 0u64;
        let mut sent = 0;
        let mut delays = [false; MAX_ACTION_ROWS];
        let mut active_holds = 0;
        while sent < 100_000 {
            wake += 1;
            assert!(wake < 4_000_000);
            if wake.is_multiple_of(997) {
                t += if n == 1 { 1_400_000 } else { 91_000 };
            }
            if wake.is_multiple_of(4001) {
                s.focus = false;
                s.t = t;
                s.events.clear();
                assert_eq!(e.tick(&mut s, 1000), (false, None));
                assert!(s.events.iter().all(|(_, kind)| *kind == Kind::Up) && e.clean());
                active_holds = 0;
                s.focus = true;
                t += 3500;
                pauses += 1;
            }
            if wake.is_multiple_of(8191) {
                e.enabled = false;
                s.t = t;
                s.events.clear();
                assert_eq!(e.tick(&mut s, 1000), (false, None));
                assert!(e.clean() && s.events.iter().all(|(_, kind)| *kind == Kind::Up));
                active_holds = 0;
                e.start_mode(rows, 1000, t, true);
                prev_at.fill(None);
                previous_choice.fill(0);
                delays.fill(false);
                restarts += 1;
            }
            let mut pending = 0;
            for i in 0..MAX_ACTION_ROWS {
                if !rows[i].on || rows[i].hold {
                    continue;
                }
                pending += 1;
                let due = e.clocks[i].due;
                let allowed = e.ready(i, 1000);
                if !e.paused[i] && t >= due {
                    let age = t - due;
                    oldest_age = oldest_age.max(age);
                    overdue += usize::from(age > 0);
                    if t >= e.expired(i, 1000) {
                        skipped += 1;
                        delays[i] = false;
                    } else if allowed > t {
                        blocked += 1;
                        if !delays[i] {
                            conflicts += 1;
                            delays[i] = true;
                        }
                    }
                }
            }
            peak = peak.max(pending);
            assert_eq!(pending, n);
            let before = e.clocks;
            let rng = e.rng.0;
            if wake.is_multiple_of(631) && (n == MAX_ACTION_ROWS || active_holds != 0) {
                s.result = Some(0);
            }
            let failing = s.result == Some(0);
            let next = step(&mut e, &mut s, t);
            if failing && s.result.is_none() {
                errors += 1;
            }
            // A refused send applies only to this wake, never to a later release.
            s.result = None;
            // A failed send consumes no global slot. Another ready key can
            // already be due. Model the worker's minimum one-tick wake.
            if next <= t {
                assert!(failing && s.events.is_empty());
                assert!((0..n).any(|i| e.ready(i, 1000) <= t));
                assert!(e.retry_at.iter().any(|&retry| retry > t));
            }
            let next = next.max(t + 1);
            let mut repeat = false;
            for &(key, kind) in &s.events {
                match kind {
                    Kind::Down => {
                        assert_eq!(key, 112);
                        active_holds += 1;
                        assert_eq!(active_holds, 1);
                        continue;
                    }
                    Kind::Up => panic!("unexpected release"),
                    Kind::Wheel | Kind::Pair => {}
                }
                assert!(!repeat);
                repeat = true;
                let i = (e.cursor + MAX_ACTION_ROWS - 1) % MAX_ACTION_ROWS;
                assert_eq!(rows[i].key, key);
                assert!(rows[i].on && !rows[i].hold);
                let due = before[i].due;
                assert!(t >= due);
                let delay = t - due;
                if delay > 0 {
                    deferred += 1;
                    longest_delay = longest_delay.max(delay);
                }
                if let Some(prev) = last_actual[key].replace(t) {
                    let gap = t - prev;
                    min_same = min_same.min(gap);
                    assert!(gap >= 400);
                }
                if let Some((pk, prev)) = last_any.replace((key, t))
                    && pk != key
                {
                    min_other = min_other.min(t - prev);
                    assert!(t - prev >= 30);
                }
                if let Some(prev) = prev_at[i].replace(t) {
                    min_row = min_row.min(t - prev);
                    assert!(t - prev >= previous_choice[i]);
                }
                let chosen = e.selected_ms[i];
                let (lo, hi) = interval_bounds(rows[i].ms);
                assert!((lo..=hi).contains(&chosen));
                assert_eq!(e.clocks[i].due, t + i64::from(chosen));
                previous_choice[i] = i64::from(chosen);
                draws += 1;
                total_delta += i64::from(chosen) - i64::from(rows[i].effective_ms(true));
                delays[i] = false;
                hits[i] += 1;
                sent += 1;
                accepted += 1;
            }
            assert_eq!(repeat, rng != e.rng.0);
            t = next;
        }
        s.result = None;
        e.enabled = false;
        s.events.clear();
        assert_eq!(e.tick(&mut s, 1000), (false, None));
        assert!(e.clean() && s.events.iter().all(|(_, k)| *k == Kind::Up));
        assert_eq!(rows, original);
        assert_eq!(e.rows, original);
        assert!(hits[..n].iter().all(|&c| c > 0));
        println!("seed={seed} active={n} accepted={sent} rows={hits:?}");
    }
    assert_eq!(accepted, 1_500_000);
    assert_eq!(draws, accepted);
    assert!(errors > 0 && skipped > 0 && blocked > 0 && pauses > 0 && restarts > 0);
    println!(
        "accepted={accepted} min_same={min_same} min_other={min_other} min_row={min_row} peak={peak} skipped={skipped} overdue={overdue} oldest_age={oldest_age} deferred={deferred} longest_delay={longest_delay} conflicts={conflicts} blocked={blocked} errors={errors} pauses={pauses} restarts={restarts} draws={draws} total_delta={total_delta}"
    );
}

#[test]
fn reconnect_reestablishes_owned_holds_once_without_catch_up() {
    for low in [false, true] {
        let rows = [26, 10, 111, 112, 17].map(|key| Row {
            key,
            ms: 500,
            hold: key != 17,
            on: true,
        });
        let mut e = Engine::default();
        let mut s = Receiver::default();
        e.start_mode(rows, 1000, 0, low);
        for _ in 0..100 {
            s.events.clear();
            s.focus = true;
            s.t += 9000;
            assert!(e.tick(&mut s, 1000).0);
            e.tick(&mut s, 1000);
            for k in [26, 10, 111, 112] {
                assert_eq!(
                    s.events.iter().filter(|&&ev| ev == (k, Kind::Down)).count(),
                    1
                );
            }
            assert!(
                s.events
                    .iter()
                    .filter(|(_, kind)| *kind == Kind::Pair)
                    .count()
                    <= 1
            );
            s.focus = false;
            e.pause();
            s.reject_up = true;
            for _ in 0..3 {
                assert!(!e.release(&mut s));
            }
            assert!(e.release_error());
            s.reject_up = false;
            assert!(e.release(&mut s));
            assert!(e.clean());
            assert!(!e.tick(&mut s, 1000).0);
            for k in [26, 10, 111, 112] {
                assert_eq!(
                    s.events.iter().filter(|&&ev| ev == (k, Kind::Up)).count(),
                    1
                );
            }
        }
    }
}

#[test]
fn split_pair_release_must_not_replay_the_same_tick() {
    let (mut e, mut s) = setup(1, 1_000);
    e.start([e.rows[0]], 1000, 0);
    s.reject_up = true;
    s.result = Some(1);
    let retry = step(&mut e, &mut s, 1000);
    assert!(!e.clean());
    assert_eq!(s.events, [(0, Kind::Pair)]);
    s.reject_up = false;
    assert_eq!(step(&mut e, &mut s, retry), 2000);
    assert_eq!(s.events, [(0, Kind::Up)]);
    assert!(e.clean());
}

#[test]
fn stall_matrix_drops_backlogs_without_releasing_owned_holds() {
    for n in [1, 5, 10, 15] {
        for ms in [
            50, 100, 250, 399, 400, 401, 499, 500, 501, 750, 999, 1000, 1001, 1500, 2000, 5000,
            10000, 30000, 60000,
        ] {
            for low in [false, true] {
                for shape in 0..4 {
                    let (mut e, mut s) = setup(n, 1000);
                    let mut rows = e.rows;
                    for (i, r) in rows.iter_mut().take(n).enumerate() {
                        match shape {
                            1 => r.ms = 400 + i as u32 * 125,
                            2 => r.key = i % 2,
                            3 => r.hold = i == 0,
                            _ => {}
                        }
                    }
                    let active = &rows[..n];
                    e.start_mode(active, 1000, 0, low);
                    let mut due = step(&mut e, &mut s, 0);
                    let mut prev = [None; KEYS.len()];
                    let mut last = None;
                    let mut pause = false;
                    for _ in 0..100 {
                        let mut at = due;
                        if !pause && at >= 4000 {
                            at += ms;
                            pause = true;
                        }
                        due = step(&mut e, &mut s, at);
                        assert!(due > at);
                        let mut seen = 0u128;
                        for &(k, kind) in &s.events {
                            if kind == Kind::Down {
                                assert!(at == 0);
                                continue;
                            }
                            assert_eq!(kind, Kind::Pair);
                            assert_eq!(seen & (1 << k), 0);
                            seen |= 1 << k;
                            if let Some(p) = prev[k] {
                                let floor = if low { 400 } else { i64::from(rows[k].ms) / 2 };
                                assert!(at - p >= floor, "{at} {p} {n} {ms} {low} {shape}");
                            }
                            if low && let Some(p) = last {
                                assert!(at - p >= 30)
                            }
                            prev[k] = Some(at);
                            last = Some(at);
                        }
                    }
                    assert!(pause);
                    assert_eq!(e.held[0], shape == 3);
                    e.enabled = false;
                    assert!(e.release(&mut s) && e.clean());
                }
            }
        }
    }
}

#[test]
fn a_missed_cycle_starts_a_fresh_period() {
    for ms in [1000, 1450, 30000, 60400] {
        let mut c = Clock::new(0, 1000, 1000);
        c.advance(1000 + ms);
        assert_eq!(c.due, 2000 + ms);
    }
    let mut c = Clock::new(-1000, 1000, 1000);
    c.advance(i64::MAX);
    assert_eq!(c.due, i64::MAX);
}

#[test]
fn delayed_send_completion_consumes_only_one_slot() {
    // Pause the sink inside the system call. Completion is later than the
    // scheduling decision, even when there was no lateness at dispatch.
    struct Slow(i64, i64);
    impl Sink for Slow {
        fn eligible(&mut self, _: bool) -> bool {
            true
        }
        fn now(&self) -> i64 {
            self.0
        }
        fn send(&mut self, _: usize, kind: Kind) -> u32 {
            assert_eq!(kind, Kind::Pair);
            self.0 += self.1;
            2
        }
    }
    for delay in [0, 499, 500, 501, 999, 1000, 1001, 5119, 60000] {
        let (mut engine, _) = setup(1, 1000);
        let rows = engine.rows;
        engine.start(&rows[..1], 1000, 0);
        let mut sink = Slow(1000, delay);
        let next = engine.tick(&mut sink, 1000).1.unwrap();
        assert_eq!(
            next - sink.now(),
            if delay > 500 { 1000 } else { 1000 - delay }
        );
    }
}

#[test]
fn failed_hold_releases_do_not_transfer_to_a_new_session() {
    for key in [1, 26, 111, 112, 113] {
        let (mut e, mut s) = setup(1, 1000);
        let mut row = e.rows[0];
        row.key = key;
        row.hold = true;
        e.start([row], 1000, 0);
        step(&mut e, &mut s, 0);
        assert_eq!(s.events, [(key, Kind::Down)]);
        e.enabled = false;
        s.reject_up = true;
        for attempt in 1..=15 {
            step(&mut e, &mut s, attempt * 200);
            assert!(!e.clean() && s.events.is_empty());
            e.start([Row { key: 9, ..row }], 1000, attempt * 200);
            assert!(!e.enabled);
        }
        s.reject_up = false;
        assert!(e.release(&mut s));
        assert!(e.release(&mut s));
        assert_eq!(s.events, [(key, Kind::Up)]);
    }
}
