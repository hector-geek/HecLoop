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

// A second auto-reset event handles a failed primary signal immediately.
// The engine also bounds its wait in case neither event can be signalled.
pub struct Wake(Signal, Signal);
impl Wake {
    pub fn new() -> Option<Self> {
        Some(Self(Signal::new()?, Signal::new()?))
    }
    pub fn handles(&self) -> [HANDLE; 2] {
        [self.0.raw(), self.1.raw()]
    }
    pub fn wake(&self) -> bool {
        Self::notify(self.handles())
    }
    pub fn notify(events: [HANDLE; 2]) -> bool {
        events
            .into_iter()
            .any(|h| !h.is_null() && unsafe { SetEvent(h) } != 0)
    }
    pub fn wait(&self, timeout: u32) -> u32 {
        unsafe { WaitForMultipleObjects(2, self.handles().as_ptr(), 0, timeout) }
    }
}
#[test]
fn secondary_signal_wakes_an_idle_wait() {
    let e = Wake::new().unwrap();
    assert!(e.wake());
    assert_eq!(e.wait(20), WAIT_OBJECT_0);
    let mut handles = e.handles();
    // A read-only duplicate is valid for waiting but cannot be signalled.
    unsafe {
        let mut read = null_mut();
        let process = GetCurrentProcess();
        assert_ne!(
            DuplicateHandle(process, handles[0], process, &mut read, 0x100000, 0, 0),
            0
        );
        let read = Handle::new(read).unwrap();
        handles[0] = read.0;
        assert!(Wake::notify(handles));
        assert_eq!(e.wait(20), 1);
        assert_eq!(e.wait(0), WAIT_TIMEOUT);
        assert!(!Wake::notify([read.0; 2]));
    }
}
