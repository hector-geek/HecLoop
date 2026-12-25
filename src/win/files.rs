use super::*;
use std::{
    ffi::OsString,
    io::{Read, Write},
    os::windows::ffi::OsStringExt,
    path::PathBuf,
};
use windows_sys::Win32::UI::Controls::Dialogs::*;
pub enum Transfer {
    Import(Result<Box<Profile>, ReadError>),
    Export(bool),
}
// A job owns a low-frequency completion fallback. Set it before spawning:
// even a disconnected channel or a saturated message queue must wake the UI.
pub const SCAN: usize = 20;
pub const TRANSFER: usize = 21;
pub const UPDATE_JOB: usize = 22;

pub struct Wake(HWND, usize);
impl Wake {
    pub fn new(h: HWND, id: usize) -> Option<Self> {
        Self::every(h, id, 750)
    }
    pub fn every(h: HWND, id: usize, ms: u32) -> Option<Self> {
        if h.is_null() || unsafe { SetTimer(h, id, ms, None) } == 0 {
            return None;
        }
        Some(Self(h, id))
    }
}
impl Drop for Wake {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.0, self.1);
        }
    }
}
pub struct Job<T> {
    _wake: Wake,
    rx: std::sync::mpsc::Receiver<T>,
    started: std::time::Instant,
}
impl<T> Job<T> {
    pub fn try_recv(&self) -> Result<T, std::sync::mpsc::TryRecvError> {
        use std::sync::mpsc::TryRecvError::*;
        match self.rx.try_recv() {
            Err(Empty) if self.started.elapsed().as_secs() >= 120 => Err(Disconnected),
            result => result,
        }
    }
}
// The picker stays on its owner thread. Filesystem and shell icon work do not.
pub fn background<T: Send + 'static>(
    h: HWND,
    id: usize,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<Job<T>> {
    let wake = Wake::new(h, id)?;
    let (send, rx) = std::sync::mpsc::sync_channel(1);
    let owner = h as usize;
    std::thread::Builder::new()
        .name("Desktop I/O".into())
        .spawn(move || {
            updates::background_priority();
            let com = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) } >= 0;
            let result = work();
            if com {
                unsafe { CoUninitialize() }
            }
            if send.send(result).is_ok() {
                unsafe {
                    // Wake remains armed if this notification is lost.
                    let _ = PostMessageW(owner as HWND, BACKGROUND, 0, 0);
                }
            }
        })
        .ok()?;
    Some(Job {
        _wake: wake,
        rx,
        started: std::time::Instant::now(),
    })
}
pub fn choose(h: HWND, save: bool) -> Option<PathBuf> {
    unsafe {
        let mut ofn: OPENFILENAMEW = zeroed();
        let mut path = [0u16; 2048];
        let filter = wide("HecLoop (*.tkc)\0*.tkc\0");
        let ext = wide("tkc");
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = h;
        ofn.lpstrFile = path.as_mut_ptr();
        ofn.nMaxFile = path.len() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrDefExt = ext.as_ptr();
        ofn.Flags = OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            };
        let ok = if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        };
        if ok == 0 {
            return None;
        }
        let end = path.iter().position(|&v| v == 0)?;
        Some(PathBuf::from(OsString::from_wide(&path[..end])))
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum ReadError {
    Missing,
    Denied,
    Read,
    Format(hecloop::profiles::ProfileError),
}
impl ReadError {
    pub fn message(&self, en: bool) -> &'static str {
        use hecloop::profiles::ProfileError::*;
        let (ru, eng) = match self {
            Self::Missing => ("Файл не найден", "File not found"),
            Self::Denied => ("Нет доступа к файлу", "Access denied"),
            Self::Read => ("Не удалось прочитать файл", "Could not read the file"),
            Self::Format(Empty) => ("Пустой файл", "The file is empty"),
            Self::Format(Unknown) => ("Неизвестный формат файла", "Unknown file format"),
            Self::Format(Version) => (
                "Версия профиля не поддерживается",
                "Unsupported profile version",
            ),
            Self::Format(Corrupt) => ("Данные профиля повреждены", "Invalid profile data"),
            Self::Format(Integrity) => (
                "Контрольная сумма не совпадает",
                "Profile checksum mismatch",
            ),
        };
        if en { eng } else { ru }
    }
}
pub fn import(p: PathBuf) -> Result<Profile, ReadError> {
    let mut bytes = Vec::new();
    let io = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::NotFound => ReadError::Missing,
        std::io::ErrorKind::PermissionDenied => ReadError::Denied,
        _ => ReadError::Read,
    };
    std::fs::File::open(p)
        .map_err(io)?
        .take(1024)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    Profile::parse_file(&bytes).map_err(ReadError::Format)
}
pub fn dropped(handle: WPARAM) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::*;
    unsafe {
        let h = handle as HDROP;
        let path = (|| {
            if DragQueryFileW(h, u32::MAX, null_mut(), 0) != 1 {
                return None;
            }
            let n = DragQueryFileW(h, 0, null_mut(), 0);
            if !(1..32768).contains(&n) {
                return None;
            }
            let mut data = vec![0u16; n as usize + 1];
            if DragQueryFileW(h, 0, data.as_mut_ptr(), n + 1) != n {
                return None;
            }
            let p = PathBuf::from(OsString::from_wide(&data[..n as usize]));
            p.extension()?.eq_ignore_ascii_case("tkc").then_some(p)
        })();
        DragFinish(h);
        path
    }
}
pub fn export(p: PathBuf, profile: &Profile) -> std::io::Result<()> {
    let tmp = p.with_extension(format!("hecloop.{}.tmp", std::process::id()));
    let mut f = std::fs::File::create_new(&tmp)?;
    let result = (|| {
        f.write_all(&profile.export())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, p)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
#[test]
fn file_roundtrip() {
    let path =
        std::env::temp_dir().join(format!("hecloop-{}-{}.tkc", std::process::id(), counter()));
    let p = Profile::new("Новое имя");
    export(path.clone(), &p).unwrap();
    assert_eq!(import(path.clone()), Ok(p));
    let mut q = Profile::new("Second");
    q.rows.push(q.rows[0]);
    q.rows[9].ms = 1;
    export(path.clone(), &q).unwrap();
    assert_eq!(import(path.clone()), Ok(q.clone()));
    for hot in [66, 68, 106, 107, 108, 109, 110] {
        q.hot = hot;
        q.rows[7].key = 114;
        export(path.clone(), &q).unwrap();
        let imported = import(path.clone()).unwrap();
        assert_eq!(imported, q);
        assert_eq!(imported.export(), std::fs::read(&path).unwrap());
    }
    q.low_load_mode_enabled = true;
    export(path.clone(), &q).unwrap();
    assert_eq!(import(path.clone()), Ok(q));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn completion_survives_lost_notice_disconnect_and_timeout() {
    use std::sync::mpsc::{TryRecvError::*, sync_channel};
    use std::time::{Duration, Instant};
    assert!(Wake::new(null_mut(), TRANSFER).is_none());
    let (tx, rx) = sync_channel(1);
    let mut job = Job {
        rx,
        started: Instant::now(),
        _wake: Wake(null_mut(), 0),
    };
    assert_eq!(job.try_recv(), Err(Empty));
    tx.send(7).unwrap();
    // The timer path receives the result even without a posted message.
    assert_eq!(job.try_recv(), Ok(7));
    job.started -= Duration::from_secs(121);
    assert_eq!(job.try_recv(), Err(Disconnected));
    job.started = Instant::now();
    drop(tx);
    assert_eq!(job.try_recv(), Err(Disconnected));
}

#[test]
fn file_errors_do_not_replace_existing_data() {
    let path = std::env::temp_dir().join(format!(
        "hecloop-missing-{}-{}.tkc",
        std::process::id(),
        counter()
    ));
    let p = Profile::new("Тест");
    assert_eq!(import(path.clone()), Err(ReadError::Missing));
    assert!(export(path.join("absent.tkc"), &p).is_err());
    std::fs::write(&path, b"invalid").unwrap();
    assert_eq!(
        import(path.clone()),
        Err(ReadError::Format(ProfileError::Unknown))
    );
    let busy = path.with_extension(format!("hecloop.{}.tmp", std::process::id()));
    std::fs::write(&busy, b"busy").unwrap();
    assert!(export(path.clone(), &p).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"invalid");
    std::fs::remove_file(busy).unwrap();
    std::fs::remove_file(path).unwrap();
}
