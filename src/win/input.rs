use super::*;
use windows_sys::Win32::UI::Input::*;
const TAG: usize = 0x544b4333;
fn event(key: usize, up: bool) -> INPUT {
    let mut ev: INPUT = unsafe { zeroed() };
    let vk = KEYS[key].1;
    if !is_mouse(key) {
        ev.r#type = INPUT_KEYBOARD;
        let ext = matches!(vk,0x21..=0x28|0x2c..=0x2e|0x5b..=0x5d|0x6f|0x90);
        ev.Anonymous.ki = KEYBDINPUT {
            wVk: vk,
            wScan: 0,
            dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }
                | if ext { KEYEVENTF_EXTENDEDKEY } else { 0 },
            time: 0,
            dwExtraInfo: TAG,
        };
    } else {
        let (down, release, data) = match key {
            111 => (2, 4, 0),
            112 => (8, 16, 0),
            113 => (32, 64, 0),
            116 => (MOUSEEVENTF_WHEEL, 0, WHEEL_DELTA),
            117 => (MOUSEEVENTF_WHEEL, 0, (-(WHEEL_DELTA as i32)) as u32),
            // Retired side-button IDs are readable but have no output mapping.
            _ => (0, 0, 0),
        };
        ev.r#type = INPUT_MOUSE;
        ev.Anonymous.mi = MOUSEINPUT {
            dx: 0,
            dy: 0,
            dwFlags: if up { release } else { down },
            mouseData: data,
            time: 0,
            dwExtraInfo: TAG,
        };
    }
    ev
}
// Never take ownership of an input that was down before this attempt.
// Wheels have no down state. Releases of our own inputs bypass this guard.
fn occupied(key: usize, kind: Kind, down: impl FnOnce(i32) -> bool) -> bool {
    matches!(kind, Kind::Pair | Kind::Down) && down(KEYS[key].1.into())
}
impl Sink for processes::Target {
    fn now(&self) -> i64 {
        counter()
    }
    fn eligible(&mut self, mouse: bool) -> bool {
        self.session.as_ref().is_none_or(|(current, session)| {
            current.load(std::sync::atomic::Ordering::Acquire) == *session
        }) && self.accepts(mouse)
    }
    fn attempt(&mut self, key: usize, kind: Kind) -> Option<u32> {
        self.attempt_before(key, kind, i64::MAX)
    }
    fn attempt_before(&mut self, key: usize, kind: Kind, expiry: i64) -> Option<u32> {
        if occupied(key, kind, |vk| unsafe { GetAsyncKeyState(vk) < 0 })
            || !self.accepts(is_mouse(key))
            || (expiry != i64::MAX && counter() >= expiry)
            || self.session.as_ref().is_some_and(|(current, session)| {
                current.load(std::sync::atomic::Ordering::Acquire) != *session
            })
        {
            return None;
        }
        Some(self.send(key, kind))
    }
    fn send(&mut self, key: usize, kind: Kind) -> u32 {
        let inputs = [event(key, kind == Kind::Up), event(key, true)];
        unsafe {
            let wanted = if kind == Kind::Pair { 2 } else { 1 };
            // The engine handles partial pairs and retries failed releases.
            SendInput(wanted, inputs.as_ptr(), size_of::<INPUT>() as i32)
        }
    }
}
// RAWINPUT packets carry the message timestamp. The low 32 bits wrap
// after 49 days, so compare elapsed ticks rather than absolute times.
#[derive(Default)]
struct Gesture {
    last: Option<u32>,
    partial: i32,
    consumed: bool,
}
impl Gesture {
    fn feed(&mut self, source: Source, delta: i16, now: u32, in_ui: bool) -> bool {
        if delta == 0 {
            return false;
        }
        if self.last.is_none_or(|t| now.wrapping_sub(t) >= 200) {
            *self = Self::default();
        }
        self.last = Some(now);
        self.consumed |= in_ui;
        if self.consumed {
            return false;
        }
        if (source == Source::WheelUp) != (delta > 0) {
            self.partial = 0;
            return false;
        }
        self.partial += i32::from(delta).abs();
        self.consumed = self.partial >= WHEEL_DELTA as i32;
        self.consumed
    }
}

// With Num Lock off the keypad emits unextended navigation codes.
// Dedicated navigation keys carry E0. The centre key becomes VK_CLEAR.
fn physical_key(vk: u16, flags: u16) -> u16 {
    if flags & RI_KEY_E0 as u16 != 0 {
        return vk;
    }
    match vk {
        VK_INSERT => VK_NUMPAD0,
        VK_END => VK_NUMPAD1,
        VK_DOWN => VK_NUMPAD2,
        VK_NEXT => VK_NUMPAD3,
        VK_LEFT => VK_NUMPAD4,
        VK_CLEAR => VK_NUMPAD5,
        VK_RIGHT => VK_NUMPAD6,
        VK_HOME => VK_NUMPAD7,
        VK_UP => VK_NUMPAD8,
        VK_PRIOR => VK_NUMPAD9,
        VK_DELETE => VK_DECIMAL,
        _ => vk,
    }
}
fn over_app() -> bool {
    unsafe {
        let pos = GetMessagePos();
        let pt = POINT {
            x: pos as i16 as i32,
            y: (pos >> 16) as i16 as i32,
        };
        let ours = |point| {
            let mut pid = 0;
            let h = WindowFromPoint(point);
            h.is_null()
                || GetWindowThreadProcessId(h, &mut pid) == 0
                || pid == GetCurrentProcessId()
        };
        // Raw mouse packets do not contain desktop coordinates. Also check
        // the live pointer if it moved while the packet was queued.
        let mut live = pt;
        ours(pt)
            || GetCursorPos(&mut live) == 0
            || ((pt.x != live.x || pt.y != live.y) && ours(live))
    }
}
#[derive(Default)]
pub struct Hotkey {
    source: Option<Source>,
    registered: bool,
    usage: u16,
    held: bool,
    polling: bool,
    gesture: Gesture,
}
impl Hotkey {
    pub fn clear(&mut self, h: HWND) {
        unsafe {
            if self.registered {
                UnregisterHotKey(h, 33);
            }
            if self.usage != 0 {
                let device = RAWINPUTDEVICE {
                    usUsagePage: 1,
                    usUsage: self.usage,
                    dwFlags: RIDEV_REMOVE,
                    hwndTarget: null_mut(),
                };
                RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32);
            }
            if self.polling {
                KillTimer(h, 8);
            }
        }
        *self = Self::default();
    }
    pub fn available(&self) -> bool {
        self.registered || self.usage != 0 || self.polling
    }
    pub fn set(&mut self, h: HWND, index: usize) {
        // Preserve held state and wheel gesture across unrelated profile edits.
        if self.available()
            && Catalog::Activation.supports(index)
            && self.source == Catalog::Activation.source(index)
        {
            return;
        }
        self.clear(h);
        if !Catalog::Activation.supports(index) {
            return;
        }
        self.source = Catalog::Activation.source(index);
        let Some(source) = self.source else { return };
        unsafe {
            if let Source::Keyboard(vk @ VK_F1..=VK_F11) = source {
                self.registered = RegisterHotKey(h, 33, MOD_NOREPEAT, vk as u32) != 0;
                if self.registered || GetLastError() == ERROR_HOTKEY_ALREADY_REGISTERED {
                    return;
                }
            }
            let usage = if matches!(source, Source::Keyboard(_)) {
                6
            } else {
                2
            };
            if let Source::Keyboard(vk) | Source::Button(vk) = source {
                self.held = GetAsyncKeyState(vk as i32) < 0;
            }
            let device = RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: usage,
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: h,
            };
            if RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 {
                self.usage = usage;
            } else if matches!(
                source,
                Source::Button(_) | Source::Keyboard(VK_SCROLL | VK_PAUSE | VK_F1..=VK_F11)
            ) {
                // Polling cannot identify wheel direction or separate keypad keys.
                self.polling = SetTimer(h, 8, 25, None) != 0;
            }
        }
    }
    pub fn registered(&self, l: LPARAM) -> bool {
        self.registered && self.source == Some(Source::Keyboard((l >> 16) as u16))
    }
    pub fn owns_key(&self, vk: u16, extended: bool) -> bool {
        let flags = if extended { RI_KEY_E0 as u16 } else { 0 };
        self.available() && self.source == Some(Source::Keyboard(physical_key(vk, flags)))
    }
    fn edge(&mut self, down: bool) -> bool {
        let start = down && !self.held;
        self.held = down;
        start
    }
    pub fn poll(&mut self) -> bool {
        if self.polling
            && let Some(Source::Keyboard(vk) | Source::Button(vk)) = self.source
        {
            return self.edge(unsafe { GetAsyncKeyState(vk as i32) } < 0);
        }
        false
    }
    fn keyboard(&mut self, vk: u16, flags: u16, extra: u32) -> bool {
        extra != TAG as u32
            && self.source == Some(Source::Keyboard(physical_key(vk, flags)))
            && self.edge(flags & RI_KEY_BREAK as u16 == 0)
    }
    fn mouse(
        &mut self,
        flags: u16,
        data: u16,
        extra: u32,
        when: u32,
        in_ui: impl FnOnce() -> bool,
    ) -> bool {
        if flags == 0 || extra == TAG as u32 {
            return false;
        }
        match self.source {
            Some(source @ (Source::WheelUp | Source::WheelDown))
                if flags & RI_MOUSE_WHEEL as u16 != 0 =>
            {
                self.gesture.feed(source, data as i16, when, in_ui())
            }
            Some(Source::Button(4)) => {
                let fired = flags & RI_MOUSE_MIDDLE_BUTTON_DOWN as u16 != 0 && self.edge(true);
                if flags & RI_MOUSE_MIDDLE_BUTTON_UP as u16 != 0 {
                    self.edge(false);
                }
                fired
            }
            _ => false,
        }
    }
    pub fn raw(&mut self, l: LPARAM, editing: bool) -> bool {
        unsafe {
            if self.usage == 0 {
                return false;
            }
            let mut raw: RAWINPUT = zeroed();
            let mut n = size_of::<RAWINPUT>() as u32;
            let bytes = GetRawInputData(
                l as HRAWINPUT,
                RID_INPUT,
                (&mut raw as *mut RAWINPUT).cast(),
                &mut n,
                size_of::<RAWINPUTHEADER>() as u32,
            );
            if bytes == u32::MAX || bytes < size_of::<RAWINPUTHEADER>() as u32 {
                return false;
            }
            match (raw.header.dwType, self.usage) {
                (RIM_TYPEMOUSE, 2) => {
                    let m = raw.data.mouse;
                    let buttons = m.Anonymous.Anonymous;
                    if buttons.usButtonFlags == 0 {
                        return false;
                    }
                    self.mouse(
                        buttons.usButtonFlags,
                        buttons.usButtonData,
                        m.ulExtraInformation,
                        GetMessageTime() as u32,
                        || editing || over_app(),
                    )
                }
                (RIM_TYPEKEYBOARD, 6) => {
                    let k = raw.data.keyboard;
                    self.keyboard(k.VKey, k.Flags, k.ExtraInformation)
                }
                _ => false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn occupied_inputs_are_not_claimed_or_released() {
        for key in [1, 111, 112, 113] {
            for kind in [Kind::Pair, Kind::Down] {
                assert!(occupied(key, kind, |vk| vk == KEYS[key].1 as i32));
                assert!(!occupied(key, kind, |_| false));
            }
            assert!(!occupied(key, Kind::Up, |_| panic!()));
        }
        assert!(!occupied(116, Kind::Wheel, |_| panic!()));
    }
    #[test]
    fn edges_and_ignored_motion() {
        let mut h = Hotkey {
            source: Some(Source::Button(4)),
            ..Default::default()
        };
        let mask = RI_MOUSE_MIDDLE_BUTTON_DOWN as u16;
        for _ in 0..8000 {
            assert!(!h.mouse(0, 0, 0, 0, || panic!()));
        }
        assert!(!h.mouse(mask, 0, TAG as u32, 0, || false));
        assert!(h.mouse(mask, 0, 0, 0, || false));
        assert!(!h.mouse(mask, 0, 0, 0, || false));
        assert!(!h.mouse(mask << 1, 0, 0, 0, || false));
        assert!(h.mouse(mask | (mask << 1), 0, 0, 0, || false));
        assert!(!h.held);
        for id in [107, 108] {
            assert!(!Catalog::Activation.supports(id));
        }
    }
    #[test]
    fn signed_wheel_packets_and_gesture_boundaries() {
        for (source, sign) in [(Source::WheelUp, 1i16), (Source::WheelDown, -1i16)] {
            let mut h = Hotkey {
                source: Some(source),
                ..Default::default()
            };
            let mut wheel = |v: i16, t: u32, ui: bool, tag: usize| {
                h.mouse(
                    RI_MOUSE_WHEEL as u16,
                    (v * sign) as u16,
                    tag as u32,
                    t,
                    || ui,
                )
            };
            assert!(!wheel(120, 0, false, TAG));
            assert!(!wheel(-120, 1, false, 0));
            assert!(!wheel(0, 2, false, 0));
            assert!(wheel(120, 3, false, 0));
            for ms in 4..2004 {
                assert!(!wheel(360, ms, false, 0));
            }
            assert!(!wheel(-120, 2004, false, 0));
            assert!(!wheel(120, 2203, false, 0));
            assert!(wheel(240, 2403, false, 0));
            assert!(!wheel(60, 2700, false, 0));
            assert!(!wheel(-30, 2710, false, 0));
            assert!(!wheel(60, 2720, false, 0));
            assert!(!wheel(60, 3000, false, 0));
            assert!(!wheel(30, 3010, false, 0));
            assert!(wheel(30, 3020, false, 0));
            assert!(!wheel(120, 3321, true, 0));
            assert!(!wheel(120, 3322, false, 0));
            assert!(wheel(120, 3550, false, 0));
            assert!(!h.mouse(RI_MOUSE_HWHEEL as u16, 120, 0, 4000, || panic!()));
            h.gesture = Gesture::default();
            assert!(!h.gesture.feed(source, sign * 60, u32::MAX - 10, false));
            assert!(h.gesture.feed(source, sign * 60, 5, false));
            h.gesture = Gesture::default();
            assert!(h.gesture.feed(source, sign * 120, 6, false));
        }
        assert!(Gesture::default().feed(Source::WheelDown, i16::MIN, 0, false));
    }
    #[test]
    fn keypad_and_navigation_have_distinct_edges() {
        for (nav, pad) in [
            (VK_INSERT, VK_NUMPAD0),
            (VK_END, VK_NUMPAD1),
            (VK_DOWN, VK_NUMPAD2),
            (VK_NEXT, VK_NUMPAD3),
            (VK_LEFT, VK_NUMPAD4),
            (VK_CLEAR, VK_NUMPAD5),
            (VK_RIGHT, VK_NUMPAD6),
            (VK_HOME, VK_NUMPAD7),
            (VK_UP, VK_NUMPAD8),
            (VK_PRIOR, VK_NUMPAD9),
            (VK_DELETE, VK_DECIMAL),
        ] {
            assert_eq!(physical_key(nav, RI_KEY_E0 as u16), nav);
            assert_eq!(physical_key(nav, 0), pad);
            assert_eq!(physical_key(pad, 0), pad);
        }
        for &id in &ACTIVATIONS {
            if let Some(source @ Source::Keyboard(vk)) = Catalog::Activation.source(id) {
                let mut h = Hotkey {
                    source: Some(source),
                    ..Default::default()
                };
                let flags = if (70..=75).contains(&id) {
                    RI_KEY_E0 as u16
                } else {
                    0
                };
                assert!(!h.keyboard(vk, flags, TAG as u32));
                assert!(h.keyboard(vk, flags, 0));
                assert!(!h.keyboard(vk, flags, 0));
                assert!(!h.keyboard(vk, flags | RI_KEY_BREAK as u16, 0));
                assert!(h.keyboard(vk, flags, 0));
            }
        }
    }
    #[test]
    fn all_event_formats() {
        for (i, (_, vk)) in KEYS.iter().enumerate() {
            let down = event(i, false);
            let up = event(i, true);
            unsafe {
                if !is_mouse(i) {
                    assert_eq!(down.r#type, INPUT_KEYBOARD);
                    assert_eq!(down.Anonymous.ki.wVk, *vk);
                    assert_eq!(down.Anonymous.ki.dwExtraInfo, TAG);
                    assert_eq!(
                        up.Anonymous.ki.dwFlags,
                        down.Anonymous.ki.dwFlags | KEYEVENTF_KEYUP
                    );
                } else {
                    assert_eq!(down.r#type, INPUT_MOUSE);
                    assert_eq!(down.Anonymous.mi.dwExtraInfo, TAG);
                    if matches!(i, 114 | 115) {
                        assert_eq!(down.Anonymous.mi.dwFlags | up.Anonymous.mi.dwFlags, 0);
                    } else if !is_wheel(i) {
                        assert_ne!(down.Anonymous.mi.dwFlags, 0);
                        assert_eq!(down.Anonymous.mi.dwFlags * 2, up.Anonymous.mi.dwFlags);
                    } else {
                        assert_eq!(
                            down.Anonymous.mi.mouseData as i32,
                            if i == 116 { 120 } else { -120 }
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn unchanged_activation_preserves_a_held_button() {
    let mut key = Hotkey {
        source: Catalog::Activation.source(MIDDLE),
        usage: 2,
        held: true,
        ..Default::default()
    };
    key.set(null_mut(), MIDDLE);
    assert!(key.held && key.available());
}

#[test]
fn wheel_gestures_use_message_time_across_wraparound() {
    for (source, delta) in [(Source::WheelUp, 120), (Source::WheelDown, -120)] {
        for gap in [
            100, 150, 175, 190, 195, 198, 199, 200, 201, 202, 205, 210, 225, 250, 300,
        ] {
            for n in 0..100 {
                let mut gesture = Gesture::default();
                let t = u32::MAX - n;
                assert!(gesture.feed(source, delta, t, false));
                assert_eq!(
                    gesture.feed(source, delta, t.wrapping_add(gap), false),
                    gap >= 200
                );
                let t = t.wrapping_add(gap + 300);
                assert!(!gesture.feed(source, delta, t, true));
                assert!(!gesture.feed(source, delta, t.wrapping_add(199), false));
                assert!(!gesture.feed(source, -delta, t.wrapping_add(450), false));
                assert!(gesture.feed(source, delta, t.wrapping_add(750), false));
            }
        }
    }
}
