// Disk and registry encodings are explicit little endian, never Rust struct dumps.
use crate::keys::{HOT, KEYS};
pub const SLOTS: usize = 24;
pub const MAX_MS: u32 = 600_000;
pub const SIZE: usize = 772;
#[derive(Default, Copy, Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub key: usize,
    pub ms: u32,
    pub on: bool,
    pub hold: bool,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Profile {
    pub name: String,
    pub target: String,
    pub rows: [Row; 10],
    pub hot: usize,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    pub profiles: [Option<Profile>; SLOTS],
    pub current: usize,
    pub dark: bool,
    pub en: bool,
    pub tray: bool,
    pub single: bool,
    pub top: bool,
    pub maximized: bool,
    pub rect: [i32; 4],
}
impl Default for Config {
    fn default() -> Self {
        let mut p = Self {
            profiles: std::array::from_fn(|_| None),
            current: 0,
            dark: true,
            en: false,
            tray: false,
            single: true,
            top: false,
            maximized: false,
            rect: [i32::MIN, i32::MIN, 1080, 754],
        };
        p.profiles[0] = Some(Profile::new("Diablo"));
        p
    }
}
#[derive(Debug, PartialEq)]
pub enum Issue {
    Invalid,
    Conflict,
    Duplicate,
    Wheel,
    Empty,
    Full,
}
impl Config {
    pub fn active(&self) -> &Profile {
        self.profiles[self.current].as_ref().unwrap()
    }
    pub fn edit(&mut self) -> &mut Profile {
        self.profiles[self.current].as_mut().unwrap()
    }
    pub fn put(&mut self, profile: Profile, rename: bool) -> Result<(), Issue> {
        if !profile.valid() {
            return Err(Issue::Invalid);
        }
        if self.profiles.iter().enumerate().any(|(i, p)| {
            (!rename || i != self.current)
                && p.as_ref()
                    .is_some_and(|p| p.name.to_lowercase() == profile.name.to_lowercase())
        }) {
            return Err(Issue::Duplicate);
        }
        let i = if rename {
            self.current
        } else {
            self.profiles
                .iter()
                .position(Option::is_none)
                .ok_or(Issue::Full)?
        };
        self.profiles[i] = Some(profile);
        self.current = i;
        Ok(())
    }
    pub fn delete(&mut self) {
        if self.current != 0 {
            self.profiles[self.current] = None;
            self.current = 0;
        }
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut out = b"TKC3\x01\0\0\0".to_vec();
        out.extend([
            self.current as u8,
            self.dark as u8,
            self.en as u8,
            self.tray as u8,
            self.single as u8,
            self.top as u8,
            self.maximized as u8,
            0,
        ]);
        for n in self.rect {
            out.extend(n.to_le_bytes());
        }
        for (i, p) in self.profiles.iter().enumerate() {
            if let Some(p) = p {
                out.push(i as u8);
                out.extend(p.legacy());
            }
        }
        seal(out)
    }
    pub fn decode(data: &[u8]) -> Option<Self> {
        let bytes = verify(data, b"TKC3\x01\0\0\0")?;
        if bytes.len() < 32 || bytes[8] as usize >= SLOTS || bytes[9..16].iter().any(|&n| n > 1) {
            return None;
        }
        let mut c = Config {
            profiles: std::array::from_fn(|_| None),
            current: bytes[8] as usize,
            dark: bytes[9] > 0,
            en: bytes[10] > 0,
            tray: bytes[11] > 0,
            single: bytes[12] > 0,
            top: bytes[13] > 0,
            maximized: bytes[14] > 0,
            rect: std::array::from_fn(|i| word(bytes, 16 + 4 * i) as i32),
        };
        if !(320..=32768).contains(&c.rect[2]) || !(240..=32768).contains(&c.rect[3]) {
            return None;
        }
        for part in bytes[32..].chunks(SIZE + 1) {
            let slot = c.profiles.get_mut(part[0] as usize)?;
            if slot.is_some() {
                return None;
            }
            *slot = Some(Profile::from_legacy(&part[1..])?);
        }
        c.profiles[0].as_ref()?;
        c.profiles[c.current].as_ref()?;
        Some(c)
    }
}
fn word(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
fn string(b: &[u8]) -> Option<String> {
    let v: Vec<u16> = b
        .chunks_exact(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect();
    String::from_utf16(&v[..v.iter().position(|&c| c == 0)?]).ok()
}
fn crc(data: &[u8]) -> u32 {
    let mut hash = !0u32;
    for &b in data {
        hash ^= b as u32;
        for _ in 0..8 {
            hash = (hash >> 1) ^ ((hash & 1).wrapping_neg() & 0xedb88320);
        }
    }
    !hash
}
fn seal(mut data: Vec<u8>) -> Vec<u8> {
    data.extend(crc(&data).to_le_bytes());
    data
}
fn verify<'a>(data: &'a [u8], header: &[u8]) -> Option<&'a [u8]> {
    let end = data.len().checked_sub(4)?;
    let b = &data[..end];
    (b.starts_with(header) && crc(b) == word(data, end)).then_some(b)
}
impl Profile {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            target: String::new(),
            hot: 106,
            rows: [1, 2, 3, 4, 5, 6, 26, 59, 111, 112].map(|key| Row {
                key,
                ms: 100,
                on: false,
                hold: false,
            }),
        }
    }
    pub fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.encode_utf16().count() <= 40
            && !self.name.chars().any(char::is_control)
            && self.target.encode_utf16().count() < 260
            && !self
                .target
                .chars()
                .any(|c| c.is_control() || "/\\:".contains(c))
            && self.hot < HOT.len()
            && self
                .rows
                .iter()
                .all(|r| r.key < KEYS.len() && (1..=MAX_MS).contains(&r.ms))
    }
    pub fn check(&self) -> Result<(), Issue> {
        if !self.valid() {
            return Err(Issue::Invalid);
        }
        if !self.rows.iter().any(|r| r.on) {
            return Err(Issue::Empty);
        }
        for (i, r) in self.rows.iter().enumerate().filter(|(_, r)| r.on) {
            if KEYS[r.key].1 == HOT[self.hot].1 {
                return Err(Issue::Conflict);
            }
            if r.hold && r.key >= 116 {
                return Err(Issue::Wheel);
            }
            if self.rows[..i]
                .iter()
                .any(|s| s.on && s.key == r.key && (s.hold || r.hold))
            {
                return Err(Issue::Duplicate);
            }
        }
        Ok(())
    }
    pub fn legacy(&self) -> Vec<u8> {
        let mut b = b"TKP1".to_vec();
        for k in 0..4 {
            for r in self.rows {
                b.extend([r.key as u32, r.ms, r.on as u32, r.hold as u32][k].to_le_bytes());
            }
        }
        b.extend((self.hot as u32).to_le_bytes());
        for (s, n) in [(&self.name, 41), (&self.target, 260)] {
            for ch in s.encode_utf16().chain(std::iter::repeat(0)).take(n) {
                b.extend(ch.to_le_bytes())
            }
        }
        b.resize(SIZE, 0);
        b
    }
    pub fn from_legacy(b: &[u8]) -> Option<Self> {
        if b.len() != SIZE || &b[..4] != b"TKP1" {
            return None;
        }
        let mut profile = Profile::new(&string(&b[168..250])?);
        profile.hot = word(b, 164) as usize;
        profile.target = string(&b[250..770])?;
        for (i, r) in profile.rows.iter_mut().enumerate() {
            let j = i * 4;
            let (on, hold) = (word(b, j + 84), word(b, j + 124));
            if on > 1 || hold > 1 {
                return None;
            }
            *r = Row {
                key: word(b, j + 4) as usize,
                ms: word(b, j + 44),
                on: on != 0,
                hold: hold != 0,
            };
        }
        profile.valid().then_some(profile)
    }
    pub fn export(&self) -> Vec<u8> {
        let mut b = b"TKP3\x01\0\0\0".to_vec();
        b.extend(self.legacy());
        seal(b)
    }
    pub fn import(b: &[u8]) -> Option<Self> {
        Self::from_legacy(&verify(b, b"TKP3\x01\0\0\0")?[8..])
    }
}
