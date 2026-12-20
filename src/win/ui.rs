use super::*;
use Control::*;
use windows_sys::Win32::Graphics::Dwm::*;
#[derive(Clone, Copy, PartialEq)]
pub enum List {
    Actions(usize),
    Hotkeys,
    Processes,
    Profiles,
    Manage,
}
pub struct Choice {
    pub id: usize,
    pub name: String,
}
pub struct Popup {
    pub list: List,
    pub box_: Rect,
    pub all: Vec<Choice>,
    pub filtered: Vec<usize>,
    pub top: usize,
    pub cursor: usize,
    pub selected: usize,
    pub search: String,
    pub visible: usize,
    pub drag: Option<i32>,
}
impl Popup {
    pub fn rebuild(&mut self) {
        let s = self.search.to_lowercase();
        self.filtered = self
            .all
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.name.to_lowercase().contains(&s).then_some(i))
            .collect();
        self.visible = self.filtered.len().clamp(1, 8);
        self.box_.h = 52 + self.visible as i32 * 32;
        self.cursor = self
            .filtered
            .iter()
            .position(|&k| self.all[k].id == self.selected)
            .unwrap_or(0);
        self.top = self
            .cursor
            .saturating_sub(self.visible / 2)
            .min(self.limit());
    }
    pub fn limit(&self) -> usize {
        self.filtered.len().saturating_sub(self.visible)
    }
    pub fn scroll(&self) -> Rect {
        let len = self.visible * 32;
        let size = (len * self.visible / self.filtered.len().max(1)).clamp(24, len);
        rect(
            self.box_.x + self.box_.w - 10,
            self.box_.y + 44 + ((len - size) * self.top / self.limit().max(1)) as i32,
            5,
            size as i32,
        )
    }
    pub fn index(&self, x: i32, y: i32) -> Option<usize> {
        if !self.box_.has(x, y) || y < self.box_.y + 44 {
            return None;
        }
        let j = ((y - self.box_.y - 44) / 32) as usize;
        (j < self.visible && self.top + j < self.filtered.len()).then_some(j + self.top)
    }
    pub fn step(&mut self, delta: i32) {
        self.cursor = (self.cursor as i32 + delta)
            .clamp(0, self.filtered.len().saturating_sub(1) as i32) as usize;
        self.top = self
            .top
            .min(self.cursor)
            .max((self.cursor + 1).saturating_sub(self.visible));
    }
}
pub struct Rename {
    pub p: super::Profile,
    pub replace: bool,
    pub select: bool,
}
pub struct App {
    pub h: HWND,
    pub cfg: Config,
    pub store: registry::Store,
    pub worker: worker::Worker,
    pub hot: input::Hotkey,
    pub tray: tray::Tray,
    pub layout: Layout,
    pub canvas: Option<renderer::Canvas>,
    pub focus: Option<Control>,
    pub hover: Option<Control>,
    pub down: Option<Control>,
    pub keyboard: bool,
    pub running: bool,
    pub state: usize,
    pub everywhere: bool,
    pub startup: bool,
    pub processes: Vec<processes::Process>,
    pub popup: Option<Popup>,
    pub rename: Option<Rename>,
    pub interval: Option<(usize, String)>,
    pub notice: String,
    pub info: Option<help::Panel>,
    pub updates: updates::Updates,
    pub dirty: bool,
    pub wheel: i32,
    pub track_leave: bool,
    pub hidden: bool,
    pub tracking: bool,
    pub taskmsg: u32,
    pub restoremsg: u32,
    pub suspended: bool,
    pub high: u16,
}
impl App {
    pub fn l<'a>(&self, ru: &'a str, en: &'a str) -> &'a str {
        if self.cfg.en { en } else { ru }
    }
    pub fn status(&self) -> &'static str {
        match self.state {
            1 => self.l("Работает", "Running"),
            2 => self.l("Ожидание окна", "Waiting for window"),
            _ => self.l("Остановлен", "Stopped"),
        }
    }
    pub fn start_text(&self) -> &'static str {
        if self.running {
            self.l("Стоп", "Stop")
        } else {
            self.l("Старт", "Start")
        }
    }
    pub fn target_name(&self) -> &str {
        if self.everywhere {
            self.l("Все приложения", "All applications")
        } else if self.cfg.active().target.is_empty() {
            self.l("Авто · Diablo", "Auto · Diablo")
        } else {
            &self.cfg.active().target
        }
    }
    pub fn option(&self, i: usize) -> bool {
        [
            self.everywhere,
            self.cfg.top,
            self.cfg.tray,
            self.startup,
            self.cfg.single,
        ][i]
    }
    pub fn available(&self, c: Control) -> bool {
        if self.running {
            return matches!(c, Start | Setting(1) | Info);
        }
        match c {
            Process | Refresh => !self.everywhere,
            Interval(i) => !self.cfg.active().rows[i].hold,
            _ => true,
        }
    }
    pub fn redraw(&self) {
        if !self.hidden {
            unsafe {
                InvalidateRect(self.h, null(), 0);
            }
        }
    }
    pub fn damage(&self, r: Rect) {
        if !self.hidden {
            unsafe {
                InvalidateRect(
                    self.h,
                    &renderer::native(r.inset(-3).scaled(self.layout.scale)),
                    0,
                );
            }
        }
    }
    pub fn foot(&self) {
        self.damage(self.layout.footer())
    }
    pub fn hint(&self) -> &str {
        if self.info.is_some() {
            return self.l(
                "Справка   ·   Tab   переход      ·      Enter   выбор      ·      Esc   закрыть",
                "Help   ·   Tab   move focus      ·      Enter   select      ·      Esc   close",
            );
        }
        if !self.notice.is_empty() {
            return &self.notice;
        }
        if let Some(c) = if self.keyboard {
            self.focus
        } else {
            self.hover
        } {
            return language::tip(c, self.cfg.en);
        }
        self.l(
            "Tab   переход между полями      ·      Enter   выбор      ·      Esc   закрыть",
            "Tab   move focus      ·      Enter   select      ·      Esc   close",
        )
    }
    fn clear_notice(&mut self) {
        if !self.notice.is_empty() {
            self.notice.clear();
            unsafe {
                KillTimer(self.h, 3);
            }
        }
    }
    pub fn leave(&mut self) {
        self.track_leave = false;
        if let Some(c) = self.hover.take() {
            self.damage_control(c);
            if !self.keyboard {
                self.foot();
            }
        }
        if let Some(panel) = &mut self.info {
            panel.hover = None;
            self.damage(self.layout.help());
        }
    }
    pub fn damage_control(&self, c: Control) {
        let r = self.layout.at(c);
        if matches!(c, On(_) | Hold(_) | Key(_) | Interval(_)) {
            self.damage(rect(
                self.layout.left.x,
                r.y - 4,
                self.layout.left.w,
                r.h + 8,
            ))
        } else {
            self.damage(r)
        }
    }
    pub fn flush(&mut self) -> bool {
        unsafe {
            KillTimer(self.h, 2);
        }
        if self.dirty && self.store.save(&self.cfg).is_err() {
            self.notify(self.l(
                "Ошибка сохранения. Проверьте доступ и другие копии",
                "Save failed. Check registry access and other instances",
            ));
            return false;
        }
        self.dirty = false;
        true
    }
    pub fn changed(&mut self) {
        self.dirty = true;
        unsafe {
            if SetTimer(self.h, 2, 350, None) == 0 {
                self.flush();
            }
        }
    }
    pub fn notify(&mut self, msg: &str) {
        self.notice = msg.into();
        self.foot();
        unsafe {
            SetTimer(self.h, 3, 4500, None);
        }
    }
    pub fn warning(&self, ru: &str, en: &str) {
        unsafe {
            MessageBoxW(
                self.h,
                wide(self.l(ru, en)).as_ptr(),
                wide("HecLoop").as_ptr(),
                MB_ICONWARNING,
            );
        }
    }
    pub fn apply_theme(&self) {
        unsafe {
            let flag = self.cfg.dark as i32;
            if DwmSetWindowAttribute(self.h, 20, (&flag as *const i32).cast(), 4) < 0 {
                DwmSetWindowAttribute(self.h, 19, (&flag as *const i32).cast(), 4);
            }
            let round = 2i32;
            DwmSetWindowAttribute(self.h, 33, (&round as *const i32).cast(), 4);
        }
    }
    pub fn set_top(&self, on: bool) -> bool {
        unsafe {
            SetWindowPos(
                self.h,
                if on { HWND_TOPMOST } else { HWND_NOTOPMOST },
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            ) != 0
        }
    }
    pub fn hide(&mut self) {
        if self.tray.update(self.h, self.state, self.cfg.en) {
            self.close_popup();
            self.commit_interval();
            self.flush();
            self.hidden = true;
            self.info = None;
            self.rename = None;
            self.canvas = None;
            self.hover = None;
            self.down = None;
            self.track_leave = false;
            unsafe {
                ShowWindow(self.h, SW_HIDE);
            }
        }
    }
    pub fn restore(&mut self) {
        self.hidden = false;
        self.tray.remove(self.h);
        unsafe {
            ShowWindow(
                self.h,
                if self.cfg.maximized {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_RESTORE
                },
            );
            SetForegroundWindow(self.h);
        }
        self.resize();
        self.redraw();
    }
    pub fn resize(&mut self) {
        unsafe {
            let mut r = zeroed();
            if GetClientRect(self.h, &mut r) == 0 || r.right < 1 || r.bottom < 1 {
                return;
            }
            let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(self.h).max(96);
            self.layout = Layout::new(r.right, r.bottom, dpi);
            self.popup = None;
            self.processes.clear();
            self.hover = None;
            self.refresh_help();
        }
    }
    pub fn remember(&mut self) {
        unsafe {
            if !self.tracking || self.hidden || IsIconic(self.h) != 0 {
                return;
            }
            self.cfg.maximized = IsZoomed(self.h) != 0;
            if !self.cfg.maximized {
                let mut r = zeroed();
                let mut client = zeroed();
                if GetWindowRect(self.h, &mut r) != 0
                    && GetClientRect(self.h, &mut client) != 0
                    && client.right > 0
                {
                    let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(self.h).max(96) as i32;
                    self.cfg.rect = [
                        r.left,
                        r.top,
                        (client.right * 96 + dpi / 2) / dpi,
                        (client.bottom * 96 + dpi / 2) / dpi,
                    ];
                }
            }
            self.changed();
        }
    }
    pub fn commit_interval(&mut self) {
        if let Some((i, s)) = self.interval.take() {
            if let Ok(ms) = s.parse::<u32>()
                && ms > 0
            {
                self.cfg.edit().rows[i].ms = ms.min(MAX_MS);
                self.changed();
            }
            self.damage_control(Interval(i));
        }
    }
    pub fn toggle(&mut self) {
        if self.updates.state == updates::State::Preparing {
            return;
        }
        if self.suspended
            || self.rename.is_some()
            || self.popup.is_some()
            || self.info.is_some() && !self.running
        {
            return;
        }
        self.info = None;
        self.commit_interval();
        if self.running {
            self.worker.send(worker::Command::Stop);
            self.running = false;
            self.prepare_update();
            self.state = 0;
        } else {
            if let Err(e) = self.cfg.active().check() {
                let msg = language::issue(e, self.cfg.en);
                if self.hidden {
                    self.warning(msg, msg)
                } else {
                    self.notify(msg)
                }
                return;
            }
            if !self.flush() {
                return;
            }
            self.running = true;
            self.state = 2;
            self.worker.send(worker::Command::Start(
                self.cfg.active().clone(),
                self.everywhere,
            ));
        }
        self.focus = Some(Start);
        self.notice.clear();
        self.redraw();
        self.sync_tray();
    }
    pub fn sync_tray(&mut self) {
        if self.hidden {
            self.tray.update(self.h, self.state, self.cfg.en);
        }
    }
    pub fn rebind(&mut self) {
        self.hot.set(self.h, self.cfg.active().hot);
    }
    pub fn option_click(&mut self, i: usize) {
        let v = !self.option(i);
        match i {
            0 => self.everywhere = v,
            1 => {
                if !self.set_top(v) {
                    return;
                }
                self.cfg.top = v
            }
            2 => self.cfg.tray = v,
            3 => {
                if registry::set_startup(v).is_err() {
                    self.warning(
                        "Не удалось изменить автозапуск",
                        "Cannot change Windows startup",
                    );
                    return;
                }
                self.startup = v
            }
            4 => self.cfg.single = v,
            _ => return,
        }
        if i != 0 && i != 3 {
            self.changed();
        }
        self.redraw()
    }
    pub fn click(&mut self, c: Control) {
        if !self.available(c) {
            return;
        }
        self.commit_interval();
        self.focus = Some(c);
        match c {
            On(i) => {
                let r = &mut self.cfg.edit().rows[i];
                r.on = !r.on;
                self.changed();
                self.damage_control(c);
                let a = self.layout.left;
                self.damage(rect(a.x + a.w - 92, a.y + 10, 86, 38))
            }
            Hold(i) => {
                let r = &mut self.cfg.edit().rows[i];
                r.hold = !r.hold;
                self.changed();
                self.damage_control(c)
            }
            Interval(i) => {
                self.interval = Some((i, String::new()));
                self.damage_control(c)
            }
            Start => self.toggle(),
            Setting(i) => self.option_click(i),
            Theme | Lang => {
                if c == Theme {
                    self.cfg.dark = !self.cfg.dark;
                    self.apply_theme();
                } else {
                    self.cfg.en = !self.cfg.en;
                    self.notice.clear();
                }
                self.changed();
                self.sync_tray();
                self.redraw()
            }
            Info => {
                self.show_help();
                self.redraw()
            }
            _ => self.open(c),
        }
    }
    pub fn close_popup(&mut self) {
        self.popup = None;
        self.processes.clear();
        self.redraw()
    }
    fn open(&mut self, c: Control) {
        let a = self.layout.at(if c == Refresh { Process } else { c });
        let mut all = Vec::new();
        let mut add = |id, name: &str| {
            all.push(Choice {
                id,
                name: name.into(),
            })
        };
        let p = self.cfg.active();
        let (list, selected, w) = match c {
            Key(i) => {
                for (j, k) in KEYS.iter().enumerate() {
                    add(j, k.0)
                }
                (List::Actions(i), p.rows[i].key, a.w.max(220))
            }
            Hot => {
                for (j, k) in HOT.iter().enumerate() {
                    add(j, k.0)
                }
                (List::Hotkeys, p.hot, a.w)
            }
            Profile => {
                for (i, p) in self.cfg.profiles.iter().enumerate() {
                    if let Some(p) = p {
                        add(i, &p.name)
                    }
                }
                (List::Profiles, self.cfg.current, a.w.max(270))
            }
            Manage => {
                for (i, n) in [
                    self.l("Создать профиль", "New profile"),
                    self.l("Дублировать", "Duplicate"),
                    self.l("Переименовать", "Rename"),
                    self.l("Импортировать…", "Import…"),
                    self.l("Экспортировать…", "Export…"),
                    self.l("Удалить профиль", "Delete profile"),
                ]
                .iter()
                .enumerate()
                {
                    if i != 5 || self.cfg.current != 0 {
                        add(i, n)
                    }
                }
                (List::Manage, usize::MAX, 240)
            }
            Process | Refresh => {
                self.processes = processes::list();
                add(0, self.l("Авто · Diablo", "Auto · Diablo"));
                let sel = processes::selected(&p.target, &self.processes);
                for (i, proc) in self.processes.iter().enumerate() {
                    add(
                        i + 1,
                        &format!("{}   ·   {}   ·   {}", proc.exe, proc.pid, proc.title),
                    );
                }
                (List::Processes, sel, 510)
            }
            _ => return,
        };
        let visible = all.len().clamp(1, 8);
        let h = 52 + 32 * visible as i32;
        let x = if c == Process || c == Refresh {
            a.x + a.w - w
        } else {
            a.x
        };
        let y = if a.y + a.h + 6 + h < self.layout.h {
            a.y + a.h + 6
        } else {
            a.y - h - 6
        };
        let mut popup = Popup {
            list,
            box_: rect(x.clamp(8, self.layout.w - w - 8), y.max(4), w, h),
            all,
            filtered: Vec::new(),
            cursor: 0,
            top: 0,
            selected,
            search: String::new(),
            visible,
            drag: None,
        };
        popup.rebuild();
        self.popup = Some(popup);
        self.wheel = 0;
        self.redraw()
    }
    fn transaction(&mut self, f: impl FnOnce(&mut Config) -> Result<(), Issue>) -> bool {
        let mut next = self.cfg.clone();
        if let Err(i) = f(&mut next) {
            self.notify(language::issue(i, self.cfg.en));
            return false;
        }
        if self.store.save(&next).is_err() {
            self.warning(
                "Не удалось сохранить изменения. Проверьте другие копии.",
                "Could not save changes. Check other instances.",
            );
            return false;
        }
        self.cfg = next;
        self.dirty = false;
        self.rebind();
        true
    }
    fn manage(&mut self, n: usize) {
        let p = self.cfg.active().clone();
        match n {
            0..=2 => {
                let mut p = if n == 0 { super::Profile::new("") } else { p };
                if n == 1 {
                    while p.name.encode_utf16().count() > 34 {
                        p.name.pop();
                    }
                    p.name += self.l(" копия", " copy");
                }
                self.rename = Some(Rename {
                    p,
                    replace: n == 2,
                    select: true,
                })
            }
            3 => {
                if let Some(path) = files::choose(self.h, false) {
                    if let Some(p) = files::import(path) {
                        self.rename = Some(Rename {
                            p,
                            replace: false,
                            select: true,
                        });
                    } else {
                        self.warning(
                            "Повреждённый или неизвестный файл",
                            "Damaged or unknown file format",
                        )
                    }
                }
            }
            4 => {
                if let Some(path) = files::choose(self.h, true)
                    && files::export(path, &p).is_err()
                {
                    self.warning("Ошибка экспорта", "Export failed")
                }
            }
            5 if self.cfg.current != 0 => unsafe {
                let q = format!(
                    "{} «{}»?",
                    self.l("Удалить профиль", "Delete profile"),
                    p.name
                );
                if MessageBoxW(
                    self.h,
                    wide(&q).as_ptr(),
                    wide("HecLoop").as_ptr(),
                    MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
                ) == IDYES
                {
                    self.transaction(|c| {
                        c.delete();
                        Ok(())
                    });
                }
            },
            _ => {}
        }
    }
    pub fn select(&mut self, i: usize) {
        let Some(menu) = self.popup.take() else {
            return;
        };
        let Some(&index) = menu.filtered.get(i) else {
            self.popup = Some(menu);
            return;
        };
        let id = menu.all[index].id;
        match menu.list {
            List::Actions(row) => {
                self.cfg.edit().rows[row].key = id;
                self.changed()
            }
            List::Hotkeys => {
                if self
                    .cfg
                    .active()
                    .rows
                    .iter()
                    .any(|r| r.on && KEYS[r.key].1 == HOT[id].1)
                {
                    self.notify(language::issue(Issue::Conflict, self.cfg.en))
                } else {
                    self.cfg.edit().hot = id;
                    self.rebind();
                    self.changed()
                }
            }
            List::Profiles => {
                self.transaction(|cfg| {
                    cfg.current = id;
                    Ok(())
                });
            }
            List::Manage => self.manage(id),
            List::Processes => {
                if id == 0 {
                    self.cfg.edit().target.clear();
                    self.changed()
                } else if self.processes[id - 1].live() {
                    self.cfg.edit().target = self.processes[id - 1].exe.clone();
                    self.changed();
                } else {
                    self.notify(self.l("Обновите список процессов", "Refresh the process list"))
                }
            }
        }
        self.close_popup();
    }
}
impl App {
    pub fn modal(&self) -> Rect {
        rect(
            (self.layout.w - 460) / 2,
            (self.layout.h - 220) / 2,
            460,
            220,
        )
    }
    pub fn save_name(&mut self) {
        if let Some(mut rename) = self.rename.take() {
            rename.p.name = rename.p.name.trim().to_string();
            if !self.transaction(|c| c.put(rename.p.clone(), rename.replace)) {
                self.rename = Some(rename);
            }
            self.redraw();
        }
    }
    pub fn point(&self, l: LPARAM) -> (i32, i32) {
        let s = self.layout.scale;
        (
            (l as i16 as f32 / s) as i32,
            ((l >> 16) as i16 as f32 / s) as i32,
        )
    }
    pub fn motion(&mut self, x: i32, y: i32) {
        if self.info.is_some() {
            self.help_motion(x, y);
            return;
        }
        if self.rename.is_some() {
            return;
        }
        if let Some(p) = self.popup.as_mut() {
            let r = p.box_;
            let prev = (p.top, p.cursor);
            if let Some(d) = p.drag {
                let h = p.visible as i32 * 32 - p.scroll().h;
                if h > 0 {
                    p.top = (((y - d - r.y - 44).clamp(0, h) as usize) * p.limit()
                        + h as usize / 2)
                        / h as usize;
                }
            } else if let Some(i) = p.index(x, y) {
                p.cursor = i
            }
            if prev != (p.top, p.cursor) {
                self.damage(r);
            }
            return;
        }
        let hover = self.layout.hit(x, y);
        if hover != self.hover || self.keyboard {
            if self.keyboard
                && let Some(c) = self.focus
            {
                self.damage_control(c)
            }
            if let Some(c) = self.hover {
                self.damage_control(c)
            }
            self.hover = hover;
            self.keyboard = false;
            self.clear_notice();
            if let Some(c) = hover {
                self.damage_control(c)
            }
            self.foot();
        }
    }
    pub fn press(&mut self, x: i32, y: i32) {
        if self.info.is_some() {
            self.help_press(x, y);
            return;
        }
        self.keyboard = false;
        self.clear_notice();
        self.foot();
        if self.rename.is_some() {
            let d = self.modal();
            if y > d.y + 144 && d.has(x, y) {
                if x > d.x + 300 {
                    self.save_name()
                } else if x > d.x + 165 {
                    self.rename = None;
                    self.redraw()
                }
            }
            return;
        }
        if let Some(p) = self.popup.as_mut() {
            if !p.box_.has(x, y) {
                self.close_popup();
                return;
            }
            if p.limit() > 0 && x >= p.box_.x + p.box_.w - 16 {
                let r = p.scroll();
                if y >= r.y && y < r.y + r.h {
                    p.drag = Some(y - r.y);
                    unsafe {
                        SetCapture(self.h);
                    }
                } else {
                    self.scroll(if y < r.y { 6 } else { -6 })
                }
            } else if let Some(i) = p.index(x, y) {
                self.select(i)
            }
            return;
        }
        self.commit_interval();
        self.motion(x, y);
        let c = self.layout.hit(x, y).filter(|c| self.available(*c));
        if let Some(old) = self.focus {
            self.damage_control(old)
        }
        self.focus = c;
        self.down = c;
        if let Some(c) = c {
            self.damage_control(c);
            unsafe {
                SetCapture(self.h);
            }
        }
    }
    pub fn release(&mut self, x: i32, y: i32) {
        if self.info.is_some() {
            self.help_release(x, y);
            return;
        }
        if let Some(m) = self.popup.as_mut() {
            m.drag = None;
        }
        let down = self.down.take();
        unsafe {
            if GetCapture() == self.h {
                ReleaseCapture();
            }
        }
        if let Some(c) = down {
            self.damage_control(c);
            if self.layout.hit(x, y) == Some(c) {
                self.click(c)
            }
        }
    }
    pub fn scroll(&mut self, n: i32) {
        if let Some(p) = self.popup.as_mut() {
            p.top = (p.top as i32 - n).clamp(0, p.limit() as i32) as usize;
            p.cursor = p.cursor.clamp(p.top, p.top + p.visible - 1);
            let r = p.box_;
            self.damage(r)
        }
    }
    pub fn character(&mut self, ch: char) {
        if ch.is_control() && ch != '\x08' {
            return;
        }
        if let Some(n) = self.rename.as_mut() {
            if n.select {
                n.p.name.clear();
                n.select = false
            }
            if ch == '\x08' {
                n.p.name.pop();
            } else if n.p.name.encode_utf16().count() + ch.len_utf16() <= 40 {
                n.p.name.push(ch)
            }
            self.damage(self.modal());
            return;
        }
        if let Some(p) = self.popup.as_mut() {
            if ch == '\x08' {
                p.search.pop();
            } else if p.search.len() < 64 {
                p.search.push(ch)
            }
            p.rebuild();
            self.redraw();
            return;
        }
        if self.info.is_some() || self.running {
            return;
        }
        if let Some(Interval(i)) = self.focus
            && self.available(Interval(i))
            && (ch.is_ascii_digit() || ch == '\x08')
        {
            let (_, s) = self.interval.get_or_insert((i, String::new()));
            if ch == '\x08' {
                s.pop();
            } else if s.len() < 6 {
                s.push(ch)
            }
            if let Ok(ms) = s.parse::<u32>()
                && ms > 0
            {
                self.cfg.edit().rows[i].ms = ms.min(MAX_MS);
                self.changed();
            }
            self.damage_control(Interval(i));
        }
    }
    pub fn key(&mut self, key: u16) {
        if self.info.is_some() {
            self.help_key(key);
            return;
        }
        if !self.keyboard {
            if let Some(old) = self.hover.take() {
                self.damage_control(old);
            }
            self.keyboard = true;
            if let Some(c) = self.focus {
                self.damage_control(c)
            }
            self.foot();
        }
        if self.rename.is_some() {
            match key {
                VK_RETURN => self.save_name(),
                VK_ESCAPE => {
                    self.rename = None;
                    self.redraw()
                }
                VK_DELETE => {
                    self.rename.as_mut().unwrap().p.name.clear();
                    self.redraw()
                }
                _ => {}
            }
            return;
        }
        if let Some(p) = self.popup.as_mut() {
            match key {
                VK_ESCAPE | VK_TAB => {
                    self.close_popup();
                    return;
                }
                VK_RETURN => {
                    let i = p.cursor;
                    self.select(i);
                    return;
                }
                VK_UP => p.step(-1),
                VK_DOWN => p.step(1),
                VK_HOME => p.step(-1000),
                VK_END => p.step(1000),
                VK_PRIOR => p.step(-(p.visible as i32)),
                VK_NEXT => p.step(p.visible as i32),
                _ => return,
            }
            let r = p.box_;
            self.damage(r);
            return;
        }
        // The raw-input path owns this key. Do not also invoke a focused
        // button through WM_KEYDOWN (notably Space and Return).
        if HOT[self.cfg.active().hot].1 == key && self.interval.is_none() {
            return;
        }
        if key == VK_F1 {
            self.commit_interval();
            self.show_help();
            self.redraw();
            return;
        }
        if key == VK_TAB {
            self.clear_notice();
            if let Some(c) = self.focus {
                self.damage_control(c)
            }
            self.commit_interval();
            let next = if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 {
                -1
            } else {
                1
            };
            let all = &self.layout.items;
            let mut i = self
                .focus
                .and_then(|f| all.iter().position(|(c, _)| *c == f))
                .map(|p| p as i32)
                .unwrap_or(if next > 0 { -1 } else { 0 });
            for _ in 0..all.len() {
                i = (i + next).rem_euclid(all.len() as i32);
                let c = all[i as usize].0;
                if self.available(c) {
                    self.focus = Some(c);
                    break;
                }
            }
            if let Some(c) = self.focus {
                self.damage_control(c)
            }
            self.foot();
            return;
        }
        if key == VK_ESCAPE {
            self.commit_interval();
            if let Some(c) = self.focus.take() {
                self.damage_control(c)
            }
            self.clear_notice();
            self.foot();
            return;
        }
        if let Some(c) = self.focus
            && self.available(c)
        {
            if let Interval(i) = c {
                match key {
                    VK_UP | VK_DOWN => {
                        self.commit_interval();
                        let r = &mut self.cfg.edit().rows[i];
                        r.ms = (r.ms as i32 + if key == VK_UP { 1 } else { -1 })
                            .clamp(1, MAX_MS as i32) as u32;
                        self.changed();
                        self.damage_control(c)
                    }
                    VK_RETURN => self.commit_interval(),
                    VK_DELETE => {
                        self.interval = Some((i, String::new()));
                        self.damage_control(c)
                    }
                    _ => {}
                }
            } else if matches!(key, VK_RETURN | VK_SPACE)
                || key == VK_DOWN && matches!(c, Key(_) | Profile | Manage | Hot | Process)
            {
                self.click(c)
            }
        }
    }
}
