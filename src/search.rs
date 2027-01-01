//! Display-only search. No normalized value is written to a profile or a process pin.
use crate::{games, keys::Catalog, profiles::Binding};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Mouse,
    Numbers,
    Letters,
    Functions,
    Controls,
    Navigation,
    System,
    Numpad,
    Symbols,
}

impl Category {
    pub fn of(cat: Catalog, id: usize) -> Option<Self> {
        use Category::*;
        if !cat.supports(id) {
            return None;
        }
        Some(match cat {
            Catalog::Action => match id {
                0..=9 => Numbers,
                10..=35 => Letters,
                36..=46 | 118 => Functions,
                59..=66 => Controls,
                68..=77 => Navigation,
                85..=99 => Numpad,
                100..=110 => Symbols,
                _ => Mouse,
            },
            Catalog::Activation => match id {
                0..=10 => Functions,
                80..=94 => Numpad,
                66 | 68 | 70..=75 => System,
                _ => Mouse,
            },
        })
    }
    fn words(self) -> (&'static str, &'static str, &'static str) {
        use Category::*;
        match self {
            Mouse => ("Mouse", "Мышь", "мышка|кнопки мыши"),
            Numbers => ("Numbers", "Цифры", "digits"),
            Letters => ("Letters", "Буквы", ""),
            Functions => (
                "Function keys",
                "Функциональные",
                "f-клавиши|функциональные клавиши",
            ),
            Controls => ("Controls", "Управляющие", ""),
            Navigation => ("Navigation", "Навигация", ""),
            System => ("Navigation & system", "Навигация и системные", ""),
            Numpad => ("Numpad", "Цифровой блок", "num pad|нумпад"),
            Symbols => ("Symbols", "Символы", ""),
        }
    }
    pub fn title(self, en: bool) -> &'static str {
        let (a, b, _) = self.words();
        if en { a } else { b }
    }
}

const US: &str = "\u{60}qwertyuiop[]asdfghjkl;'zxcvbnm,./";
const RU: &str = "ёйцукенгшщзхъфывапролджэячсмитьбю.";
fn alternate(s: &str) -> Option<String> {
    let ru = s.chars().any(|c| ('а'..='я').contains(&c) || c == 'ё');
    let en = s.chars().any(|c| c.is_ascii_alphabetic());
    if ru == en || s.chars().count() < 2 {
        return None;
    }
    let (from, to) = if ru { (RU, US) } else { (US, RU) };
    Some(
        s.chars()
            .map(|c| {
                from.chars()
                    .position(|v| v == c)
                    .and_then(|i| to.chars().nth(i))
                    .unwrap_or(c)
            })
            .collect(),
    )
}

fn gap_char(c: char) -> bool {
    c.is_whitespace() || matches!(c, '_' | '-' | '‑' | '–' | '—' | '‐')
}

// Keep the byte offsets of the original characters, including lowercasing
// expansions. A match must not split an expansion or leave a trailing accent.
fn source_span(text: &str, needle: &str) -> Option<std::ops::Range<usize>> {
    if needle.is_empty() {
        return None;
    }
    let mut flat = String::with_capacity(text.len());
    let mut offsets = Vec::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        if !gap_char(c) {
            offsets.push((flat.len(), at, at + c.len_utf8()));
            flat.extend(c.to_lowercase());
        }
    }
    if flat.is_empty() && text.trim() == needle {
        let i = text.len() - text.trim_start().len();
        return Some(i..i + needle.len());
    }
    let start = flat.find(needle)?;
    let end = start + needle.len();
    let first = offsets.binary_search_by_key(&start, |p| p.0).ok()?;
    let last = if end == flat.len() {
        offsets.len()
    } else {
        offsets.binary_search_by_key(&end, |p| p.0).ok()?
    };
    let from = offsets[first].1;
    let mut to = offsets[last - 1].2;
    for c in text[to..].chars() {
        if !combining(c) {
            break;
        }
        to += c.len_utf8();
    }
    if text[from..].starts_with(combining)
        || text[..from].ends_with('\u{200d}')
        || text[to..].starts_with('\u{200d}')
    {
        return None;
    }
    Some(from..to)
}
fn combining(c: char) -> bool {
    matches!(c,'\u{0300}'..='\u{036f}'|'\u{1ab0}'..='\u{1aff}'|'\u{1dc0}'..='\u{1dff}'|'\u{20d0}'..='\u{20ff}'|'\u{fe00}'..='\u{fe0f}'|'\u{fe20}'..='\u{fe2f}')
}

fn normalized(s: &str) -> String {
    let lower = s.trim().to_lowercase();
    let mut out = String::with_capacity(lower.len());
    let mut gap = false;
    for c in lower.chars() {
        if gap_char(c) {
            gap = !out.is_empty();
        } else {
            if gap {
                out.push(' ');
                gap = false
            }
            out.push(c)
        }
    }
    // Keep literal symbol keys searchable.
    if out.is_empty() { lower } else { out }
}

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub enum Badge {
    #[default]
    Neutral,
    Diablo,
    Poe,
}

fn similar(c: char) -> char {
    match c {
        'о' => 'o',
        'і' => 'i',
        'а' => 'a',
        'е' => 'e',
        'р' => 'p',
        'с' => 'c',
        'в' => 'b',
        'х' => 'x',
        'у' => 'y',
        _ => c,
    }
}
fn part(s: &str, max: u8) -> bool {
    matches!(s.as_bytes(),[d] if (b'1'..=b'0'+max).contains(d))
}
fn series_tokens(text: &str) -> (bool, bool) {
    let words: Vec<_> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let mut diablo = false;
    let mut poe = false;
    for (i, &word) in words.iter().enumerate() {
        let next = words.get(i + 1).copied().unwrap_or("");
        let latin = word.chars().map(similar).collect::<String>();
        let token = latin.as_str();
        let diablo_name = [
            "diablo",
            "диабло",
            "диабла",
            "диабл",
            "дьябло",
            "дьябла",
            "дябло",
            "дябла",
            "діабло",
            "діабла",
            "диябло",
            "диаблушка",
            "диаблочка",
            "дьяблочка",
            "暗黑破坏神",
            "暗黑破壞神",
            "暗黑",
            "디아블로",
            "디아",
            "ディアブロ",
        ];
        diablo |= diablo_name.iter().any(|name| {
            word.strip_prefix(name)
                .is_some_and(|s| matches!(s, "" | "i" | "ii" | "iii" | "iv" | "v") || part(s, 5))
        }) || token.strip_prefix("diablo").is_some_and(|s| {
            matches!(s, "" | "i" | "ii" | "iii" | "iv" | "v" | "immortal") || part(s, 5)
        }) || matches!(
            token,
            "dii" | "diii" | "d2r" | "d2res" | "d2lod" | "d3ros" | "d4voh" | "д2p" | "д2pec"
        ) || (token == "div"
            && words.iter().any(|s| {
                matches!(
                    *s,
                    "rogue"
                        | "barbarian"
                        | "season"
                        | "hardcore"
                        | "voh"
                        | "necromancer"
                        | "sorc"
                        | "hc"
                )
            }))
            || token.strip_prefix(['d', 'д']).is_some_and(|s| {
                part(s, 5)
                    || (s.is_empty() && part(next, 5))
                    || s.strip_prefix("4s")
                        .is_some_and(|v| !v.is_empty() && v.bytes().all(|c| c.is_ascii_digit()))
            });
        poe |= matches!(
            word,
            "поешка" | "поэшка" | "поешечка" | "поеха" | "流放之路" | "流亡黯道"
        ) || matches!(
            (word, next),
            ("путь", "изгнанника" | "изгнания")
                | ("шлях", "вигнанця" | "вигнання")
                | ("path", "exile" | "exiles")
        ) || matches!(
            (word, next, words.get(i + 2).copied()),
            ("path", "of", Some("exile" | "exiles"))
                | ("패스", "오브", Some("엑자일"))
                | ("パス", "オブ", Some("エグザイル"))
        ) || ["poe", "пoe", "пoэ", "pathofexile", "pathofexiles"]
            .iter()
            .any(|name| {
                token
                    .strip_prefix(name)
                    .is_some_and(|s| matches!(s, "" | "i" | "ii" | "iii") || part(s, 3))
            })
            || token
                .strip_prefix(['p', 'п'])
                .is_some_and(|s| part(s, 3) || (s.is_empty() && part(next, 3)));
    }
    (diablo, poe)
}
impl Badge {
    pub fn for_profile(target: &Binding, name: &str) -> Self {
        match target {
            Binding::Diablo => return Self::Diablo,
            Binding::Poe => return Self::Poe,
            Binding::Manual(exe) if games::known(exe).is_some() => return Self::image(exe),
            _ => (),
        }
        let text = normalized(name);
        let (mut d, mut p) = series_tokens(&text);
        // Only translate whole recognizable words, not single letters or class names.
        for word in text.split(|c: char| !c.is_alphabetic()) {
            if word.chars().count() >= 3
                && let Some(other) = alternate(word)
            {
                let (a, b) = series_tokens(&other);
                d |= a;
                p |= b;
            }
        }
        match (d, p) {
            (true, false) => Self::Diablo,
            (false, true) => Self::Poe,
            _ => Self::Neutral,
        }
    }
    fn image(exe: &str) -> Self {
        match games::known(exe) {
            Some(title) if title.starts_with("Path of Exile") => Self::Poe,
            Some(_) => Self::Diablo,
            None => Self::Neutral,
        }
    }
}

fn aliases(key: &str) -> &'static str {
    match key {
        "LButton" => "lmb|left mouse button|left click|лкм|левая кнопка|левый клик",
        "RButton" => "rmb|right mouse button|right click|пкм|правая кнопка|правый клик",
        "MButton" => {
            "mmb|middle mouse button|middle click|скм|средняя кнопка|нажатие колеса|клик колесом"
        }
        "WheelUp" => "scroll up|mouse wheel up|прокрутка вверх",
        "WheelDown" => "scroll down|mouse wheel down|прокрутка вниз",
        "Space" => "spacebar|пробел",
        "Enter" => "return|ввод|энтер",
        "Esc" => "escape|эскейп",
        "Backspace" => "бэкспейс",
        "Ctrl" => "control|контрол|контроль",
        "Shift" => "шифт",
        "Alt" => "альт",
        "Insert" => "ins|вставка",
        "Delete" => "del|удаление",
        "Left" | "Right" | "Up" | "Down" => "arrows|стрелки",
        _ => "",
    }
}

struct Term {
    value: String,
    compact: String,
}
impl Term {
    fn new(value: &str) -> Self {
        let value = normalized(value);
        let compact = value.replace(' ', "");
        Self { value, compact }
    }
    fn score(&self, q: &Self) -> Option<u8> {
        if self.value == q.value {
            Some(0)
        } else if self.compact.starts_with(&q.compact) {
            Some(1)
        } else if self
            .value
            .split_whitespace()
            .any(|w| w.starts_with(&q.value))
        {
            Some(2)
        } else if self.compact.contains(&q.compact) {
            Some(3)
        } else {
            None
        }
    }
}
pub struct Query {
    primary: Term,
    other: Option<Term>,
}
impl Query {
    pub fn new(s: &str) -> Self {
        Self {
            primary: Term::new(s),
            other: alternate(&s.trim().to_lowercase()).map(|s| Term::new(&s)),
        }
    }
    pub fn empty(&self) -> bool {
        self.primary.value.is_empty()
    }
}
#[derive(Default)]
pub struct Index {
    fields: Vec<Term>,
    group: Vec<Term>,
    alias_start: Option<usize>,
}
impl Index {
    fn add(&mut self, s: &str) {
        if !s.is_empty() {
            self.fields.push(Term::new(s))
        }
    }
    fn extend(&mut self, s: &str) {
        for word in s.split('|') {
            self.add(word)
        }
    }
    pub fn key(cat: Catalog, id: usize, en: bool) -> Option<Self> {
        let (a, b, extra) = Category::of(cat, id)?.words();
        let technical = cat.entry(id)?.0;
        let mut index = Self::default();
        index.add(cat.name(id, en));
        index.add(technical);
        index.add(cat.name(id, !en));
        index.alias_start = Some(index.fields.len());
        index.extend(aliases(technical));
        index.group.extend(
            [a, b]
                .into_iter()
                .chain(extra.split('|'))
                .filter(|v| !v.is_empty())
                .map(Term::new),
        );
        Some(index)
    }
    fn game(&mut self, badge: Badge) {
        match badge {
            Badge::Diablo => self.extend("Diablo|Диабло|Діабло"),
            Badge::Poe => self.extend("Path of Exile|PoE|пое|поe|поэ|путь изгнанника"),
            _ => (),
        }
    }
    fn executable(&mut self, exe: &str) {
        self.add(exe);
        if let Some(title) = games::known(exe) {
            self.add(title);
            self.game(Badge::image(exe));
            self.extend(match title {
                "Diablo IV" => "d4|д4|diablo 4",
                "Diablo III" => "d3|д3|diablo 3",
                "Diablo II: Resurrected" => "d2r|d2|д2|д2р",
                "Diablo II" => "d2|д2",
                "Path of Exile 2" => "poe2|пое2|поэ2|p2|п2",
                _ => "",
            })
        }
    }
    pub fn process(exe: &str, title: &str, pid: u32) -> Self {
        let mut index = Self::default();
        index.executable(exe);
        index.add(title);
        index.add(&pid.to_string());
        index.add(&format!("pid {pid}"));
        index
    }
    pub fn profile(name: &str, target: &Binding, badge: Badge) -> Self {
        let mut index = Self::default();
        index.add(name);
        index.game(badge);
        match target {
            Binding::Everywhere => index.extend("work everywhere|работать везде"),
            Binding::Manual(exe) => {
                index.executable(exe);
                index.extend("manual|вручную")
            }
            Binding::Unselected => index.extend("no target selected|цель не выбрана"),
            Binding::Poe => index.extend("auto-detect path of exile|автоопределение path of exile"),
            Binding::Diablo => index.extend("auto-detect diablo|автоопределение diablo"),
        }
        match badge {
            Badge::Diablo => index.extend("d1|d2|d3|d4|d5|д1|д2|д3|д4|д5|d2r|д2р"),
            Badge::Poe => index.extend("poe1|poe2|poe3|пое1|пое2|пое3|p1|p2|p3|п1|п2|п3"),
            _ => (),
        }
        index
    }
    fn direct(&self, q: &Term) -> Option<u8> {
        let best = self
            .fields
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                t.score(q).map(|s| {
                    if self.alias_start.is_some_and(|n| i >= n) {
                        4
                    } else {
                        s
                    }
                })
            })
            .min();
        if best.is_some() {
            return best;
        }
        if q.value.contains(' ')
            && q.value
                .split_whitespace()
                .all(|word| self.fields.iter().any(|t| t.value.contains(word)))
        {
            return Some(3);
        }
        self.group
            .iter()
            .any(|t| t.score(q).is_some_and(|s| s <= 2))
            .then_some(5)
    }
    // Use the same winning layout as rank. A hidden alias or category
    // does not imply a match in the displayed label.
    pub fn highlight<'a>(&self, q: &'a Query) -> Option<&'a str> {
        if q.empty() {
            return None;
        }
        let rank = self.rank(q)?;
        if rank % 6 >= 4 {
            return None;
        }
        Some(if rank >= 6 {
            &q.other.as_ref()?.compact
        } else {
            &q.primary.compact
        })
    }
    pub fn span(text: &str, needle: Option<&str>) -> Option<std::ops::Range<usize>> {
        source_span(text, needle?)
    }
    pub fn rank(&self, q: &Query) -> Option<u8> {
        if q.empty() {
            return Some(0);
        }
        self.direct(&q.primary)
            .or_else(|| self.direct(q.other.as_ref()?).map(|v| v + 6))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Badge::*;
    use Catalog::*;

    fn find(c: Catalog, q: &str, en: bool) -> Vec<usize> {
        let q = Query::new(q);
        let mut found: Vec<_> = c
            .ids()
            .iter()
            .copied()
            .filter_map(|id| Some((Index::key(c, id, en)?.rank(&q)?, id)))
            .collect();
        found.sort_by_key(|p| p.0);
        found.into_iter().map(|(_, i)| i).collect()
    }
    #[test]
    fn both_layouts_and_priorities() {
        for (a, b) in [
            (US, RU),
            (RU, US),
            ("ьщгыу", "mouse"),
            ("ызфсу", "space"),
            ("вшфидщ", "diablo"),
            ("зщу", "poe"),
            ("ыеуфь", "steam"),
            ("црууд", "wheel"),
            ("утеук", "enter"),
        ] {
            assert_eq!(alternate(a).as_deref(), Some(b));
            assert_eq!(alternate(b).as_deref(), Some(a));
        }
        assert_eq!(alternate("a"), None);
        assert_eq!(find(Action, "F1", false), [118, 36 + 8, 36 + 9, 36 + 10]);
        assert_eq!(find(Activation, "f1", true), [0, 9, 10]);
        assert_eq!(find(Action, "1", true)[0], 1);
        assert_eq!(find(Action, "ьщгыу", false).len(), 5);
        assert_eq!(find(Activation, "ьщгыу", true).len(), 3);
        assert_eq!(find(Action, "црууд", false), [116, 117]);
        assert_eq!(find(Action, "ызфсу", true), [59, 63]);
        assert_eq!(find(Action, "утеук", false), [60]);
        assert_eq!(find(Action, "ghj,tk", false), [59]);
        let q = Query::new("зщу");
        assert!(
            Index::process("зщу.exe", "", 2).rank(&q)
                < Index::process("PathOfExile.exe", "", 3).rank(&q)
        );
    }

    #[test]
    fn names_aliases_and_groups_respect_catalog() {
        use Category::*;
        for (cat, counts) in [
            (
                Action,
                vec![
                    (Mouse, 5),
                    (Numbers, 10),
                    (Letters, 26),
                    (Functions, 12),
                    (Controls, 8),
                    (Navigation, 10),
                    (Numpad, 15),
                    (Symbols, 11),
                ],
            ),
            (
                Activation,
                vec![(Mouse, 3), (Functions, 11), (System, 8), (Numpad, 15)],
            ),
        ] {
            let groups: Vec<_> = counts
                .into_iter()
                .flat_map(|(g, n)| std::iter::repeat_n(g, n))
                .collect();
            assert_eq!(cat.ids().len(), groups.len());
            for (i, &id) in cat.ids().iter().enumerate() {
                assert_eq!(Category::of(cat, id), Some(groups[i]));
                let key = cat.entry(id).unwrap().0;
                for en in [false, true] {
                    let index = Index::key(cat, id, en).unwrap();
                    for q in [
                        cat.name(id, en),
                        cat.name(id, !en),
                        key,
                        groups[i].title(!en),
                    ]
                    .into_iter()
                    .chain(aliases(key).split('|'))
                    {
                        assert!(index.rank(&Query::new(q)).is_some(), "{q} / {key}")
                    }
                }
            }
            for id in (0..119).filter(|id| !cat.supports(*id)) {
                assert!(Index::key(cat, id, true).is_none())
            }
            for q in ["G4", "XButton1", "F13", "F24", "capslock"] {
                assert!(find(cat, q, false).is_empty())
            }
        }
        for (name, id) in [
            ("ЛКМ", 111),
            ("right   cLiCk", 112),
            ("СКМ", 113),
            (" Scroll_up ", 116),
            ("mouse-wheel-down", 117),
            ("колесо вниз", 117),
            ("Пробел", 59),
            ("return", 60),
            ("контроль", 65),
            ("PgDn", 77),
            ("PgUp", 76),
        ] {
            assert_eq!(find(Action, name, true)[0], id, "{name}")
        }
        for (q, n) in [
            ("Мышка", 5),
            ("Цифры", 10),
            ("Letters", 26),
            ("F-клавиши", 12),
            ("Управляющие", 8),
            ("Навигация", 10),
            ("Нумпад", 15),
            ("Symbols", 11),
            ("стрелки", 4),
        ] {
            assert_eq!(find(Action, q, true).len(), n, "{q}")
        }
        assert!(find(Activation, "ЛКМ", false).is_empty());
        assert!(find(Activation, "F12", true).is_empty());
        assert!(find(Action, "Pause", true).is_empty());
        assert_eq!(find(Activation, "ScrollLock", false), [66]);
        assert_eq!(find(Activation, "Pause", true), [68]);
    }

    #[test]
    fn process_and_profile_fields() {
        for (exe, title, pid, queries) in [
            ("Diablo IV.exe", "Game", 4820, "Diablo|Diablo iv|diablo_iv"),
            (
                "Diablo IV.exe",
                "Game",
                4820,
                "D4|д4|4820|PID 4820|вшфидщ|game 4820",
            ),
            (
                "PathOfExile2Steam.exe",
                "Ranger",
                98,
                "PoE|poe2|поe|Ranger|зщу",
            ),
            (
                "chrome.exe",
                "YouTube Music",
                712,
                "chrome|chrome.exe|youtube|music chrome",
            ),
            ("Steam.exe", "Library", 13, "ыеуфь"),
        ] {
            let item = Index::process(exe, title, pid);
            for q in queries.split('|') {
                assert!(item.rank(&Query::new(q)).is_some(), "{q}")
            }
            assert!(item.rank(&Query::new("unrelated-process")).is_none());
        }
        for (name, binding, queries) in [
            (
                "Barbarian",
                Binding::Diablo,
                "diablo|barbarian|д4|автоопределение",
            ),
            ("Witch", Binding::Poe, "witch|poe|PathOfExile|зщу"),
            (
                "Browser",
                Binding::Manual("chrome.exe".into()),
                "chrome|browser",
            ),
            (
                "D4 Player",
                Binding::Everywhere,
                "Player|Diablo|Работать везде|work_everywhere",
            ),
        ] {
            let item = Index::profile(name, &binding, Badge::for_profile(&binding, name));
            for q in queries.split('|') {
                assert!(item.rank(&Query::new(q)).is_some(), "{q}")
            }
        }
    }
    #[test]
    fn international_names_and_explicit_precedence() {
        for (expected, words) in [
            (
                Diablo,
                "Diablo|Diablo I|Diablo II|Diablo III|Diablo IV|Diablo1|Diablo2|Diablo3|Diablo4|DiabloII|DiabloIII|DiabloIV-Rogue|Diablo Immortal|Diablo II Resurrected|Diablo 2 Resurrected|Diablo Hellfire|Diablo Lord of Destruction|Diablo Reaper of Souls|Diablo Vessel of Hatred|Диабло|Диабла|Диабл|Дьябло|Дьябла|Дябло|Дябла|Діабло|Діабла|Диябло|Диаблушка|Диаблочка|Дьяблочка|Диабло Иммортал|Диабло Ресурректед|ДіаблоIV|Дьябло2|D2R|D2 R|D2-R|D2_R|D2Res|D2 Resurrected|Д2Р|Д2 Р|Д2Рес|D2LOD|D2 LoD|D3RoS|D3 RoS|D4VoH|D4 VoH|D4S12|D4 Season|D4 Hardcore|D4 HC|D4 SC|DII|DIII|DIV Rogue|暗黑破坏神|暗黑破壞神|暗黑|디아블로|디아|ディアブロ|D4_Barb|d4-sorc|[D4] Necromancer|Barbarian (D4)|Д4 Варвар|Д2Р Паладин|D2R_Hammerdin|Diаblо|вшфидщ",
            ),
            (
                Poe,
                "Path of Exile|PathOfExile|Path Of Exile 1|PathOfExile1|PathOfExile2|Path of Exile II|Path of Exiles|Path Exile|PathOfExiles|PoE|POE|poe|ПОЕ|ПоЕ|Поэ|ПОЭ|ПоЭ|Поешка|Поэшка|Поешечка|Поеха|Путь изгнанника|Путь изгнания|Шлях вигнанця|Шлях вигнання|PoE I|POEI|POEII|POEIII|P2 Monk|P2 Ranger|P2 Witch|P2 HC|P2 SSF|PoE2 HC|PoE2 SSF|PoE League|PoE Standard|流放之路|流亡黯道|패스 오브 엑자일|パス・オブ・エグザイル|POE_Witch|ПОЕ2 Ведьма|PoE3 Test|[POE] League Starter|Ranger • PoE 2|P2_Sorceress|РоE|ПoE|зщу",
            ),
            (
                Neutral,
                "|D|P|Д|П|DI|PO|DIV|General|Work|Browser|Profile 2|MP2 Player|3D4K|Report2026|Poetry|Poem|Dota 2|Project 2|Barbarian|Ranger|Witch|Monk|Necromancer|Sorceress|Warrior|Rogue|Paladin|Season|League|Standard|Hardcore|Test|Build|Character|D4—POE|Diablo + Path of Exile|P2D4|P20|D49",
            ),
        ] {
            for word in words.split('|') {
                assert_eq!(
                    Badge::for_profile(&Binding::Unselected, word),
                    expected,
                    "{word}"
                )
            }
        }
        for (prefix, n, expected) in [
            ("D", 5, Diablo),
            ("Д", 5, Diablo),
            ("P", 3, Poe),
            ("П", 3, Poe),
            ("ПОЕ", 3, Poe),
            ("ПОЭ", 3, Poe),
            ("PoE", 3, Poe),
        ] {
            for i in 1..=n {
                for sep in ["", " ", "  ", "_", "-", ".", "—", "|"] {
                    let name = format!("{prefix}{sep}{i}");
                    assert_eq!(
                        Badge::for_profile(&Binding::Everywhere, &name),
                        expected,
                        "{name}"
                    )
                }
            }
        }
        for (binding, expected) in [
            (Binding::Diablo, Diablo),
            (Binding::Poe, Poe),
            (Binding::Manual("PathOfExile2.exe".into()), Poe),
            (Binding::Manual("D2R.exe".into()), Diablo),
            (Binding::Manual("game.exe".into()), Neutral),
        ] {
            assert_eq!(Badge::for_profile(&binding, "P2 • D4"), expected);
        }
    }
}

#[test]
fn visible_ranges_use_source_bytes_and_winning_layout() {
    let idx = Index::process("Receiver.exe", "Cafe\u{301} — Testing", 7123);
    for (q, field, want) in [
        ("ecei", "Receiver.exe", "ecei"),
        ("PID 71", "PID 7123", "PID 71"),
        ("усуш", "Receiver.exe", "ecei"),
        ("cafe", "Cafe\u{301} — Testing", "Cafe\u{301}"),
        ("test", "Cafe\u{301} — Testing", "Test"),
    ] {
        let query = Query::new(q);
        let range = Index::span(field, idx.highlight(&query)).unwrap();
        assert_eq!(&field[range], want);
    }
    let mouse = Index::key(Catalog::Action, 111, true).unwrap();
    assert!(mouse.highlight(&Query::new("лкм")).is_none());
    assert_eq!(source_span("İzmir  test", "test"), Some(8..12));
    assert_eq!(source_span("İ", "i"), None);
    assert_eq!(source_span("A —  B", "ab"), Some(0..8));
    assert_eq!(source_span("🧑‍💻", "💻"), None);
}
