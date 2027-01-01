use super::*;
use hecloop::search::{Category, Index, Query};

#[derive(Default)]
pub struct Editor {
    pub text: String,
    pub caret: usize,
    pub anchor: usize,
    pub points: RefCell<Vec<(usize, i32)>>,
    pub dragging: bool,
    // Focusing a temporarily raised interval must not commit the display floor.
    saved_interval: Option<u32>,
}
impl Editor {
    pub fn interval(row: Row, simulation: bool) -> Self {
        let value = row.effective_ms(simulation);
        let text = value.to_string();
        Self {
            caret: text.len(),
            text,
            saved_interval: (row.ms != value).then_some(row.ms),
            ..Default::default()
        }
    }
    pub fn interval_value(&self, simulation: bool) -> Option<u32> {
        self.saved_interval
            .or_else(|| parse_interval(&self.text, simulation))
    }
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
        if !r.is_empty() || !input.is_empty() {
            self.saved_interval = None;
        }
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
        if !self.range().is_empty() {
            self.saved_interval = None;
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
                    "No application selected"
                } else {
                    "Приложение не выбрано"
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
    pub side: bool,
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
    pub resize_from: Option<(std::time::Instant, i32)>,
    pub hover: Option<usize>,
    pub focus: FocusPart,
    pub last_tip: std::cell::Cell<Option<Rect>>,
    pub loading: bool,
    pub error: bool,
    pub rows: Vec<(usize, Rect)>,
    pub headers: Vec<(Category, Rect, bool)>,
    offsets: Vec<i32>,
    groups: Vec<(i32, Category)>,
    body_y: i32,
    anchor: Rect,
    above: bool,
    cap: i32,
    limit: usize,
}
const START: i32 = 50;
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
        let mut p = Self {
            side: false,
            list,
            box_: Rect::default(),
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
            headers: Vec::with_capacity(6),
            groups: Vec::new(),
            offsets: Vec::new(),
            body_y: 0,
            anchor,
            above: false,
            cap: 0,
            limit: 0,
        };
        p.place(layout);
        p
    }
    // Choose a side only when opening or moving the anchor. Filtering changes
    // the far edge, never the editor position or the expansion direction.
    pub(super) fn place(&mut self, layout: &Layout) {
        let anchor = self.anchor;
        let width = match self.list {
            List::Manage => 278,
            List::Actions(_) => anchor.w.min(600),
            _ => anchor.w,
        }
        .min(layout.w - 16);
        let x = anchor.x;
        self.box_ = rect(x.clamp(8, layout.w - width - 8), 0, width, 0);
        let below = layout.h - 8 - (anchor.y + anchor.h + 6);
        let above = anchor.y - 6 - 72;
        let (cap, needed) = if self.list == List::Manage {
            let height = if self.all.len() == 4 { 178 } else { 264 };
            (height, height)
        } else {
            // Count only selectable items. Include every intervening heading
            // and separator, plus the editor, counter, padding and footer.
            let mut height = self.reserved();
            if self.all.is_empty() {
                height += 36;
            }
            for (i, item) in self.all.iter().take(5).enumerate() {
                height += self.height();
                if item.group.is_some() && (i == 0 || item.group != self.all[i - 1].group) {
                    height += HEADER + if i == 0 { 0 } else { GROUP_BREAK };
                }
            }
            (410, height)
        };
        self.above = below < needed.min(cap) && above > below;
        self.cap = cap.min(if self.above { above } else { below });
        self.rebuild();
    }
    pub fn reanchor(&mut self, layout: &Layout) -> bool {
        let field = match self.list {
            List::Actions(i) if i < layout.count => Control::Key(i),
            List::Hotkeys => Control::Hot,
            List::Profiles => Control::Profile,
            List::Processes => Control::Process,
            _ => return false,
        };
        let anchor = layout.at(field);
        self.anchor = anchor;
        self.resize_from = None;
        self.last_tip.set(None);
        let top = self.top;
        let id = self.filtered.get(self.cursor).map(|&i| self.all[i].id);
        self.place(layout);
        self.restore_view(top, id);
        true
    }
    // A second query may interrupt a collapse before its last frame is painted.
    // The previous *target* can be smaller than pixels still on the surface.
    pub fn resize_damage(&self, previous: Rect) -> Rect {
        let start = self.resize_from.map_or(0, |(_, h)| h);
        self.bounds_at(start.max(previous.h).max(self.box_.h))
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
            List::Actions(_) => ("Search actions…", "Поиск действий…"),
            List::Hotkeys if self.side => ("Search keys…", "Поиск клавиш…"),
            List::Hotkeys => ("Search activation keys…", "Поиск клавиш активации…"),
            List::Processes => ("Search applications…", "Поиск приложений…"),
            List::Profiles => ("Search profiles…", "Поиск профилей…"),
            List::Manage => ("", ""),
        };
        if en { eng } else { ru }
    }
    // Keep the editor next to its anchor. Only the far edge moves while filtering.
    pub fn upwards(&self) -> bool {
        self.above && self.list != List::Manage
    }
    pub fn bounds_at(&self, height: i32) -> Rect {
        let d = self.box_;
        rect(
            d.x,
            if self.upwards() {
                d.y + d.h - height
            } else {
                d.y
            },
            d.w,
            height,
        )
    }
    pub fn dock(&mut self, width: i32, cap: i32) {
        self.side = true;
        self.box_.x = 0;
        self.box_.w = width;
        self.anchor = rect(0, -6, width, 0);
        self.above = false;
        self.cap = cap;
        self.rebuild();
    }
    pub fn results_y(&self) -> i32 {
        self.box_.y + 38 * i32::from(self.side) + if self.upwards() { 8 } else { START }
    }
    pub fn field(&self) -> Rect {
        let d = self.box_;
        rect(
            d.x + 8,
            if self.upwards() {
                d.y + d.h - 42
            } else {
                d.y + 8 + 38 * i32::from(self.side)
            },
            d.w - 16,
            34,
        )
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
    pub fn counter(&self) -> Option<String> {
        (!self.editor.text.trim().is_empty() && !self.filtered.is_empty())
            .then(|| format!("{}/{}", self.filtered.len(), self.all.len()))
    }
    pub fn erase(&self) -> Rect {
        let f = self.field();
        rect(f.x + f.w - 32, f.y, 32, f.h)
    }
    pub fn footer(&self) -> Rect {
        let d = self.box_;
        rect(
            d.x + 8,
            d.y + d.h - 41 - if self.upwards() { START - 8 } else { 0 },
            d.w - 16,
            34,
        )
    }
    fn reserved(&self) -> i32 {
        START + 38 * i32::from(self.side) + if self.bound { 48 } else { 8 }
    }
    fn height(&self) -> i32 {
        if matches!(self.list, List::Processes | List::Profiles) {
            50
        } else {
            32
        }
    }
    fn group(&self, i: usize) -> Option<Category> {
        if self.side || self.editor.text.trim().is_empty() {
            self.all[self.filtered[i]].group
        } else {
            None
        }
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
            if self.side && self.list == List::Hotkeys {
                // Keep each matching category together, ordered by its best match.
                self.ranked.sort_unstable();
                let mut groups = Vec::new();
                for &(_, i) in &self.ranked {
                    let group = self.all[i].group;
                    if !groups.contains(&group) {
                        groups.push(group);
                    }
                }
                self.ranked
                    .sort_by_key(|&(_, i)| groups.iter().position(|g| *g == self.all[i].group));
            } else {
                self.ranked.sort_unstable();
            }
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
        self.groups.clear();
        self.offsets.clear();
        if self.list == List::Manage {
            self.box_.h = self.cap
        } else {
            // The origin is the top of the unscrolled content, including headings.
            // Build once per filter change. Scrolling only visits the visible slice.
            let mut extent = 0;
            for i in 0..n {
                if let Some(group) = self.group(i)
                    && (i == 0 || self.group(i - 1) != Some(group))
                {
                    if i != 0 {
                        extent += GROUP_BREAK;
                    }
                    self.groups.push((extent, group));
                    extent += HEADER;
                }
                self.offsets.push(extent);
                extent += self.height();
            }
            if !self.side {
                // Snap the initial page to a complete row, even when the
                // first two categories have different sizes. The scroll limit
                // aligns the very last result with the viewport bottom.
                h = self
                    .offsets
                    .iter()
                    .map(|&y| y + self.height())
                    .take_while(|y| *y + self.reserved() <= self.cap)
                    .last()
                    .unwrap_or(extent);
            } else {
                for i in (0..n).rev() {
                    let header = self.group(i).is_some()
                        && (i + 1 == n || self.group(i) != self.group(i + 1));
                    // Walking backwards, the last row of each group pays for
                    // its sticky heading and, between groups, the separator.
                    let next = h
                        + self.height()
                        + HEADER * i32::from(header)
                        + GROUP_BREAK * i32::from(header && i + 1 != n);
                    if next + self.reserved() > self.cap {
                        break;
                    }
                    h = next;
                }
            }
            self.box_.h = (self.reserved() + if n == 0 { 36 } else { h }).min(self.cap);
            self.limit = (extent - self.view().h).max(0) as usize;
        }
        self.box_.y = if self.above {
            self.anchor.y - 6 - self.box_.h
        } else {
            self.anchor.y + self.anchor.h + 6
        };
        self.top = 0;
        self.reveal();
    }
    pub fn view(&self) -> Rect {
        let d = self.box_;
        rect(
            d.x + 7,
            self.results_y(),
            d.w - if self.limit > 0 { 22 } else { 14 },
            (d.h - self.reserved()).max(0),
        )
    }
    pub fn body(&self) -> Rect {
        let r = self.view();
        rect(r.x, self.body_y, r.w, (r.y + r.h - self.body_y).max(0))
    }
    fn layout_rows(&mut self) {
        self.rows.clear();
        self.headers.clear();
        if self.list == List::Manage {
            return;
        }
        let v = self.view();
        let offset = self.top as i32;
        let bottom = v.y + v.h;
        self.body_y = v.y;
        // The incoming heading pushes the pinned heading out. The gap and
        // separator scroll with the incoming heading, never over a row.
        let first = self
            .groups
            .partition_point(|&(y, _)| y <= offset)
            .saturating_sub(1);
        for (i, &(y, group)) in self.groups.iter().enumerate().skip(first) {
            let pinned = i == first;
            let y = if pinned {
                self.groups.get(i + 1).map_or(0, |&(next, _)| {
                    (next - offset - HEADER - GROUP_BREAK).min(0)
                })
            } else {
                y - offset
            };
            if y - GROUP_BREAK >= v.h {
                break;
            }
            if y + HEADER > 0 {
                let header = rect(v.x, v.y + y, v.w, HEADER);
                if pinned {
                    self.body_y = bottom.min(header.y + HEADER);
                }
                self.headers.push((group, header, pinned));
            }
        }
        let height = self.height();
        let start = self
            .offsets
            .partition_point(|&y| y + height <= offset + self.body_y - v.y);
        for (i, &y) in self.offsets.iter().enumerate().skip(start) {
            let y = v.y + y - offset;
            if y >= bottom {
                break;
            }
            self.rows.push((i, rect(v.x, y, v.w, height)));
        }
    }
    fn reveal(&mut self) {
        if let Some(&start) = self.offsets.get(self.cursor) {
            let inset = if self.groups.is_empty() { 0 } else { HEADER };
            let low = (start + self.height() - self.view().h).max(0) as usize;
            let high = (start - inset).max(0) as usize;
            self.top = self.top.max(low).min(high).min(self.limit);
        }
        self.layout_rows();
    }
    pub fn wheel(&mut self, steps: i32) {
        self.scroll_to(
            (self.top as i32)
                .saturating_sub(steps.saturating_mul(self.height()))
                .max(0) as usize,
        );
    }
    pub fn page(&self) -> i32 {
        let v = self.body();
        self.rows
            .iter()
            .filter(|(_, r)| r.y >= v.y && r.y + r.h <= v.y + v.h)
            .count()
            .max(1) as i32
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
        let body = self.body();
        if let Some(first) = self.rows.iter().find(|(_, r)| r.y >= body.y)
            && let Some(last) = self
                .rows
                .iter()
                .rfind(|(_, r)| r.y + r.h <= body.y + body.h)
            && first.0 <= last.0
        {
            self.cursor = self.cursor.clamp(first.0, last.0);
        }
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
        rect(d.x + d.w - 15, self.results_y(), 14, d.h - self.reserved())
    }
    pub fn scroll(&self) -> Rect {
        let t = self.track();
        let h = (t.h * t.h / (t.h + self.limit as i32).max(1)).clamp(24.min(t.h), t.h);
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
        if !self.body().has(x, y) {
            return None;
        }
        self.rows.iter().find(|r| r.1.has(x, y)).map(|r| r.0)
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
    #[test]
    fn tray_picker_search_keeps_selection_and_drops_stale_results() {
        let layout = Layout::new(1080, 754, 96);
        let mut m = keys(&layout, Control::Hot);
        m.dock(330, 436);
        assert_eq!(m.all.len(), 37);
        let field = m.field();
        assert_eq!(m.focus, FocusPart::Edit);
        m.step(1000);
        assert_eq!(m.active(), Some(36));
        let end = m.view();
        assert_eq!(
            m.rows.last().unwrap().1.y + m.rows.last().unwrap().1.h,
            end.y + end.h
        );
        m.insert("f1");
        assert_eq!(m.filtered.len(), 3);
        assert_eq!(m.headers.len(), 1);
        assert_eq!(m.top, 0);
        assert_eq!(m.field(), field);
        assert_eq!(m.all[m.filtered[0]].id, 0);
        m.insert("zzz");
        assert!(m.active().is_none() && m.headers.is_empty());
        m.clear();
        assert_eq!(m.selected, 66);
        m.tab(false);
        assert_eq!(m.focus, FocusPart::Results);
        m.tab(true);
        assert_eq!(m.focus, FocusPart::Edit);
        for q in ["wheel", "мышь", "numpad", "Pause", "Scroll Lock"] {
            m.clear();
            m.insert(q);
            assert!(!m.filtered.is_empty(), "{q}");
            assert_eq!(m.field(), field);
        }
    }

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
    fn compact_counter_and_conditional_footer() {
        let l = Layout::for_rows(1920, 1048, 96, 15);
        for side in [false, true] {
            let mut m = keys(&l, Control::Hot);
            if side {
                m.dock(330, 440);
            }
            let f = m.field();
            assert!(m.counter().is_none());
            m.insert("F1");
            assert_eq!(
                m.counter(),
                Some(format!("{}/{}", m.filtered.len(), m.all.len()))
            );
            m.insert("xxx");
            assert!(m.filtered.is_empty() && m.counter().is_none());
            assert_eq!(m.field(), f);
            m.clear();
            assert!(m.counter().is_none());
            assert_eq!(m.field(), f);
            let mut p = Popup::new(
                List::Processes,
                l.at(Control::Process),
                &l,
                Vec::new(),
                usize::MAX,
                false,
            );
            if side {
                p.dock(402, 440);
            }
            let h = p.box_.h;
            p.bound = false;
            p.rebuild();
            assert_eq!(h - p.box_.h, 40);
            assert_eq!(p.view().h, 36);
        }
    }
    #[test]
    fn adaptive_action_pages_follow_available_space() {
        for dpi in [96, 106, 120, 130, 144, 168, 192] {
            for (w, h) in [
                (1280, 720),
                (1366, 768),
                (1600, 900),
                (1920, 1048),
                (1920, 1080),
                (1920, 1200),
                (2560, 1440),
                (2560, 1600),
                (3840, 2160),
            ] {
                for n in [1, 5, 6, 8, 9, 10, 11, 14, 15] {
                    let mut l = Layout::for_rows(w, h, dpi, n);
                    assert_eq!(l.left.y + l.left.h, l.settings.y + l.settings.h);
                    for i in 0..n {
                        l.reveal(i);
                        let a = l.at(Control::Key(i));
                        let mut p = keys(&l, Control::Key(i));
                        p.selected = usize::MAX;
                        p.rebuild();
                        let b = p.box_;
                        let field = p.field();
                        let below = l.h - a.y - a.h - 14;
                        let above = a.y - 78;
                        let count = p.page();
                        let up = p.upwards();
                        assert_eq!(up, below < START + 196 && above > below);
                        assert!(b.h <= 410 && b.y >= 72 && b.y + b.h <= l.h - 8 && !a.overlaps(b));
                        assert_eq!(if up { a.y - b.y - b.h } else { b.y - a.y - a.h }, 6);
                        if above.max(below) >= START + 196 {
                            assert!(count >= 5);
                        }
                        assert_eq!(p.rows.len(), count as usize);
                        if (w, h, dpi, n) == (1920, 1048, 96, 15) {
                            assert_eq!(up, i >= 11);
                        }
                        println!(
                            "GEO,{w},{h},{dpi},{n},{},{},{},{},{},{below},{above},{up},{},{},{},{},{count}",
                            i + 1,
                            a.x,
                            a.y,
                            a.w,
                            a.h,
                            b.x,
                            b.y,
                            b.w,
                            b.h
                        );
                        p.scroll_to(p.limit());
                        let (j, last) = p.rows.last().unwrap();
                        assert_eq!(*j + 1, p.filtered.len());
                        assert_eq!(last.y + last.h, p.view().y + p.view().h);
                        p.insert("xxxxxxx");
                        assert!(p.filtered.is_empty());
                        assert_eq!(field, p.field());
                        p.clear();
                        assert_eq!(b, p.box_);
                    }
                }
            }
        }
    }
    #[test]
    fn short_lists_include_only_the_actual_rows_and_footer() {
        let l = Layout::new(1280, 1000, 96);
        for n in [0, 1, 2, 5, 10] {
            for bound in [true, false] {
                let need =
                    START + if bound { 48 } else { 8 } + if n == 0 { 36 } else { 50 * n.min(5) };
                for space in [need - 1, need] {
                    let a = rect(150, l.h - 14 - 34 - space, 390, 34);
                    let mut p = Popup::new(
                        List::Processes,
                        a,
                        &l,
                        (0..n).map(|_| Choice::default()).collect(),
                        0,
                        false,
                    );
                    p.bound = bound;
                    p.place(&l);
                    assert_eq!(p.upwards(), space < need && a.y - 78 > space);
                    if n <= 5 {
                        assert_eq!(p.box_.h, need);
                    }
                    assert!(!p.view().overlaps(p.field()));
                    if bound {
                        assert!(!p.footer().overlaps(p.view()));
                    }
                }
            }
        }
    }
    #[test]
    fn interrupted_filter_damages_every_previous_pixel() {
        let mut l = Layout::for_rows(1920, 1048, 96, 15);
        for i in [0, 10, 14] {
            l.reveal(i);
            let mut p = keys(&l, Control::Key(i));
            let original = p.box_;
            p.insert("zzzxxx");
            let at = std::time::Instant::now();
            p.resize_from = Some((at, original.h));
            let mid = p.bounds_at(p.visible_height(at + std::time::Duration::from_millis(48)));
            assert_eq!(p.resize_damage(mid), original);
            let old = p.box_;
            p.clear();
            assert_eq!(p.resize_damage(old), original);
        }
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
        assert!(m.headers.is_empty());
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
    fn picker_labels_and_partial_hits() {
        let layout = Layout::new(1280, 900, 96);
        for (list, en, ru) in [
            (
                List::Hotkeys,
                "Search activation keys…",
                "Поиск клавиш активации…",
            ),
            (List::Actions(0), "Search actions…", "Поиск действий…"),
            (List::Profiles, "Search profiles…", "Поиск профилей…"),
            (List::Processes, "Search applications…", "Поиск приложений…"),
        ] {
            let mut m = Popup::new(
                list,
                rect(155, 140, 260, 32),
                &layout,
                (0..25)
                    .map(|id| Choice {
                        id,
                        ..Default::default()
                    })
                    .collect(),
                0,
                false,
            );
            assert_eq!((m.placeholder(true), m.placeholder(false)), (en, ru));
            m.scroll_to(11);
            let v = m.body();
            assert_eq!(m.rows[0].1.y, v.y - 11);
            assert_eq!(m.index(v.x, v.y - 1), None);
            assert_eq!(m.index(v.x, v.y), Some(0));
            assert_eq!(m.index(v.x, v.y + v.h - 1), Some(m.rows.last().unwrap().0));
            assert_eq!(m.index(v.x, v.y + v.h), None);
            m.wheel(1000);
            assert_eq!(m.top, 0);
            m.wheel(-1000);
            assert_eq!(m.top, m.limit());
        }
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
                let full = m.box_;
                let intermediate = m.bounds_at(210);
                m.box_ = m.bounds_at(150);
                m.resize_from = Some((std::time::Instant::now(), full.h));
                assert_eq!(m.resize_damage(intermediate), full);
                m.box_ = full;
                m.resize_from = None;
                let fourth = 4 * m.height() as usize;
                m.scroll_to(fourth);
                m.focus = FocusPart::Results;
                m.rebuild();
                m.restore_view(fourth, Some(6));
                assert_eq!((m.top, m.cursor), (fourth, 5));
                assert_eq!(m.rows[0].0, 4);
                for n in [2, 1, 0] {
                    m.all.truncate(n);
                    m.clear();
                    m.insert("probe");
                    assert_eq!(m.field(), field);
                    if m.above {
                        assert_eq!(m.box_.y + m.box_.h + 6, anchor.y);
                        assert_eq!(m.bounds_at(237).y + 237 + 6, anchor.y);
                        // No Results band. Keep the full clearance to the editor
                        // and the manual-selection footer when present.
                        let gap = START - 42 + if m.bound { 40 } else { 0 };
                        assert!(m.rows.iter().all(|row| row.1.y + row.1.h <= field.y - gap));
                        if let Some((_, last)) = m.rows.last() {
                            assert_eq!(last.y + last.h + gap, field.y);
                        }
                    }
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
                    let field_px = anchor.scaled(l.scale);
                    let popup_px = d.scaled(l.scale);
                    assert_eq!(field_px.x, popup_px.x);
                    if matches!(c, Key(_)) {
                        assert_eq!(d.w, anchor.w.min(600).min(l.w - 16));
                    } else {
                        assert_eq!(field_px.w, popup_px.w);
                    }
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
                        let view = m.view();
                        let body = m.body();
                        let edge = view.y + view.h;
                        assert!(view.y >= d.y && edge <= d.y + d.h && !view.overlaps(field));
                        assert_eq!(m.index(view.x, view.y - 1), None);
                        assert_eq!(m.index(view.x, edge), None);
                        let mut bottom = body.y;
                        let mut previous = None;
                        for &(i, r) in &m.rows {
                            let start = r.y.max(body.y);
                            let end = (r.y + r.h).min(edge);
                            assert!(
                                start >= bottom && end > start && r.w > 0 && !r.overlaps(scroll)
                            );
                            if let Some(j) = previous {
                                assert_eq!(i, j + 1);
                            }
                            previous = Some(i);
                            assert_eq!(m.index(r.x + 1, start), Some(i));
                            assert_eq!(m.index(r.x + 1, end - 1), Some(i));
                            bottom = end;
                        }
                        for &(_, header, pinned) in &m.headers {
                            let a = header.y.max(view.y);
                            let b = (header.y + HEADER).min(edge);
                            if pinned {
                                assert_eq!(a, view.y);
                            } else {
                                let gap = header.y - GROUP_BREAK;
                                if let Some((_, r)) = m.rows.iter().find(|(_, r)| r.y + r.h == gap)
                                {
                                    assert_eq!(header.y - r.y - r.h, 6 + 1 + 4);
                                }
                                assert!(m.index(header.x + 1, gap.max(view.y)).is_none());
                            }
                            if a < b {
                                assert!(
                                    m.index(header.x + 1, a).is_none()
                                        && m.index(header.x + 1, b - 1).is_none()
                                );
                                bottom = bottom.max(b);
                            }
                        }
                        // A viewport may end in the intentional gap but never
                        // loses a heading or row that crosses its bottom edge.
                        assert!(
                            (0..=GROUP_BREAK).contains(&(edge - bottom)),
                            "top={top}, gap={}",
                            edge - bottom
                        );
                        assert!(d.w <= 600);
                        if top == m.limit() {
                            assert_eq!(m.rows.last().unwrap().1.y + m.height(), edge);
                            assert_eq!(
                                bottom,
                                if m.bound {
                                    m.footer().y - 7
                                } else {
                                    d.y + d.h - if m.upwards() { START } else { 8 }
                                }
                            );
                            assert_eq!(m.rows.last().unwrap().0 + 1, m.filtered.len());
                            assert_eq!(scroll.y + scroll.h, m.track().y + m.track().h);
                        }
                        if c == Process {
                            assert!(bottom <= m.footer().y);
                        }
                        if m.list.catalog().is_some() {
                            assert!(!m.headers.is_empty());
                        }
                    }
                    for i in (0..m.filtered.len()).chain((0..m.filtered.len()).rev()) {
                        m.cursor = i;
                        m.reveal();
                        let r = m.rows.iter().find(|r| r.0 == i).unwrap().1;
                        let body = m.body();
                        assert!(r.y >= body.y && r.y + r.h <= body.y + body.h);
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

#[test]
fn editing_a_temporary_floor_preserves_only_untouched_values() {
    let row = Row {
        ms: 100,
        ..Row::default()
    };
    let mut e = Editor::interval(row, true);
    assert_eq!(e.text, "400");
    e.move_to(3, false);
    e.delete(true, false);
    assert_eq!(e.interval_value(true), Some(100));
    e.anchor = 0;
    e.number("400");
    assert_eq!(e.interval_value(true), Some(400));
    let mut e = Editor::interval(row, true);
    e.delete(false, false);
    assert_eq!(e.interval_value(true), None);
    for (draft, value) in [
        ("1", None),
        ("399", None),
        ("400", Some(400)),
        ("600000", Some(600000)),
        ("600001", None),
        ("−400", None),
        ("+400", None),
        ("4.00", None),
        (" 400", None),
        ("", None),
        ("99999999999999", None),
    ] {
        let mut e = Editor::interval(row, true);
        e.number(draft);
        assert_eq!(e.interval_value(true), value);
        assert_eq!(e.interval_value(false), parse_interval(draft, false));
    }
}
