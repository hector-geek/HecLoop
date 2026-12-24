//! Validate the single RT_VERSION emitted by app.rc without loading the image.
//! Offsets are relative to their enclosing slice. PE integers fit in usize on x64.
use super::{EXE, Version};

fn word(b: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
}
fn dword(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
}

fn entry(dir: &[u8], id: Option<usize>, subdir: bool) -> Option<usize> {
    let n = word(dir, 12)? + word(dir, 14)?;
    let entries = dir.get(16..16 + n * 8)?;
    let mut matching = entries
        .chunks_exact(8)
        .filter(|e| id.is_none() || dword(e, 0) == id);
    let flags = dword(matching.next()?, 4)?;
    if matching.next().is_some() || (flags & 0x8000_0000 != 0) != subdir {
        return None;
    }
    Some(flags & 0x7fff_ffff)
}
fn resource(b: &[u8]) -> Option<&[u8]> {
    if !b.starts_with(b"MZ") {
        return None;
    }
    let h = b.get(dword(b, 60)?..)?;
    let size = word(h, 20)?;
    if !h.starts_with(b"PE\0\0\x64\x86")
        || word(h, 22)? & 0x2002 != 2
        || size < 136
        || word(h, 24)? != 0x20b
        || word(h, 92)? != 2
        || !(3..=(size - 112) / 8).contains(&dword(h, 132)?)
    {
        return None;
    }
    let rva = dword(h, 152)?;
    let len = dword(h, 156)?;
    let table = 24 + size;
    let mut directory = None;
    for section in h.get(table..table + 40 * word(h, 6)?)?.chunks_exact(40) {
        let raw = dword(section, 20)?;
        let bytes = b.get(raw..raw + dword(section, 16)?)?;
        if let Some(delta) = rva.checked_sub(dword(section, 12)?)
            && delta < dword(section, 8)?
        {
            if directory.is_some() || delta + len > dword(section, 8)? {
                return None;
            }
            directory = Some(bytes.get(delta..delta + len)?);
        }
    }
    let root = directory?;
    let types = entry(root, Some(16), true)?;
    let name = entry(root.get(types..)?, Some(1), true)?;
    let data = entry(root.get(name..)?, None, false)?;
    let offset = dword(root, data)?.checked_sub(rva)?;
    let size = dword(root, data + 4)?;
    if size > 65535 || data + 16 > root.len() {
        return None;
    }
    root.get(offset..offset + size)
}

fn wide(value: &str) -> Vec<u8> {
    value
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}
fn align(n: usize) -> usize {
    (n + 3) & !3
}

fn block<'a>(b: &'a [u8], name: &str, kind: usize) -> Option<(&'a [u8], &'a [u8])> {
    let key = wide(name);
    if word(b, 0)? != b.len() || word(b, 4)? != kind || !b.get(6..)?.starts_with(&key) {
        return None;
    }
    let start = align(6 + key.len());
    let end = start + word(b, 2)? * (1 + kind);
    let value = b.get(start..end)?;
    Some((value, b.get(align(end)..).unwrap_or_default()))
}
fn child<'a>(mut b: &'a [u8], name: &str) -> Option<&'a [u8]> {
    let key = wide(name);
    let mut result = None;
    while !b.is_empty() {
        let len = word(b, 0)?;
        let node = b.get(..len)?;
        if node.get(6..)?.starts_with(&key) && result.replace(node).is_some() {
            return None;
        }
        b = b.get(align(len)..).unwrap_or_default();
    }
    result
}

fn identity(b: &[u8], v: Version) -> Option<()> {
    let (fixed, children) = block(resource(b)?, "VS_VERSION_INFO", 0)?;
    if fixed.len() != 52
        || dword(fixed, 0)? != 0xfeef04bd
        || dword(fixed, 4)? != 65536
        || dword(fixed, 36)? != 1
    {
        return None;
    }
    for i in [8, 16] {
        if dword(fixed, i)? != ((v.major << 16) | v.minor) as usize
            || dword(fixed, i + 4)? != (v.patch << 16) as usize
        {
            return None;
        }
    }
    let (_, tables) = block(child(children, "StringFileInfo")?, "StringFileInfo", 1)?;
    let (_, values) = block(child(tables, "040904B0")?, "040904B0", 1)?;
    let version = format!("{v}.0");
    for (key, expected) in [
        ("ProductName", "HecLoop"),
        ("OriginalFilename", EXE),
        ("CompanyName", "Hector Geek"),
        ("FileDescription", "HecLoop"),
        ("InternalName", "HecLoop"),
        ("FileVersion", &version),
        ("ProductVersion", &version),
    ] {
        let (value, _) = block(child(values, key)?, key, 1)?;
        if value != wide(expected) {
            return None;
        }
    }
    Some(())
}
pub(super) fn windows_gui(b: &[u8], v: Version) -> bool {
    identity(b, v).is_some()
}

#[cfg(test)]
pub(super) fn sample() -> Vec<u8> {
    fn put(b: &mut [u8], at: usize, value: u32) {
        b[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn node(name: &str, kind: u8, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0, 0, (value.len() / (1 + kind as usize)) as u8, 0, kind, 0];
        b.extend(wide(name));
        b.resize(align(b.len()), 0);
        b.extend(value);
        for c in children {
            b.resize(align(b.len()), 0);
            b.extend(c);
        }
        let n = b.len() as u16;
        b[..2].copy_from_slice(&n.to_le_bytes());
        b
    }
    let values = [
        ("ProductName", "HecLoop"),
        ("OriginalFilename", EXE),
        ("FileDescription", "HecLoop"),
        ("InternalName", "HecLoop"),
        ("CompanyName", "Hector Geek"),
        ("FileVersion", "10.0.1.0"),
        ("ProductVersion", "10.0.1.0"),
    ]
    .map(|(k, v)| node(k, 1, &wide(v), &[]));
    let strings = node(
        "StringFileInfo",
        1,
        &[],
        &[node("040904B0", 1, &[], &values)],
    );
    let mut fixed = [0; 52];
    for (i, v) in [
        (0, 0xfeef04bd),
        (4, 65536),
        (8, 10 << 16),
        (12, 1 << 16),
        (16, 10 << 16),
        (20, 1 << 16),
        (36, 1),
    ] {
        put(&mut fixed, i, v);
    }
    let info = node("VS_VERSION_INFO", 0, &fixed, &[strings]);
    let mut pe = vec![0; 2048];
    pe[..2].copy_from_slice(b"MZ");
    pe[60] = 128;
    pe[128..134].copy_from_slice(b"PE\0\0\x64\x86");
    pe[134] = 1;
    pe[148] = 240;
    pe[150] = 2;
    pe[152..154].copy_from_slice(&[11, 2]);
    pe[220] = 2;
    for (pos, v) in [
        (260, 16),
        (280, 4096),
        (284, 1536),
        (400, 1536),
        (404, 4096),
        (408, 1536),
        (412, 512),
        (528, 16),
        (532, 0x80000018),
        (552, 1),
        (556, 0x80000030),
        (576, 1033),
        (580, 72),
        (584, 4096 + 88),
        (588, info.len() as u32),
    ] {
        put(&mut pe, pos, v);
    }
    for i in [526, 550, 574] {
        pe[i] = 1;
    }
    pe[600..600 + info.len()].copy_from_slice(&info);
    pe
}

#[test]
fn missing_or_corrupt_resource_cannot_use_a_decoy() {
    let mut b = sample();
    let v = super::version("10.0.1").unwrap();
    assert!(windows_gui(&b, v));
    let copy = b[600..].to_vec();
    b.extend(copy);
    for i in [
        132, 152, 220, 260, 281, 285, 409, 528, 532, 552, 580, 584, 588, 600, 640, 648, 656, 676,
    ] {
        let mut bad = b.clone();
        bad[i] ^= 0x80;
        assert!(!windows_gui(&bad, v), "offset {i}");
    }
    for label in [
        "FileVersion",
        "ProductVersion",
        "ProductName",
        "OriginalFilename",
        "CompanyName",
    ] {
        let mut bad = b.clone();
        let needle = wide(label);
        let pos = bad.windows(needle.len()).position(|w| w == needle).unwrap();
        bad[align(pos + needle.len())] ^= 1;
        assert!(!windows_gui(&bad, v));
    }
    for n in 0..2048 {
        assert!(!windows_gui(&b[..n], v));
    }
}

#[test]
fn packaged_image_matches_cargo_when_provided() {
    if let Some(path) = std::env::var_os("HECLOOP_TEST_IMAGE") {
        let b = std::fs::read(path).unwrap();
        let version = super::version(super::CURRENT).unwrap();
        assert!(windows_gui(&b, version));
        assert!(!windows_gui(
            &b,
            Version {
                patch: version.patch + 1,
                ..version
            }
        ));
    }
}
