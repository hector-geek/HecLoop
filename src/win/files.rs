use super::*;
use std::{
    ffi::OsString,
    io::{Read, Write},
    os::windows::ffi::OsStringExt,
    path::PathBuf,
};
use windows_sys::Win32::UI::Controls::Dialogs::*;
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
    q.rows[9].ms = 1;
    export(path.clone(), &q).unwrap();
    assert_eq!(import(path.clone()), Some(q));
    std::fs::remove_file(path).unwrap();
}
