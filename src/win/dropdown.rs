use super::*;
use hecloop::search::{Category, Index, Query};

#[derive(Default)]
pub struct Editor {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
    pub points: RefCell<Vec<(usize, i32)>>,
    pub dragging: bool,
}
impl Editor {
    pub fn range(&self) -> std::ops::Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }
    pub fn move_to(&mut self, pos: usize, select: bool) {
        if !select {
            self.anchor = pos
        }
        self.caret = pos;
    }
    pub fn replace(&mut self, input: &str) {
        let r = self.range();
        let left = 128usize
            .saturating_sub(self.text.chars().count() - self.text[r.clone()].chars().count());
        let value: String = input
            .chars()
            .filter(|c| !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}'))
            .take(left)
            .collect();
        if value.is_empty() && !input.is_empty() {
            return;
        }
        let end = r.start + value.len();
        self.text.replace_range(r, &value);
        self.move_to(end, false);
        self.points.get_mut().clear()
    }
    // Numeric edits preserve every character, including invalid separators.
    // A rejected oversized paste must never leave a valid prefix behind.
    pub fn number(&mut self, input: &str) {
        let r = self.range();
        let start = r.start;
        let value = if self.text.len() - r.len() + input.len() > 256
            || input.chars().any(char::is_control)
        {
            "…"
        } else {
            input
        };
        self.text.replace_range(r, value);
        self.move_to(start + value.len(), false);
        self.points.get_mut().clear();
    }
    fn boundary(&self, right: bool, word: bool) -> usize {
        let s = &self.text;
        if right {
            let tail = &s[self.caret..];
            if !word {
                return self.caret + tail.chars().next().map_or(0, char::len_utf8);
            }
            let rest = tail
                .trim_start_matches(|c: char| !c.is_whitespace())
                .trim_start();
            s.len() - rest.len()
        } else {
            let head = &s[..self.caret];
            if !word {
                return head.char_indices().next_back().map_or(0, |(i, _)| i);
            }
            head.trim_end()
                .trim_end_matches(|c: char| !c.is_whitespace())
                .len()
        }
    }
    pub fn arrow(&mut self, right: bool, ctrl: bool, shift: bool) {
        let r = self.range();
        let pos = if !shift && !ctrl && !r.is_empty() {
            if right { r.end } else { r.start }
        } else {
            self.boundary(right, ctrl)
        };
        self.move_to(pos, shift)
    }
    pub fn delete(&mut self, right: bool, word: bool) {
        if self.range().is_empty() {
            self.anchor = self.boundary(right, word)
        }
        self.replace("")
    }
    pub fn hit(&mut self, x: i32, shift: bool, double: bool) {
        let pos = self
            .points
            .get_mut()
            .iter()
            .min_by_key(|(_, v)| v.abs_diff(x))
            .map_or(self.text.len(), |p| p.0);
        self.move_to(pos, shift);
        if double {
            self.anchor = self.text[..pos]
                .trim_end_matches(|c: char| !c.is_whitespace())
                .len();
            self.caret = self.text.len()
                - self.text[pos..]
                    .trim_start_matches(|c: char| !c.is_whitespace())
                    .len();
        }
    }
}

#[derive(Default)]
pub struct Choice {
    pub id: usize,
    pub name: String,
    pub subtitle: String,
    pub badge: Badge,
    pub group: Option<Category>,
    pub index: std::rc::Rc<Index>,
    pub pid: String,
}
impl Choice {
    pub fn keys(cat: Catalog, en: bool) -> Vec<Self> {
        // Only two catalogs and two languages exist. Keep their immutable terms
        // across menu openings without retaining user queries or process data.
        type Terms = std::collections::HashMap<(bool, bool, usize), std::rc::Rc<Index>>;
        thread_local! {static CACHE:RefCell<Terms>=RefCell::default();}
        cat.ids()
            .iter()
            .map(|&id| Self {
                id,
                name: cat.name(id, en).into(),
                index: CACHE.with(|cache| {
                    cache
                        .borrow_mut()
                        .entry((cat == Catalog::Action, en, id))
                        .or_insert_with(|| Index::key(cat, id, en).unwrap().into())
                        .clone()
                }),
                group: Category::of(cat, id),
                ..Default::default()
            })
            .collect()
    }
    pub fn profile(id: usize, p: &Profile, en: bool) -> Self {
        let badge = Badge::for_profile(&p.target, &p.name);
        let subtitle = match &p.target {
            Binding::Diablo => "Diablo",
            Binding::Poe => "Path of Exile",
            Binding::Everywhere => language::setting(0, en),
            Binding::Manual(exe) => exe,
            Binding::Unselected => {
                if en {
                    "No target selected"
                } else {
                    "Цель не выбрана"
                }
            }
        };
        let subtitle = format!("{} / {} · {}", p.enabled_rows(), p.rows.len(), subtitle);
        Self {
            id,
            name: p.name.clone(),
            subtitle,
            badge,
            index: Index::profile(&p.name, &p.target, badge).into(),
            ..Default::default()
        }
    }
    pub fn process(i: usize, p: &processes::Process) -> Self {
        let title = if p.exe.eq_ignore_ascii_case(&p.title)
            || p.title.contains(":\\")
            || p.title.contains("\\\\")
            || p.title.contains(":/")
            || p.title
                .split_whitespace()
                .any(|word| word.starts_with('/') && word[1..].contains('/'))
        {
            ""
        } else {
            &p.title
        };
        Self {
            id: i + 1,
            name: if title.is_empty() {
                p.exe.clone()
            } else {
                title.into()
            },
            subtitle: if title.is_empty() {
                String::new()
            } else {
                p.exe.clone()
            },
            pid: format!("PID {}", p.pid),
            index: Index::process(&p.exe, title, p.pid).into(),
            ..Default::default()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FocusPart {
    Edit,
    Results,
    Clear,
}
pub struct Popup {
    pub list: List,
    pub box_: Rect,
    pub all: Vec<Choice>,
    pub filtered: Vec<usize>,
    ranked: Vec<(u8, usize)>,
    pub has_clear: bool,
    pub top: usize,
    pub cursor: usize,
    pub selected: usize,
    pub editor: Editor,
    pub drag: Option<i32>,
    pub disable_delete: bool,
    pub row: Option<(usize, usize)>,
    pub protect: bool,
    pub bound: bool,
    pub spin: u8,
    pub resize_from: Option<(std::time::Instant, i32)>,
    pub hover: Option<usize>,
    pub focus: FocusPart,
    pub last_tip: std::cell::Cell<Option<Rect>>,
    pub loading: bool,
    pub error: bool,
    pub rows: Vec<(usize, Option<Rect>, Rect)>,
    anchor: Rect,
    above: bool,
    cap: i32,
    limit: usize,
}
const START: i32 = 70;
const HEADER: i32 = 28;
pub(super) const SEPARATOR_HEIGHT: i32 = 1;
pub(super) const SEPARATOR_AFTER: i32 = 4;
const GROUP_BREAK: i32 = 6 + SEPARATOR_HEIGHT + SEPARATOR_AFTER;
impl Popup {
    pub fn new(
        list: List,
        anchor: Rect,
        layout: &Layout,
        all: Vec<Choice>,
        selected: usize,
        disable_delete: bool,
    ) -> Self {
        let w = match list {
            List::Manage => 278,
            List::Profiles => anchor.w.max(370),
            List::Processes => 540,
            _ => anchor.w.max(330),
        };
        let x = if list == List::Processes {
            anchor.x + anchor.w - w
        } else {
            anchor.x
        };
        let below = layout.h - anchor.y - anchor.h - 14;
        let above = anchor.y - 78;
        let cap = if list == List::Manage {
            if all.len() == 4 { 178 } else { 264 }
        } else {
            410
        };
        let flip = below < cap && above > below;
        let mut p = Self {
            list,
            box_: rect(x.clamp(8, layout.w - w - 8), 0, w, 0),
            all,
            filtered: Vec::new(),
            ranked: Vec::new(),
            has_clear: false,
            top: 0,
            cursor: 0,
            selected,
            editor: Editor::default(),
            drag: None,
            disable_delete,
            row: None,
            protect: false,
            bound: list == List::Processes,
            spin: 0,
            resize_from: None,
            hover: None,
            focus: if list == List::Manage {
                FocusPart::Results
            } else {
                FocusPart::Edit
            },
            last_tip: Default::default(),
            loading: false,
            error: false,
            rows: Vec::with_capacity(14),
            anchor,
            above: flip,
            cap: cap.min(if flip { above } else { below }),
            limit: 0,
        };
        p.rebuild();
        p
    }
    pub fn visible_height(&self, now: std::time::Instant) -> i32 {
        if let Some((at, h)) = self.resize_from {
            let f = hecloop::motion::ease(
                (now.saturating_duration_since(at).as_secs_f32() / 0.115).min(1.),
            );
            h + ((self.box_.h - h) as f32 * f).round() as i32
        } else {
            self.box_.h
        }
    }
    pub fn detail_area(&self, layout: &Layout) -> Rect {
        let d = self.box_;
        let right = layout.w - d.x - d.w;
        let w = (right.max(d.x) - 22).min(520);
        rect(
            if right > d.x {
                d.x + d.w + 8
            } else {
                d.x - w - 8
            },
            76,
            w,
            layout.h - 84,
        )
    }
    pub fn placeholder(&self, en: bool) -> &'static str {
        let (eng, ru) = match self.list {
            List::Actions(_) => ("Search keys…", "Поиск клавиш…"),
            List::Hotkeys => ("Search hotkeys…", "Поиск горячих клавиш…"),
            List::Processes => ("Search windows or processes…", "Поиск окон и процессов…"),
            List::Profiles => ("Search profiles…", "Поиск профилей…"),
            List::Manage => ("", ""),
        };
        if en { eng } else { ru }
    }
    pub fn field(&self) -> Rect {
        let d = self.box_;
        rect(
            d.x + 8,
            d.y + 8,
            d.w - 16 - if self.list == List::Processes { 42 } else { 0 },
            34,
        )
    }
    pub fn refresh(&self) -> Rect {
        let f = self.field();
        rect(f.x + f.w + 8, f.y, 34, 34)
    }
    pub fn disabled(&self, i: usize) -> bool {
        if let Some((k, n)) = self.row {
            return match i {
                0 => n >= MAX_ACTION_ROWS,
                1 => k == 0,
                2 => k + 1 == n,
                3 => n <= 1,
                _ => true,
            };
        }
        i == 5 && self.disable_delete || self.protect && matches!(i, 2 | 5)
    }
    pub fn erase(&self) -> Rect {
        let f = self.field();
        rect(f.x + f.w - 32, f.y, 32, f.h)
    }
    pub fn footer(&self) -> Rect {
        let d = self.box_;
        rect(d.x + 8, d.y + d.h - 41, d.w - 16, 34)
    }
    fn reserved(&self) -> i32 {
        START + if self.bound { 48 } else { 8 }
    }
    fn height(&self) -> i32 {
        if matches!(self.list, List::Processes | List::Profiles) {
            50
        } else {
            32
        }
    }
    fn group(&self, i: usize) -> Option<Category> {
        if self.editor.text.trim().is_empty() {
            self.all[self.filtered[i]].group
        } else {
            None
        }
    }
    fn starts_group(&self, i: usize, top: usize) -> bool {
        self.group(i).is_some() && (i == top || self.group(i) != self.group(i - 1))
    }
    pub fn rebuild(&mut self) {
        let q = Query::new(&self.editor.text);
        self.filtered.clear();
        if q.empty() {
            self.filtered.extend(0..self.all.len());
        } else {
            self.ranked.clear();
            self.ranked.extend(
                self.all
                    .iter()
                    .enumerate()
                    .filter_map(|(i, c)| Some((c.index.rank(&q)?, i))),
            );
            self.ranked.sort_unstable();
            self.filtered.extend(self.ranked.iter().map(|&(_, i)| i));
        }
        self.hover = None;
        self.drag = None;
        self.cursor = if q.empty() {
            self.filtered
                .iter()
                .position(|&i| self.all[i].id == self.selected)
                .unwrap_or(0)
        } else {
            0
        };
        let n = self.filtered.len();
        self.limit = 0;
        let mut h = 0;
        if self.list == List::Manage {
            self.box_.h = self.cap
        } else {
            for i in (0..n).rev() {
                let header =
                    self.group(i).is_some() && (i + 1 == n || self.group(i) != self.group(i + 1));
                // Walking backwards, the last row of each group pays for
                // its sticky heading and, between groups, the separator.
                let next = h
                    + self.height()
                    + HEADER * i32::from(header)
                    + GROUP_BREAK * i32::from(header && i + 1 != n);
                if next + self.reserved() > self.cap {
                    self.limit = i + 1;
                    break;
                }
                h = next;
            }
            self.box_.h = if self.limit > 0 {
                self.cap
            } else {
                (self.reserved() + if n == 0 { 36 } else { h }).min(self.cap)
            };
        }
        self.box_.y = if self.above {
            self.anchor.y - 6 - self.cap
        } else {
            self.anchor.y + self.anchor.h + 6
        };
        self.top = 0;
        self.reveal();
    }
    fn layout_rows(&mut self) {
        self.rows.clear();
        if self.list == List::Manage {
            return;
        }
        let d = self.box_;
        let mut y = d.y + START;
        let w = d.w - if self.limit > 0 { 22 } else { 14 };
        for i in self.top..self.filtered.len() {
            let starts = self.starts_group(i, self.top);
            if starts && i != self.top {
                y += GROUP_BREAK;
            }
            let header = starts.then(|| rect(d.x + 7, y, w, HEADER));
            if header.is_some() {
                y += HEADER
            }
            let row = rect(d.x + 7, y, w, self.height());
            y += row.h;
            if y > d.y + d.h + START - self.reserved() {
                break;
            }
            self.rows.push((i, header, row));
        }
    }
    fn reveal(&mut self) {
        self.top = self
            .top
            .min(self.cursor)
            .max((self.cursor + 1).saturating_sub((self.cap / self.height()) as usize))
            .min(self.limit);
        self.layout_rows();
        while self.top < self.limit && self.cursor >= self.top + self.rows.len() {
            self.top += 1;
            self.layout_rows();
        }
    }
    pub fn restore_view(&mut self, top: usize, entry: Option<usize>) {
        self.scroll_to(top);
        if let Some(pos) =
            entry.and_then(|id| self.filtered.iter().position(|&i| self.all[i].id == id))
        {
            self.cursor = pos;
            if self.focus == FocusPart::Results {
                self.reveal();
            }
        }
    }
    pub fn scroll_to(&mut self, top: usize) {
        self.top = top.min(self.limit);
        self.hover = None;
        self.layout_rows();
        self.cursor = self
            .cursor
            .clamp(self.top, self.top + self.rows.len().saturating_sub(1));
    }
    pub fn active(&self) -> Option<usize> {
        (self.list == List::Manage || self.rows.iter().any(|r| r.0 == self.cursor))
            .then_some(self.cursor)
    }
    pub fn limit(&self) -> usize {
        self.limit
    }
    pub fn track(&self) -> Rect {
        let d = self.box_;
        rect(d.x + d.w - 15, d.y + START, 14, d.h - self.reserved())
    }
    pub fn scroll(&self) -> Rect {
        let t = self.track();
        let h = (t.h * (self.filtered.len() - self.limit) as i32
            / self.filtered.len().max(1) as i32)
            .clamp(24, t.h);
        rect(
            t.x + 4,
            t.y + (t.h - h) * self.top as i32 / self.limit.max(1) as i32,
            5,
            h,
        )
    }
    pub fn action(&self, i: usize) -> Rect {
        let d = self.box_;
        rect(
            d.x + 7,
            d.y + 8 + 38 * i as i32 + 10 * (i >= 3) as i32 + 10 * (i >= 5) as i32,
            d.w - 14,
            38,
        )
    }
    pub fn index(&self, x: i32, y: i32) -> Option<usize> {
        if self.list == List::Manage {
            return (0..self.all.len()).find(|&i| !self.disabled(i) && self.action(i).has(x, y));
        }
        self.rows.iter().find(|r| r.2.has(x, y)).map(|r| r.0)
    }
    pub fn step(&mut self, delta: i32) {
        self.focus = FocusPart::Results;
        self.cursor = (self.cursor as i32 + delta)
            .clamp(0, self.filtered.len().saturating_sub(1) as i32) as usize;
        if self.list == List::Manage && self.disabled(self.cursor) {
            let next = if delta > 0 {
                self.cursor + 1
            } else {
                self.cursor.saturating_sub(1)
            };
            self.cursor = if next < self.all.len() && !self.disabled(next) {
                next
            } else {
                (0..self.all.len())
                    .filter(|i| !self.disabled(*i))
                    .min_by_key(|i| i.abs_diff(self.cursor))
                    .unwrap_or(0)
            };
        }
        self.reveal();
    }
    pub fn insert(&mut self, s: &str) {
        self.focus = FocusPart::Edit;
        self.editor.replace(s);
        self.rebuild()
    }
    pub fn clear(&mut self) {
        self.editor = Editor::default();
        self.focus = FocusPart::Edit;
        self.rebuild()
    }
    pub fn escape(&mut self) -> bool {
        if self.editor.text.is_empty() {
            return true;
        }
        self.clear();
        false
    }
    pub fn tab(&mut self, reverse: bool) {
        use FocusPart::*;
        self.focus = match (self.focus, reverse) {
            (Edit, false) | (Clear, true) => Results,
            (Results, false) | (Edit, true) if self.bound => Clear,
            _ => Edit,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn keys(layout: &Layout, c: Control) -> Popup {
        let list = match c {
            Control::Key(i) => List::Actions(i),
            _ => List::Hotkeys,
        };
        Popup::new(
            list,
            layout.at(c),
            layout,
            Choice::keys(list.catalog().unwrap(), false),
            66,
            false,
        )
    }
    #[test]
    fn unicode_edit_word_motion_clipboard_and_pointer() {
        let mut e = Editor::default();
        e.replace("Я");
        e.replace("✨🙂\r\n ");
        e.replace("Mouse");
        assert_eq!(e.text, "Я✨🙂 Mouse");
        e.arrow(false, true, true);
        assert_eq!(&e.text[e.range()], "Mouse");
        e.replace("привет");
        e.delete(false, true);
        assert_eq!(e.text, "Я✨🙂 ");
        e.move_to(0, false);
        e.delete(true, false);
        e.arrow(true, false, false);
        e.delete(true, false);
        assert_eq!(e.text, "✨ ");
        e.replace("Да");
        e.move_to(0, false);
        e.delete(true, true);
        assert!(e.text.is_empty());
        e.replace("й abc 🙂");
        e.points.get_mut().extend([
            (0, 0),
            (2, 10),
            (3, 15),
            (4, 21),
            (5, 28),
            (6, 35),
            (7, 41),
            (11, 51),
        ]);
        e.hit(28, false, true);
        assert_eq!(&e.text[e.range()], "abc");
        e.hit(11, false, false);
        e.hit(40, true, false);
        assert_eq!(&e.text[e.range()], " abc ");
        e.replace("");
        assert_eq!(e.text, "й🙂");
        e.move_to(0, true);
        e.move_to(e.text.len(), false);
        e.move_to(0, true);
        e.replace(&"🦊".repeat(150));
        assert_eq!(e.text.chars().count(), 128);
        e.delete(false, false);
        assert_eq!(e.text.chars().count(), 127)
    }
    #[test]
    fn first_char_filter_escape_and_actual_selection() {
        let layout = Layout::new(1080, 754, 96);
        let mut m = keys(&layout, Control::Hot);
        assert_eq!(m.focus, FocusPart::Edit);
        m.insert("f");
        assert_eq!(m.editor.text, "f");
        m.insert("1");
        assert_eq!(m.filtered.len(), 3);
        assert_eq!(m.selected, 66);
        assert_eq!(m.all[m.filtered[m.active().unwrap()]].id, 0);
        assert!(m.rows.iter().all(|r| r.1.is_none()));
        assert!(
            m.rows
                .iter()
                .all(|r| m.all[m.filtered[r.0]].group.is_some())
        );
        m.hover = Some(2);
        m.tab(false);
        assert_eq!(m.focus, FocusPart::Results);
        m.step(1);
        assert_eq!(m.active(), Some(1));
        assert_eq!(m.selected, 66);
        m.tab(true);
        assert_eq!(m.focus, FocusPart::Edit);
        m.insert("no-match");
        assert_eq!(m.active(), None);
        assert!(!m.escape());
        assert_eq!(m.filtered.len(), 37);
        assert_eq!(m.all[m.filtered[m.active().unwrap()]].id, 66);
        assert!(m.escape());
        m.insert("скм");
        m.clear();
        assert_eq!(m.focus, FocusPart::Edit);
        assert_eq!(m.filtered.len(), 37);
    }
    #[test]
    fn process_results_arrive_without_resetting_editor_or_binding() {
        let layout = Layout::new(1080, 754, 96);
        let mut m = Popup::new(
            List::Processes,
            layout.at(Control::Process),
            &layout,
            vec![],
            2,
            false,
        );
        m.loading = true;
        m.insert("PrObE");
        m.editor.move_to(2, true);
        assert_eq!(m.active(), None);
        assert_eq!(m.focus, FocusPart::Edit);
        let mut entries = Vec::new();
        for (id, pid) in [(1, 200), (2, 201)] {
            entries.push(Choice {
                id,
                index: Index::process("probe.exe", "Window", pid).into(),
                ..Default::default()
            })
        }
        m.all = entries;
        m.loading = false;
        m.rebuild();
        assert_eq!(m.editor.text, "PrObE");
        assert_eq!(m.editor.caret, 2);
        assert_eq!(m.editor.anchor, 5);
        assert_eq!(m.filtered, [0, 1]);
        assert_eq!(m.selected, 2);
        assert_eq!(m.focus, FocusPart::Edit);
        m.clear();
        assert_eq!(m.active(), Some(1));
        m.insert("7727");
        assert_eq!(m.active(), None);
        let r = m.footer();
        assert_eq!(m.index(r.x + 3, r.y + 3), None);
        m.tab(true);
        assert_eq!(m.focus, FocusPart::Clear);
        m.tab(false);
        assert_eq!(m.focus, FocusPart::Edit)
    }
    #[test]
    fn upward_search_is_stationary() {
        let mut l = Layout::for_rows(1080, 754, 96, 15);
        l.reveal(14);
        let mut p = keys(&l, Control::Key(14));
        assert!(p.above);
        let field = p.field();
        for t in ["F", "1", "1", "x"] {
            p.insert(t);
            assert_eq!(field, p.field());
            assert!(!p.box_.overlaps(l.at(Control::Key(14))));
        }
        p.clear();
        assert_eq!(field, p.field());
    }
    #[test]
    fn short_results_fit_without_moving_search() {
        for list in [
            List::Actions(0),
            List::Hotkeys,
            List::Profiles,
            List::Processes,
        ] {
            for anchor in [rect(200, 80, 320, 34), rect(200, 620, 320, 34)] {
                let layout = Layout::new(1080, 754, 96);
                let choices = (1..=30)
                    .map(|id| Choice {
                        id,
                        index: Index::process("probe.exe", "Window", id as u32 + 100).into(),
                        ..Default::default()
                    })
                    .collect();
                let mut m = Popup::new(list, anchor, &layout, choices, 18, false);
                let field = m.field();
                m.scroll_to(4);
                m.focus = FocusPart::Results;
                m.rebuild();
                m.restore_view(4, Some(6));
                assert_eq!((m.top, m.cursor), (4, 5));
                for n in [2, 1, 0] {
                    m.all.truncate(n);
                    m.clear();
                    m.insert("probe");
                    assert_eq!(m.field(), field);
                    assert_eq!(m.limit(), 0);
                    assert_eq!(
                        m.box_.h,
                        m.reserved() + if n == 0 { 36 } else { n as i32 * m.height() }
                    );
                    assert_eq!(m.rows.len(), n);
                    assert_eq!(m.active().is_some(), n != 0);
                }
            }
        }
    }
    #[test]
    fn badges_are_independent_of_serialized_state() {
        let mut p = Profile::new("D4 Hero");
        p.choose_target(Binding::Everywhere, false);
        p.rows[0].hold = true;
        p.hot = 68;
        let original = p.export();
        let choice = Choice::profile(2, &p, true);
        assert_eq!(choice.subtitle, "0 / 9 · Work everywhere");
        assert_eq!(choice.badge, Badge::Diablo);
        for mode in [1, 2, 3] {
            let mut edit = ProfileDialog::new(p.clone(), mode);
            edit.insert("P2 Ranger");
            assert_eq!(edit.badge, Badge::Poe);
            assert_eq!(edit.p.target, p.target);
            assert_eq!(edit.p.rows, p.rows);
            assert_eq!(edit.p.hot, p.hot);
            let copy = Profile::import(&edit.p.export()).unwrap();
            assert_eq!(copy, edit.p);
            assert_eq!(Choice::profile(0, &copy, false).badge, Badge::Poe);
            edit.p.target = Binding::Diablo;
            assert_eq!(Choice::profile(0, &edit.p, true).badge, Badge::Diablo);
        }
        assert_eq!(p.export(), original);
    }
    #[test]
    fn sticky_headers_visible_cursor_and_adaptive_bounds() {
        use Control::*;
        for dpi in [96, 120, 144, 168, 192] {
            for (w, h) in [
                (660, 496),
                (960, 700),
                (1080, 754),
                (1280, 720),
                (1366, 768),
                (1920, 1080),
                (1920, 1200),
                (2560, 1440),
                (2560, 1600),
                (3840, 2160),
            ] {
                let mut l = Layout::for_rows(w, h, dpi, MAX_ACTION_ROWS);
                for brand in [94, 110, 132] {
                    l.align_profile(brand);
                    let a = l.at(Profile);
                    let b = l.at(Manage);
                    assert_eq!(a.x, l.left.x.max(74 + brand + 32));
                    assert!(a.w > 0);
                    assert_eq!(a.x + a.w + 8, b.x);
                    assert!(b.x + b.w < l.at(Theme(false)).x);
                    assert_eq!(l.hit(a.x + 1, a.y + 1), Some(Profile));
                    assert_eq!(l.hit(a.x + a.w + 2, a.y + 1), None);
                }
                for c in (0..MAX_ACTION_ROWS).map(Key).chain([Hot, Profile, Process]) {
                    if let Key(i) = c {
                        l.reveal(i);
                    }
                    let anchor = l.at(c);
                    assert!(l.interactive(c));
                    let mut m = if matches!(c, Profile | Process) {
                        let list = if c == Profile {
                            List::Profiles
                        } else {
                            List::Processes
                        };
                        Popup::new(
                            list,
                            anchor,
                            &l,
                            (0..25)
                                .map(|id| Choice {
                                    id,
                                    ..Default::default()
                                })
                                .collect(),
                            12,
                            false,
                        )
                    } else {
                        keys(&l, c)
                    };
                    let d = m.box_;
                    assert!(
                        d.y >= 62
                            && d.x > 0
                            && d.x + d.w <= l.w
                            && d.y + d.h <= l.h
                            && !d.overlaps(anchor)
                    );
                    let field = m.field();
                    for top in 0..=m.limit() {
                        m.scroll_to(top);
                        assert!(m.active().is_some());
                        assert_eq!(field, m.field());
                        let scroll = m.scroll();
                        assert!(
                            scroll.y >= m.track().y
                                && scroll.y + scroll.h <= m.track().y + m.track().h
                        );
                        let mut bottom = field.y + field.h;
                        for &(i, heading, r) in &m.rows {
                            if let Some(header) = heading {
                                if i == m.top {
                                    assert_eq!(header.y, d.y + START);
                                } else {
                                    assert_eq!(header.y - bottom, 6 + 1 + 4);
                                    for y in bottom..header.y {
                                        assert_eq!(m.index(header.x + 10, y), None);
                                    }
                                }
                                assert!(m.index(header.x + 2, header.y + 1).is_none());
                                bottom = header.y + header.h
                            }
                            assert!(r.y >= bottom && r.w > 0 && r.h > 0 && !r.overlaps(scroll));
                            assert_eq!(m.index(r.x + 1, r.y + 1), Some(i));
                            bottom = r.y + r.h;
                        }
                        assert!(bottom <= d.y + d.h);
                        if c == Process {
                            assert!(bottom <= m.footer().y)
                        }
                        if m.list.catalog().is_some() {
                            assert!(m.rows[0].1.is_some())
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn interval_edits_never_join_digits_across_invalid_input() {
    for input in [
        "",
        "0",
        "1",
        "9",
        "10",
        "11",
        "000100",
        "499",
        "500",
        "501",
        "599999",
        "600000",
        "600001",
        "9999999999999",
        "-1",
        "-10",
        "--1",
        "-500",
        "0,5",
        "１2３",
        "1−0",
        &(u64::from(u32::MAX) + 1).to_string(),
        "–1",
        "+100",
        "1-5",
        "10a5",
        "1.5",
        "1,5",
        "0.5",
        "10.5",
        "100.25",
        "500,50",
        "1.000",
        " ",
        " 1",
        "1 ",
        "−1",
    ] {
        for paste in [true, false] {
            let mut e = Editor::default();
            e.number("999");
            e.anchor = 0;
            if paste {
                e.number(input)
            } else {
                e.number("");
                for ch in input.chars() {
                    e.number(ch.encode_utf8(&mut [0; 4]));
                }
            }
            assert_eq!(e.text, input);
            let valid = matches!(
                input,
                "1" | "9" | "10" | "11" | "000100" | "499" | "500" | "501" | "599999" | "600000"
            );
            assert_eq!(parse_interval(&e.text, false).is_some(), valid);
            e.anchor = 0;
            e.number("2.3");
            e.anchor = 0;
            e.number("-1");
            e.move_to(0, false);
            e.delete(true, false);
            assert_eq!(e.text, "1");
            e.number(&"0".repeat(500));
            assert!(parse_interval(&e.text, false).is_none());
        }
    }
}
