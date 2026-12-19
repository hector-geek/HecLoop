use super::*;
pub fn wide(x: &str) -> Vec<u16> {
    x.encode_utf16().chain([0]).collect()
}
pub fn text(v: &[u16]) -> String {
    String::from_utf16_lossy(v.split(|&c| c == 0).next().unwrap_or(v))
}
pub struct Handle(pub HANDLE);
impl Handle {
    pub fn new(h: HANDLE) -> Option<Self> {
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            None
        } else {
            Some(Self(h))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
// Only kernel events are shared across threads, not HWNDs or drawing handles.
pub struct Signal(Handle);
unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}
impl Signal {
    pub fn new() -> Option<Self> {
        Some(Self(Handle::new(unsafe {
            CreateEventW(null(), 0, 0, null())
        })?))
    }
    pub fn wake(&self) {
        unsafe {
            SetEvent(self.0.0);
        }
    }
    pub fn raw(&self) -> HANDLE {
        self.0.0
    }
}
pub struct Icon(pub HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.0);
        }
    }
}
pub fn id(h: HWND) -> u32 {
    let mut pid = 0;
    if !h.is_null() {
        unsafe {
            GetWindowThreadProcessId(h, &mut pid);
        }
    }
    pid
}
pub fn counter() -> i64 {
    let mut t = 0;
    unsafe {
        QueryPerformanceCounter(&mut t);
    }
    t
}
pub fn frequency() -> i64 {
    let mut t = 0;
    unsafe {
        QueryPerformanceFrequency(&mut t);
    }
    t
}
