// Optional placement metadata. Global, never exported in profiles. Physical origins
// and DIP extents are kept separate, including while the window is maximized.
use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    work: [i32; 4],
    dpi: i32,
    id: Vec<u16>,
}
impl Screen {
    pub fn query(mon: HMONITOR) -> Option<Self> {
        unsafe {
            let mut m: MONITORINFOEXW = zeroed();
            m.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(mon, &mut m.monitorInfo) == 0 {
                return None;
            }
            let r = m.monitorInfo.rcWork;
            let mut device: DISPLAY_DEVICEW = zeroed();
            device.cb = size_of::<DISPLAY_DEVICEW>() as u32;
            let id = if EnumDisplayDevicesW(
                m.szDevice.as_ptr(),
                0,
                &mut device,
                EDD_GET_DEVICE_INTERFACE_NAME,
            ) != 0
            {
                device
                    .DeviceID
                    .into_iter()
                    .take_while(|&v| v != 0)
                    .collect()
            } else {
                Vec::new()
            };
            let (mut x, mut y) = (96, 96);
            if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut x, &mut y) < 0 {
                x = GetDpiForSystem()
            }
            Some(Self {
                work: [r.left, r.top, r.right, r.bottom],
                dpi: x.clamp(96, 960) as i32,
                id,
            })
        }
    }
    pub fn relocate(&self, mut r: [i32; 4], to: &Self) -> [i32; 4] {
        for i in 0..2 {
            let size = (r[i + 2] as i64 * to.dpi as i64 + 48) / 96;
            let start = to.work[i] as i64;
            let end = (to.work[i + 2] as i64 - size).max(start);
            let offset = (r[i] as i64 - self.work[i] as i64) * to.dpi as i64 / self.dpi as i64;
            r[i] = (start + offset).clamp(start, end) as i32;
        }
        r
    }
    pub fn encode(&self, r: [i32; 4]) -> Vec<u8> {
        r.into_iter()
            .chain(self.work)
            .chain([self.dpi])
            .flat_map(i32::to_le_bytes)
            .chain(self.id.iter().flat_map(|w| w.to_le_bytes()))
            .collect()
    }
    pub fn decode(bytes: &[u8], r: [i32; 4]) -> Option<Self> {
        if !(36..=292).contains(&bytes.len()) || !bytes.len().is_multiple_of(2) {
            return None;
        }
        let (heads, name) = bytes.split_at(36);
        let mut v = heads
            .chunks_exact(4)
            .map(|x| i32::from_le_bytes(x.try_into().unwrap()));
        if !v.by_ref().take(4).eq(r) {
            return None;
        }
        let work = std::array::from_fn(|_| v.next().unwrap());
        let dpi = v.next()?;
        if !(96..=960).contains(&dpi) || work[0] >= work[2] || work[1] >= work[3] {
            return None;
        }
        Some(Self {
            work,
            dpi,
            id: name
                .chunks_exact(2)
                .map(|x| u16::from_le_bytes([x[0], x[1]]))
                .collect(),
        })
    }
    pub fn locate(&self) -> Option<HMONITOR> {
        if self.id.is_empty() {
            return None;
        }
        struct Find<'a>(&'a Screen, Option<HMONITOR>);
        unsafe extern "system" fn visit(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
            // EnumDisplayMonitors calls synchronously on this thread.
            let f = unsafe { &mut *(data as *mut Find<'_>) };
            if Screen::query(m).is_some_and(|screen| screen.id == f.0.id) {
                f.1 = Some(m);
                0
            } else {
                1
            }
        }
        let mut result = Find(self, None);
        unsafe {
            EnumDisplayMonitors(
                null_mut(),
                null(),
                Some(visit),
                &mut result as *mut _ as LPARAM,
            );
        }
        result.1
    }
}
#[test]
fn reconnect_rebase_and_legacy() {
    for dpi in [96, 120, 144, 168, 192] {
        let a = Screen {
            work: [0, 40, 1920, 1080],
            dpi: 96,
            id: vec![54, 55],
        };
        let b = Screen {
            work: [-2560, -100, -1, 1460],
            dpi,
            id: vec![56],
        };
        let saved = [160, 120, 900, 600];
        assert_eq!(
            a.relocate(saved, &b),
            [-2560 + 160 * dpi / 96, -100 + 80 * dpi / 96, 900, 600]
        );
        let data = a.encode(saved);
        assert_eq!(Screen::decode(&data, saved), Some(a.clone()));
        assert!(Screen::decode(&data, [0; 4]).is_none());
        for n in 0..36 {
            assert!(Screen::decode(&data[..n], saved).is_none())
        }
        assert_eq!(
            a.relocate([1800, 950, 3000, 3000], &b),
            [-2560, -100, 3000, 3000]
        );
    }
}
