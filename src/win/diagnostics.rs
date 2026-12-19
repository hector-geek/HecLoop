use super::*;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};

// Owned by the worker. Count successful actions at the SendInput boundary,
// including initial holds but excluding release events and partial pairs.
#[derive(Default, Clone, Copy)]
pub struct Io {
    pub sent: u64,
    pub errors: u64,
    last: u64,
}
pub const INPUT: u64 = 1;
pub const PARTIAL: u64 = 2;
pub const ARM: u64 = 3;
pub const WAIT: u64 = 4;
impl Io {
    pub fn failure(&mut self, op: u64, code: u32) {
        self.errors += 1;
        self.last = (op << 32) | code as u64;
    }
}
pub const STANDARD: u8 = 1;
pub const PRECISE: u8 = 2;
pub const TIMEOUT: u8 = 3;
pub const FAILED: u8 = 4;
pub const ARMED: u8 = 8;
#[derive(Default)]
pub struct Stats {
    wakes: AtomicU64,
    sent: AtomicU64,
    errors: AtomicU64,
    last: AtomicU64,
    timer: AtomicU8,
}
#[derive(Default, Copy, Clone)]
pub struct Snapshot {
    pub wakes: u64,
    pub sent: u64,
    pub errors: u64,
    last: u64,
    timer: u8,
}
impl Stats {
    pub fn record(&self, io: &Io, timer: u8) {
        self.wakes.fetch_add(1, Relaxed);
        self.sent.store(io.sent, Relaxed);
        if io.errors != self.errors.load(Relaxed) {
            self.last.store(io.last, Relaxed);
            self.errors
                .store(io.errors, std::sync::atomic::Ordering::Release);
        }
        self.timer.store(timer, Relaxed);
    }
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            wakes: self.wakes.load(Relaxed),
            sent: self.sent.load(Relaxed),
            errors: self.errors.load(std::sync::atomic::Ordering::Acquire),
            last: self.last.load(Relaxed),
            timer: self.timer.load(Relaxed),
        }
    }
}
impl Snapshot {
    pub fn timer(&self, en: bool) -> String {
        let l = |ru: &'static str, us: &'static str| if en { us } else { ru };
        let name = match self.timer & !ARMED {
            PRECISE => l("Высокоточный", "High resolution"),
            STANDARD => l("Обычный", "Standard"),
            TIMEOUT => l("Тайм-аут", "Wait timeout"),
            FAILED => return l("Ошибка ожидания", "Wait failed").into(),
            _ => return l("Инициализация", "Starting").into(),
        };
        let state = if self.timer & ARMED != 0 {
            l("активен", "armed")
        } else {
            l("простой", "idle")
        };
        format!("{name} · {state}")
    }
    pub fn error(&self, en: bool) -> String {
        let op = match self.last >> 32 {
            INPUT => "SendInput",
            PARTIAL => {
                if en {
                    "Partial input"
                } else {
                    "Часть ввода"
                }
            }
            ARM => "SetWaitableTimer",
            WAIT => "WaitForMultipleObjects",
            _ => return if en { "None".into() } else { "Нет".into() },
        };
        let code = self.last as u32;
        if code == 0 {
            format!("{} · {}", op, if en { "no code" } else { "без кода" })
        } else {
            format!("{op} · {code}")
        }
    }
}
// Win32 takes ownership of the movable allocation only on a successful copy.
pub fn copy(h: HWND, s: &str) -> bool {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    unsafe {
        let words = wide(s);
        let data = GlobalAlloc(GMEM_MOVEABLE, words.len() * 2);
        if data.is_null() {
            return false;
        }
        let dest = GlobalLock(data) as *mut u16;
        if dest.is_null() {
            GlobalFree(data);
            return false;
        }
        std::ptr::copy_nonoverlapping(words.as_ptr(), dest, words.len());
        GlobalUnlock(data);
        let mut ok = false;
        if OpenClipboard(h) != 0 {
            ok = EmptyClipboard() != 0 && !SetClipboardData(13, data).is_null();
            CloseClipboard();
        }
        if !ok {
            GlobalFree(data);
        }
        ok
    }
}
#[test]
fn session_diagnostics() {
    let mut io = Io::default();
    let stats = Stats::default();
    stats.record(&io, PRECISE);
    assert_eq!(stats.snapshot().timer(false), "Высокоточный · простой");
    io.sent = 23;
    io.failure(PARTIAL, 0);
    io.failure(INPUT, 5);
    stats.record(&io, TIMEOUT | ARMED);
    let s = stats.snapshot();
    assert_eq!((s.wakes, s.errors, s.sent), (2, 2, 23));
    assert_eq!(s.error(true), "SendInput · 5");
    assert_eq!(s.timer(true), "Wait timeout · armed");
}
