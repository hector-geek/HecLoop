// Disk and registry encodings are explicit little endian, never Rust struct dumps.
use crate::keys::{self, Catalog, HOT, KEYS};
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Binding {
    #[default]
    Unselected,
    Everywhere,
    Poe,
    Diablo,
    Manual(String),
}
impl Binding {
    pub const SWITCHES: [Self; 3] = [Self::Everywhere, Self::Poe, Self::Diablo];
    pub fn toggle(&mut self, index: usize) {
        if let Some(next) = Self::SWITCHES.get(index) {
            *self = if self == next {
                Self::Unselected
            } else {
                next.clone()
            };
        }
    }
    pub fn manual(&self) -> &str {
        match self {
            Self::Manual(name) => name,
            _ => "",
        }
    }
    fn code(&self) -> u8 {
        match self {
            Self::Unselected => 0,
            Self::Everywhere => 1,
            Self::Poe => 2,
            Self::Diablo => 3,
            Self::Manual(_) => 4,
        }
    }
}
pub const SLOTS: usize = 24;
pub const MAX_MS: u32 = 600_000;
pub const MIN_KEY_INTERVAL_MS: u32 = 500;
pub const SNAPSHOT_VERSION: u8 = 5;
pub const MIN_ACTION_ROWS: usize = 1;
pub const DEFAULT_ACTION_ROWS: usize = 9;
pub const MAX_ACTION_ROWS: usize = 15;
pub const LEGACY_ROWS: usize = 10;
pub const UNASSIGNED: usize = 0xffff;
const DEFAULT_KEYS: [usize; DEFAULT_ACTION_ROWS] = [1, 2, 3, 4, 5, 26, 59, 111, 112];
const EXTENDED_SIZE: usize = SIZE + 2 + 16 * (MAX_ACTION_ROWS - LEGACY_ROWS);
const LOW_LOAD_FLAG: u8 = 0x80;

pub fn minimum_ms(low_load: bool) -> u32 {
    if low_load { MIN_KEY_INTERVAL_MS } else { 1 }
}

pub fn parse_interval(s: &str, low_load: bool) -> Option<u32> {
    if s.len() > 6 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse()
        .ok()
        .filter(|ms| (minimum_ms(low_load)..=MAX_MS).contains(ms))
}
pub const SIZE: usize = 772;
#[derive(Default, Copy, Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub key: usize,
    pub ms: u32,
    pub on: bool,
    pub hold: bool,
}
impl Row {
    pub const EMPTY: Self = Self {
        key: UNASSIGNED,
        ms: 100,
        on: false,
        hold: false,
    };
    pub fn assigned(self) -> bool {
        self.key != UNASSIGNED
    }

    pub fn effective_ms(self, low_load: bool) -> u32 {
        self.ms.max(minimum_ms(low_load && !self.hold))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Profile {
    pub low_load_mode_enabled: bool,
    pub name: String,
    pub target: Binding,
    pub rows: Vec<Row>,
    pub automatic: bool,
    // A renamed executable may be recognized by its version resources at selection.
    pub manual_poe: bool,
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
        p.profiles[0] = Some(Profile::new("General"));
        p
    }
}
#[derive(Debug, PartialEq)]
pub enum Issue {
    Invalid,
    Conflict,
    HotConflict,
    UnsupportedAction(usize),
    UnsupportedHot,
    Unavailable,
    Duplicate,
    Wheel,
    Empty,
    NoTarget,
    Full,
}
impl Config {
    pub fn active(&self) -> &Profile {
        self.profiles[self.current].as_ref().unwrap()
    }
    pub fn edit(&mut self) -> &mut Profile {
        self.profiles[self.current].as_mut().unwrap()
    }
    pub fn validate(&self, profile: &Profile, rename: bool) -> Result<usize, Issue> {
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
        Ok(i)
    }
    pub fn put(&mut self, profile: Profile, rename: bool) -> Result<(), Issue> {
        let i = self.validate(&profile, rename)?;
        self.profiles[i] = Some(profile);
        self.current = i;
        Ok(())
    }
    pub fn can_delete(&self) -> bool {
        self.profiles.iter().flatten().nth(1).is_some()
    }
    /// Commit runtime selections only after the corresponding snapshot was saved.
    pub fn transfer_selections<T: Default>(&self, next: &Self, pins: &mut [T; SLOTS]) {
        let moved = (self.current == 0)
            .then(|| {
                (1..SLOTS).find(|&i| {
                    self.profiles[i].is_some()
                        && next.profiles[i].is_none()
                        && self.profiles[i] == next.profiles[0]
                })
            })
            .flatten();
        if let Some(i) = moved {
            pins[0] = std::mem::take(&mut pins[i]);
        }
        for (i, pin) in pins.iter_mut().enumerate() {
            if !(i == 0 && moved.is_some())
                && self.profiles[i].as_ref().map(|p| &p.target)
                    != next.profiles[i].as_ref().map(|p| &p.target)
            {
                *pin = T::default();
            }
        }
    }
    pub fn delete(&mut self) {
        if !self.can_delete() {
            return;
        }
        if self.current == 0 {
            // Slot zero is mandatory in the existing registry encoding.
            if let Some(i) = (1..SLOTS).find(|&i| self.profiles[i].is_some()) {
                self.profiles[0] = self.profiles[i].take();
            }
        } else {
            self.profiles[self.current] = None;
        }
        self.current = 0;
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut out = b"TKC3\x02\0\0\0".to_vec();
        let profiles = self.profiles.iter().flatten();
        let extended = profiles.clone().any(Profile::extended);
        out[4] = if extended {
            SNAPSHOT_VERSION
        } else if profiles.clone().any(|p| p.low_load_mode_enabled) {
            4
        } else if profiles
            .into_iter()
            .any(|p| matches!(p.hot, keys::WHEEL_UP | keys::WHEEL_DOWN))
        {
            3
        } else {
            2
        };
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

                out.push(p.mode_byte());
                out.extend(p.payload(extended));
            }
        }
        seal(out)
    }
    pub fn decode(data: &[u8]) -> Option<Self> {
        let v1 = data.get(4) == Some(&1);
        let bytes = verify(
            data,
            if data.get(4) == Some(&SNAPSHOT_VERSION) {
                b"TKC3\x05\0\0\0"
            } else if v1 {
                b"TKC3\x01\0\0\0"
            } else if data.get(4) == Some(&4) {
                b"TKC3\x04\0\0\0"
            } else if data.get(4) == Some(&3) {
                b"TKC3\x03\0\0\0"
            } else {
                b"TKC3\x02\0\0\0"
            },
        )?;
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
        let extended = bytes[4] == SNAPSHOT_VERSION;
        let size = if extended { EXTENDED_SIZE } else { SIZE };
        for part in bytes[32..].chunks(size + 1 + usize::from(!v1)) {
            let slot = c.profiles.get_mut(part[0] as usize)?;
            if slot.is_some() {
                return None;
            }
            *slot = Some(Profile::record(&part[1..], v1, bytes[4] >= 4, extended)?);
        }
        c.profiles[0].as_ref()?;
        c.profiles[c.current].as_ref()?;
        // Only the reserved slot in the old configuration has a built-in name.
        if v1
            && !c
                .profiles
                .iter()
                .flatten()
                .any(|p| p.name.eq_ignore_ascii_case("General"))
            && let Some(first) = c.profiles[0].as_mut()
            && first.name == "Diablo"
        {
            first.name = "General".into();
        }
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
#[derive(Debug, PartialEq, Eq)]
pub enum ProfileError {
    Empty,
    Unknown,
    Version,
    Corrupt,
    Integrity,
}
impl Profile {
    pub fn parse_file(b: &[u8]) -> Result<Self, ProfileError> {
        use ProfileError::*;
        if b.is_empty() {
            return Err(Empty);
        }
        if !b.starts_with(b"TKP3") {
            return Err(Unknown);
        }
        if b.len() < 8 || b[5..8] != [0; 3] {
            return Err(Corrupt);
        }
        let size = match b[4] {
            1 => SIZE,
            2 | 3 => SIZE + 1,
            4 => EXTENDED_SIZE + 1,
            _ => return Err(Version),
        };
        if b.len() != size + 12 {
            return Err(Corrupt);
        }
        if verify(b, &b[..8]).is_none() {
            return Err(Integrity);
        }
        Self::import(b).ok_or(Corrupt)
    }
    pub fn new(name: &str) -> Self {
        let mut result = Self {
            name: name.into(),
            target: Binding::Unselected,
            automatic: true,
            manual_poe: false,
            hot: keys::MIDDLE,
            low_load_mode_enabled: false,
            rows: DEFAULT_KEYS
                .into_iter()
                .map(|key| Row { key, ..Row::EMPTY })
                .collect(),
        };
        result.infer_target();
        result
    }
    pub fn infer_target(&mut self) {
        if self.automatic {
            use crate::search::Badge;
            self.target = match Badge::for_profile(&Binding::Unselected, &self.name) {
                Badge::Diablo => Binding::Diablo,
                Badge::Poe => Binding::Poe,
                _ => Binding::Unselected,
            };
            self.manual_poe = false;
        }
    }
    pub fn choose_target(&mut self, target: Binding, poe_metadata: bool) {
        self.automatic = false;
        self.manual_poe = matches!(target, Binding::Manual(_)) && poe_metadata;
        self.target = target;
    }
    pub fn requires_low_load(&self) -> bool {
        match &self.target {
            Binding::Poe => true,
            Binding::Manual(file) => self.manual_poe || crate::games::is_poe(file),
            _ => false,
        }
    }
    pub fn low_load(&self) -> bool {
        self.low_load_mode_enabled || self.requires_low_load()
    }
    pub fn enabled_rows(&self) -> usize {
        self.rows.iter().filter(|r| r.on && r.assigned()).count()
    }
    pub fn append(&mut self) -> bool {
        if self.rows.len() >= MAX_ACTION_ROWS {
            return false;
        }
        self.rows.push(Row::EMPTY);
        true
    }
    pub fn remove(&mut self, i: usize) -> bool {
        if self.rows.len() <= MIN_ACTION_ROWS || i >= self.rows.len() {
            return false;
        }
        self.rows.remove(i);
        true
    }
    fn extended(&self) -> bool {
        self.automatic
            || self.manual_poe
            || self.rows.len() != LEGACY_ROWS
            || self.rows.iter().any(|r| !r.assigned())
    }
    pub fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.encode_utf16().count() <= 40
            && !self.name.chars().any(char::is_control)
            && !matches!(&self.target, Binding::Manual(s) if s.trim().is_empty())
            && self.target.manual().encode_utf16().count() < 260
            && !self
                .target
                .manual()
                .chars()
                .any(|c| c.is_control() || "/\\:".contains(c))
            && (MIN_ACTION_ROWS..=MAX_ACTION_ROWS).contains(&self.rows.len())
            && (!self.manual_poe || matches!(self.target, Binding::Manual(_)))
            && self.hot < HOT.len()
            && self.rows.iter().all(|r| {
                (r.key < KEYS.len() || (!r.assigned() && !r.on && !r.hold))
                    && (1..=MAX_MS).contains(&r.ms)
            })
    }
    // Invalid legacy assignments stay editable. Check only the row being edited
    // so a separate unresolved row cannot prevent incremental repairs.
    pub fn check_row(&self, i: usize, r: Row) -> Result<(), Issue> {
        let Some(old) = self.rows.get(i) else {
            return Err(Issue::Invalid);
        };
        if !r.assigned() && (r.on || r.hold) {
            return Err(Issue::Invalid);
        }
        if old.on && !r.on {
            return Ok(());
        }
        if r.on && !Catalog::Action.supports(r.key) {
            return Err(Issue::UnsupportedAction(i));
        }
        if r.on && keys::conflicts(r.key, self.hot) {
            return Err(Issue::Conflict);
        }
        if r.hold && keys::is_wheel(r.key) {
            return Err(Issue::Wheel);
        }
        if r.on
            && self
                .rows
                .iter()
                .enumerate()
                .any(|(j, s)| j != i && s.on && s.key == r.key && (s.hold || r.hold))
        {
            return Err(Issue::Duplicate);
        }
        Ok(())
    }
    pub fn check_hot(&self, id: usize) -> Result<(), Issue> {
        if !Catalog::Activation.supports(id) {
            return Err(Issue::UnsupportedHot);
        }
        if self.rows.iter().any(|r| r.on && keys::conflicts(r.key, id)) {
            return Err(Issue::HotConflict);
        }
        Ok(())
    }
    pub fn assignments(&self) -> Result<(), Issue> {
        if !Catalog::Activation.supports(self.hot) {
            return Err(Issue::UnsupportedHot);
        }
        for (i, &r) in self.rows.iter().enumerate().filter(|(_, r)| r.on) {
            self.check_row(i, r)?;
        }
        Ok(())
    }
    pub fn check(&self) -> Result<(), Issue> {
        if !self.valid() {
            return Err(Issue::Invalid);
        }
        self.assignments()?;
        if self.target == Binding::Unselected {
            return Err(Issue::NoTarget);
        }
        if !self.rows.iter().any(|r| r.on) {
            return Err(Issue::Empty);
        }
        Ok(())
    }
    // Legacy layout remains byte-for-byte compatible for ten-row manual profiles.
    pub fn legacy(&self) -> Vec<u8> {
        if self.extended() || self.low_load_mode_enabled {
            return Vec::new();
        }
        self.payload(false)
    }
    fn payload(&self, extended: bool) -> Vec<u8> {
        let width = if extended {
            MAX_ACTION_ROWS
        } else {
            LEGACY_ROWS
        };
        let mut b = if extended {
            b"TKP4".to_vec()
        } else {
            b"TKP1".to_vec()
        };
        if extended {
            b.extend([
                self.rows.len() as u8,
                self.automatic as u8 | ((self.manual_poe as u8) << 1),
            ]);
        }
        for k in 0..4 {
            for r in self
                .rows
                .iter()
                .copied()
                .chain(std::iter::repeat(Row::EMPTY))
                .take(width)
            {
                b.extend([r.key as u32, r.ms, r.on as u32, r.hold as u32][k].to_le_bytes());
            }
        }
        b.extend((self.hot as u32).to_le_bytes());
        for (s, n) in [(self.name.as_str(), 41), (self.target.manual(), 260)] {
            for ch in s.encode_utf16().chain(std::iter::repeat(0)).take(n) {
                b.extend(ch.to_le_bytes())
            }
        }
        b.extend([0, 0]);
        b
    }
    pub fn from_legacy(b: &[u8]) -> Option<Self> {
        Self::read_payload(b, false)
    }
    fn read_payload(b: &[u8], extended: bool) -> Option<Self> {
        let (offset, width, count, flags) = if extended {
            if b.len() != EXTENDED_SIZE || &b[..4] != b"TKP4" || b[5] > 2 {
                return None;
            }
            (6, MAX_ACTION_ROWS, b[4] as usize, b[5])
        } else {
            if b.len() != SIZE || &b[..4] != b"TKP1" {
                return None;
            }
            (4, LEGACY_ROWS, LEGACY_ROWS, 0)
        };
        if !(MIN_ACTION_ROWS..=width).contains(&count) {
            return None;
        }
        let hot = offset + 16 * width;
        let exe = string(&b[hot + 86..hot + 606])?;
        let mut p = Self {
            name: string(&b[hot + 4..hot + 86])?,
            hot: word(b, hot) as usize,
            rows: Vec::with_capacity(count),
            automatic: flags == 1,
            manual_poe: flags == 2,
            low_load_mode_enabled: false,
            target: if exe.is_empty() {
                Binding::Diablo
            } else {
                Binding::Manual(exe)
            },
        };
        for i in 0..width {
            let read = |k: usize| word(b, offset + (i + k * width) * 4);
            if read(2) > 1 || read(3) > 1 {
                return None;
            }
            let row = Row {
                key: read(0) as usize,
                ms: read(1),
                on: read(2) == 1,
                hold: read(3) == 1,
            };
            if i < count {
                if !extended && !row.assigned() {
                    return None;
                }
                p.rows.push(row);
            } else if row != Row::EMPTY {
                return None;
            }
        }
        p.valid().then_some(p)
    }
    fn mode_byte(&self) -> u8 {
        self.target.code()
            | if self.low_load_mode_enabled {
                LOW_LOAD_FLAG
            } else {
                0
            }
    }
    pub fn export(&self) -> Vec<u8> {
        let mut b = b"TKP3\x02\0\0\0".to_vec();
        let extended = self.extended();
        if extended {
            b[4] = 4
        } else if self.low_load_mode_enabled {
            b[4] = 3
        }
        b.push(self.mode_byte());
        b.extend(self.payload(extended));
        seal(b)
    }
    pub fn import(b: &[u8]) -> Option<Self> {
        let v1 = b.get(4) == Some(&1);
        let v3 = b.get(4) == Some(&3);
        let extended = b.get(4) == Some(&4);
        Self::record(
            &verify(
                b,
                if v1 {
                    b"TKP3\x01\0\0\0"
                } else if extended {
                    b"TKP3\x04\0\0\0"
                } else if v3 {
                    b"TKP3\x03\0\0\0"
                } else {
                    b"TKP3\x02\0\0\0"
                },
            )?[8..],
            v1,
            v3 || extended,
            extended,
        )
    }
    fn record(bytes: &[u8], v1: bool, has_flags: bool, extended: bool) -> Option<Self> {
        if v1 {
            return Self::from_legacy(bytes);
        }
        let (&mode, record) = bytes.split_first()?;
        let mut profile = Self::read_payload(record, extended)?;
        let mode = if has_flags {
            profile.low_load_mode_enabled = mode & LOW_LOAD_FLAG != 0;
            mode & !LOW_LOAD_FLAG
        } else {
            mode
        };
        profile.target = match (mode, profile.target) {
            (0, Binding::Diablo) => Binding::Unselected,
            (1, Binding::Diablo) => Binding::Everywhere,
            (2, Binding::Diablo) => Binding::Poe,
            (3, Binding::Diablo) => Binding::Diablo,
            (4, m @ Binding::Manual(_)) => m,
            _ => return None,
        };
        Some(profile)
    }
}

#[cfg(test)]
mod migration {
    use super::*;
    fn old(name: &str) -> Profile {
        let mut p = Profile::new(name);
        p.rows.insert(
            5,
            Row {
                key: 6,
                ..Row::EMPTY
            },
        );
        p.choose_target(Binding::Diablo, false);
        p
    }
    fn v1(names: &[&str]) -> Vec<u8> {
        let mut b = Config::default().encode()[..32].to_vec();
        b[4] = 1;
        for (i, name) in names.iter().enumerate() {
            let mut profile = old(name);
            if i == 1 {
                profile.target = Binding::Manual("Editor.exe".into())
            }
            b.push(i as u8);
            b.extend(profile.legacy());
        }
        seal(b)
    }
    #[test]
    fn preserve_scope_and_custom_names() {
        for (names, expected) in [
            (vec!["Diablo", "Other"], "General"),
            (vec!["Personal", "Diablo"], "Personal"),
            (vec!["Diablo", "general"], "Diablo"),
            (vec!["diablo", "Other"], "diablo"),
        ] {
            let cfg = Config::decode(&v1(&names)).unwrap();
            assert_eq!(cfg.active().name, expected);
            assert_eq!(cfg.active().target, Binding::Diablo);
            let user = cfg.profiles[1].as_ref().unwrap();
            assert_eq!(user.name, names[1]);
            assert_eq!(user.target.manual(), "Editor.exe");
            assert_eq!(Config::decode(&cfg.encode()).unwrap(), cfg);
            let mut file = b"TKP3\x01\0\0\0".to_vec();
            file.extend(user.legacy());
            assert_eq!(Profile::import(&seal(file)).as_ref(), Some(user));
        }
        let mut file = b"TKP3\x01\0\0\0".to_vec();
        file.extend(old("Diablo").legacy());
        let p = Profile::import(&seal(file)).unwrap();
        assert_eq!(p.name, "Diablo");
        assert_eq!(p.target, Binding::Diablo);
    }
    #[test]
    fn inconsistent_or_unknown_mode_fails_closed() {
        for (exe, bad) in [("", 4), ("", 5), ("App.exe", 1), ("App.exe", 3)] {
            let mut p = Profile::new("User");
            if !exe.is_empty() {
                p.target = Binding::Manual(exe.into());
            }
            let mut b = p.export();
            b.truncate(b.len() - 4);
            b[8] = bad;
            assert!(Profile::import(&seal(b)).is_none());
        }
    }
}

#[cfg(test)]
mod variable_format {
    use super::*;
    #[test]
    fn invalid_count_flags_rows_and_malformed_padding_are_rejected() {
        let mut p = Profile::new("General");
        assert!(p.append());
        let data = p.export();
        for (offset, value) in [
            (13, 0),
            (13, 16),
            (14, 2),
            (14, 3),
            (15, 255),
            (15 + 4 * 10, 1),
            (15 + 4 * 39, 1),
            (15 + 4 * 54, 1),
        ] {
            let mut raw = data[..data.len() - 4].to_vec();
            raw[offset] = value;
            assert!(Profile::import(&seal(raw)).is_none(), "offset {offset}");
        }
        for i in 0..data.len() {
            assert!(Profile::import(&data[..i]).is_none());
        }
        assert!(p.legacy().is_empty());
    }

    #[test]
    fn ten_rows_keep_assignments_preference_and_explicit_mode() {
        for version in 2..=4 {
            let mut c = Config::default();
            let p = c.edit();
            p.rows.insert(
                5,
                Row {
                    key: 6,
                    on: true,
                    ms: 140,
                    hold: true,
                },
            );
            p.name = "PoE".into();
            p.choose_target(Binding::Diablo, false);
            if version >= 3 {
                p.hot = keys::WHEEL_UP
            }
            p.low_load_mode_enabled = version == 4;
            let bytes = c.encode();
            assert_eq!(bytes[4], version);
            let mut loaded = Config::decode(&bytes).unwrap();
            loaded.edit().infer_target();
            assert_eq!(loaded, c);
            assert_eq!(loaded.encode(), bytes);
            let mut copy = loaded.active().clone();
            copy.name = "New".into();
            copy.append();
            loaded.put(copy, false).unwrap();
            let again = Config::decode(&loaded.encode()).unwrap();
            assert_eq!(again.profiles[0].as_ref(), Some(c.active()));
            assert_eq!(again.active().rows.len(), 11);
        }
    }
}

#[test]
fn file_errors_preserve_validation() {
    use ProfileError::*;
    let mut f = Profile::new("Workspace").export();
    assert!(Profile::parse_file(&f).is_ok());
    assert_eq!(Profile::parse_file(&[]), Err(Empty));
    assert_eq!(Profile::parse_file(b"abcd"), Err(Unknown));
    assert_eq!(Profile::parse_file(&f[..10]), Err(Corrupt));
    f[20] ^= 2;
    assert_eq!(Profile::parse_file(&f), Err(Integrity));
    f[4] = 7;
    assert_eq!(Profile::parse_file(&f), Err(Version));
}

#[test]
fn exported_profile_only_changes_name_and_checksum_when_renamed() {
    let mut p = Profile::new("Before");
    p.choose_target(Binding::Everywhere, false);
    p.rows[0].on = true;
    p.rows[0].hold = true;
    let a = p.export();
    let mut imported = Profile::import(&a).unwrap();
    assert_eq!(imported, p);
    assert_eq!(imported.export(), a);
    imported.name = "After".into();
    let b = imported.export();
    let end = a.len() - 4;
    let name = end - 2 - 260 * 2 - 41 * 2;
    assert_eq!(a[..name], b[..name]);
    assert_ne!(a[name..name + 82], b[name..name + 82]);
    assert_eq!(a[name + 82..end], b[name + 82..end]);
    assert_ne!(a[end..], b[end..]);
    let mut restored = Profile::import(&b).unwrap();
    restored.name = p.name.clone();
    assert_eq!(p, restored);
}
