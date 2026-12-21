use super::*;
use windows_sys::Win32::UI::Input::*;
const TAG: usize = 0x544b4333;
fn event(key: usize, up: bool) -> INPUT {
    let mut ev: INPUT = unsafe { zeroed() };
    let vk = KEYS[key].1;
    if key < 111 {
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
            114 => (128, 256, 1),
            115 => (128, 256, 2),
            116 => (2048, 0, 120),
            _ => (2048, 0, (-120i32) as u32),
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
impl Sink for processes::Target {
    fn now(&self) -> i64 {
        counter()
    }
    fn eligible(&mut self, mouse: bool) -> bool {
        self.accepts(mouse)
    }
    fn send(&mut self, key: usize, kind: Kind) -> u32 {
        if kind != Kind::Up && !self.accepts(key >= 111) {
            return 0;
        }
        let inputs = [event(key, kind == Kind::Up), event(key, true)];
        unsafe {
            let wanted = if kind == Kind::Pair { 2 } else { 1 };
            // SendInput can fail without setting a Win32 error (e.g. UIPI).
            SetLastError(0);
            let n = SendInput(wanted, inputs.as_ptr(), size_of::<INPUT>() as i32);
            if n != wanted {
                self.io.failure(
                    if n == 0 {
                        diagnostics::INPUT
                    } else {
                        diagnostics::PARTIAL
                    },
                    GetLastError(),
                );
            } else if kind != Kind::Up {
                self.io.sent += 1;
            }
            n
        }
    }
}
#[derive(Default)]
pub struct Hotkey {
    vk: u16,
    registered: bool,
    usage: u16,
    held: bool,
    pub polling: bool,
}
impl Hotkey {
    pub fn method(&self, en: bool) -> &'static str {
        if self.registered {
            "RegisterHotKey"
        } else if self.usage != 0 {
            "Raw Input"
        } else if self.polling {
            if en {
                "Polling · 25 ms"
            } else {
                "Опрос · 25 мс"
            }
        } else if en {
            "Unavailable"
        } else {
            "Недоступен"
        }
    }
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
            KillTimer(h, 8);
            *self = Self::default();
        }
    }
    pub fn set(&mut self, h: HWND, index: usize) {
        unsafe {
            self.clear(h);
            self.vk = HOT[index].1;
            if (0x70..=0x87).contains(&self.vk)
                && RegisterHotKey(h, 33, MOD_NOREPEAT, self.vk as u32) != 0
            {
                self.registered = true;
                return;
            }
            self.held = GetAsyncKeyState(self.vk as i32) < 0;
            let d = RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: if self.vk <= 6 { 2 } else { 6 },
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: h,
            };
            if RegisterRawInputDevices(&d, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 {
                self.usage = d.usUsage;
            } else {
                self.polling = SetTimer(h, 8, 25, None) != 0;
            }
        }
    }
    pub fn registered(&self, l: LPARAM) -> bool {
        self.registered && ((l >> 16) as u16) == self.vk
    }
    fn edge(&mut self, down: bool) -> bool {
        let start = down && !self.held;
        self.held = down;
        start
    }
    pub fn poll(&mut self) -> bool {
        self.polling && self.edge(unsafe { GetAsyncKeyState(self.vk as i32) } < 0)
    }
    fn mouse(&mut self, flags: u16, extra: u32) -> bool {
        if flags == 0 || extra == TAG as u32 {
            return false;
        }
        let mask = match self.vk {
            4 => 16,
            5 => 64,
            6 => 256,
            _ => return false,
        };
        let fired = flags & mask != 0 && self.edge(true);
        if flags & (mask << 1) != 0 {
            self.edge(false);
        }
        fired
    }
    pub fn raw(&mut self, l: LPARAM) -> bool {
        unsafe {
            if self.usage == 0 {
                return false;
            }
            let mut raw: RAWINPUT = zeroed();
            let mut n = size_of::<RAWINPUT>() as u32;
            if GetRawInputData(
                l as HRAWINPUT,
                RID_INPUT,
                (&mut raw as *mut RAWINPUT).cast(),
                &mut n,
                size_of::<RAWINPUTHEADER>() as u32,
            ) == u32::MAX
            {
                return false;
            }
            if raw.header.dwType == RIM_TYPEMOUSE && self.usage == 2 {
                let m = raw.data.mouse;
                let flags = m.Anonymous.Anonymous.usButtonFlags;
                return self.mouse(flags, m.ulExtraInformation);
            }
            if raw.header.dwType == RIM_TYPEKEYBOARD && self.usage == 6 {
                let k = raw.data.keyboard;
                if k.VKey == self.vk && k.ExtraInformation != TAG as u32 {
                    return self.edge(k.Flags & 1 == 0);
                }
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges_and_ignored_motion() {
        for (v, mask) in [(4, 16), (5, 64), (6, 256)] {
            let mut h = Hotkey {
                vk: v,
                ..Default::default()
            };
            for _ in 0..8000 {
                assert!(!h.mouse(0, 0));
            }
            assert!(!h.mouse(mask, TAG as u32));
            assert!(h.mouse(mask, 0));
            assert!(!h.mouse(mask, 0));
            assert!(!h.mouse(mask << 1, 0));
            assert!(h.mouse(mask | (mask << 1), 0));
            assert!(!h.held);
        }
    }
    #[test]
    fn all_event_formats() {
        for (i, (_, vk)) in KEYS.iter().enumerate() {
            let down = event(i, false);
            let up = event(i, true);
            unsafe {
                if i < 111 {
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
                    if i < 116 {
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
