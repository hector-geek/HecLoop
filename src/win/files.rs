use super::*;
use std::{
    ffi::OsString,
    io::{Read, Write},
    os::windows::ffi::OsStringExt,
    path::PathBuf,
};
use windows_sys::Win32::UI::Controls::Dialogs::*;
pub enum Transfer {
    Import(Option<Box<Profile>>),
    Export(bool),
}
// The picker stays on its owner thread. Filesystem and shell icon work do not.
pub fn background<T: Send + 'static>(
    h: HWND,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<std::sync::mpsc::Receiver<T>> {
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
                    PostMessageW(owner as HWND, BACKGROUND, 0, 0);
                }
            }
        })
        .ok()?;
    Some(rx)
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
pub fn import(p: PathBuf) -> Option<Profile> {
    let mut b = Vec::new();
    std::fs::File::open(p)
        .ok()?
        .take(1024)
        .read_to_end(&mut b)
        .ok()?;
    Profile::import(&b)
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
    assert_eq!(import(path.clone()), Some(p));
    let mut q = Profile::new("Second");
    q.rows.push(q.rows[0]);
    q.rows[9].ms = 1;
    export(path.clone(), &q).unwrap();
    assert_eq!(import(path.clone()), Some(q.clone()));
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
    assert_eq!(import(path.clone()), Some(q));
    std::fs::remove_file(path).unwrap();
}
