// Foreground-only timing receiver. No hooks, global input, or registry writes.
#[cfg(not(windows))]
fn main() {
    println!("Windows only");
}
#[cfg(windows)]
fn main() {
    use std::{
        cell::RefCell,
        mem::{size_of, zeroed},
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Performance::*},
        UI::WindowsAndMessaging::*,
    };
    thread_local! {static STAMPS:RefCell<Vec<i64>>=RefCell::new(Vec::with_capacity(200_000));}
    unsafe extern "system" fn events(h: HWND, m: u32, w: usize, l: isize) -> isize {
        unsafe {
            if m == WM_KEYDOWN && w == 49 {
                let mut t = 0;
                QueryPerformanceCounter(&mut t);
                STAMPS.with(|q| {
                    let mut v = q.borrow_mut();
                    if v.len() < v.capacity() {
                        v.push(t);
                    }
                });
                return 0;
            }
            if m == WM_DESTROY {
                PostQuitMessage(0);
                return 0;
            }
            DefWindowProcW(h, m, w, l)
        }
    }
    let period = std::env::args()
        .nth(1)
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(10)
        .clamp(1, 600000) as f64;
    unsafe {
        let name: Vec<u16> = "HecLoop Meter\0".encode_utf16().collect();
        let title: Vec<u16> =
            format!("Meter · 1 / {period} ms · keep in foreground · close for results\0")
                .encode_utf16()
                .collect();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            hInstance: GetModuleHandleW(null()),
            lpfnWndProc: Some(events),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: name.as_ptr(),
            hbrBackground: 6 as _,
            ..zeroed()
        };
        assert_ne!(RegisterClassExW(&class), 0);
        let hwnd = CreateWindowExW(
            0,
            name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            610,
            170,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        assert!(!hwnd.is_null());
        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let mut hz = 0;
        QueryPerformanceFrequency(&mut hz);
        STAMPS.with(|q| {
            let q = q.borrow();
            if q.len() < 2 {
                println!("Not enough events");
                return;
            }
            let intervals: Vec<_> = q
                .windows(2)
                .map(|s| (s[1] - s[0]) as f64 * 1000. / hz as f64)
                .collect();
            let resumed: Vec<_> = intervals
                .windows(2)
                .filter(|pair| pair[0] > period * 2.)
                .map(|pair| pair[1])
                .collect();
            println!(
                "min_ms={:.3} first_intervals_after_pause_ms={resumed:.3?}",
                intervals.iter().copied().fold(f64::INFINITY, f64::min)
            );
            let mut data: Vec<f64> = q
                .windows(2)
                .map(|s| ((s[1] - s[0]) as f64 * 1000. / hz as f64 - period).abs())
                .collect();
            data.sort_by(f64::total_cmp);
            let avg = (q[q.len() - 1] - q[0]) as f64 * 1000. / (hz as f64 * data.len() as f64);
            println!(
                "n={} mean_ms={avg:.4} abs_error_p95_ms={:.4} abs_error_p99_ms={:.4}",
                q.len(),
                data[data.len() * 95 / 100],
                data[data.len() * 99 / 100]
            );
        });
    }
}
