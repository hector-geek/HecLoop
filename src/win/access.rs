// Annotate the focused item of the owner-drawn client through Windows MSAA.
// Publish outside the window callback to permit reentrant accessibility queries.
use super::*;
use windows::Win32::{
    Foundation::HWND as Window,
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    UI::Accessibility::*,
};
use windows::core::{PCWSTR, VARIANT};
use windows_sys::Win32::UI::Controls::STATE_SYSTEM_FOCUSABLE;

pub fn service() -> Option<IAccPropServices> {
    unsafe { CoCreateInstance(&CLSID_AccPropServices, None, CLSCTX_INPROC_SERVER).ok() }
}
pub struct Focus(String, u32, u32);
impl Focus {
    fn button(name: &str) -> Self {
        Self(name.into(), ROLE_SYSTEM_PUSHBUTTON, 0)
    }
    fn check(name: &str, active: bool) -> Self {
        Self(
            name.into(),
            ROLE_SYSTEM_CHECKBUTTON,
            if active { STATE_SYSTEM_CHECKED } else { 0 },
        )
    }
}
pub fn announce(api: &IAccPropServices, h: HWND, focus: Focus) {
    let hwnd = Window(h);
    let obj = OBJID_CLIENT as u32;
    unsafe {
        if GetFocus() != h {
            return;
        }
        let _ = api.SetHwndProp(
            hwnd,
            obj,
            0,
            PROPID_ACC_ROLE,
            &VARIANT::from(focus.1 as i32),
        );
        let state = focus.2 | STATE_SYSTEM_FOCUSED | STATE_SYSTEM_FOCUSABLE;
        let _ = api.SetHwndProp(hwnd, obj, 0, PROPID_ACC_STATE, &VARIANT::from(state as i32));
        if api
            .SetHwndPropStr(
                hwnd,
                obj,
                0,
                PROPID_ACC_NAME,
                PCWSTR(wide(&focus.0).as_ptr()),
            )
            .is_ok()
        {
            NotifyWinEvent(EVENT_OBJECT_FOCUS, hwnd, OBJID_CLIENT, 0);
            NotifyWinEvent(EVENT_OBJECT_STATECHANGE, hwnd, OBJID_CLIENT, 0);
        }
    }
}
impl App {
    pub fn focus_description(&self, h: HWND) -> Option<Focus> {
        if h != self.h || self.hidden {
            return None;
        }
        let en = self.cfg.en;
        let l = |ru: &'static str, eng: &'static str| self.l(ru, eng);
        if let Some(p) = &self.info {
            use help::Item::*;
            return Some(match p.focus {
                Expand => Focus(
                    l("Почему нет нажатий?", "Why isn’t input working?").into(),
                    ROLE_SYSTEM_PUSHBUTTON,
                    if p.expanded {
                        STATE_SYSTEM_EXPANDED
                    } else {
                        STATE_SYSTEM_COLLAPSED
                    },
                ),
                Auto => Focus::check(l("Автообновление", "Automatic updates"), self.updates.auto),
                Menu => Focus::button("GitHub"),
                Update => Focus::button(&self.updates.label(en)),
                Recheck => Focus::button(l("Проверить ещё", "Check again")),
                Close | Exit => Focus::button(l("Закрыть", "Close")),
                Address => Focus::button(l("Копировать URL", "Copy URL")),
                Link(i) => Focus(
                    match i {
                        0 => l(
                            "Открыть профиль Hector Geek на GitHub",
                            "View Hector Geek’s GitHub profile",
                        ),
                        1 => l("Репозиторий GitHub", "GitHub Repository"),
                        2 => l("История изменений", "Release Notes"),
                        3 => l("Сообщить об ошибке", "Report an Issue"),
                        _ => l("Лицензия MIT", "MIT License"),
                    }
                    .into(),
                    ROLE_SYSTEM_LINK,
                    0,
                ),
            });
        }
        if let Some(p) = &self.popup {
            if p.focus == FocusPart::Edit {
                return Some(Focus(
                    format!(
                        "{} {} ({})",
                        p.placeholder(self.cfg.en),
                        p.editor.text,
                        p.filtered.len()
                    ),
                    ROLE_SYSTEM_TEXT,
                    0,
                ));
            }
            if p.focus == FocusPart::Clear {
                return Some(Focus::button(l("Снять привязку", "Clear selection")));
            }
            let value = p
                .filtered
                .get(p.cursor)
                .map(|&i| p.all[i].name.as_str())
                .unwrap_or(l("Нет совпадений", "No matches"));
            return Some(Focus(
                value.into(),
                ROLE_SYSTEM_LISTITEM,
                if p.filtered
                    .get(p.cursor)
                    .is_some_and(|&i| p.all[i].id == p.selected)
                {
                    STATE_SYSTEM_SELECTED
                } else {
                    0
                },
            ));
        }
        if let Some(dialog) = &self.profile_dialog {
            if dialog.focus == 1 {
                return Some(Focus::button(l("Отмена", "Cancel")));
            }
            if dialog.focus == 2 {
                return Some(Focus::button(if dialog.deleting() {
                    l("Удалить", "Delete")
                } else {
                    l("Сохранить", "Save")
                }));
            }
            return Some(Focus(
                l("Имя профиля", "Profile name").into(),
                ROLE_SYSTEM_TEXT,
                0,
            ));
        }
        let c = self.focus?;
        let profile = self.cfg.active();
        let row = |i: usize, name: &str| format!("{} {}. {name}", l("Строка", "Row"), i + 1);
        use Control::*;
        Some(match c {
            Theme(dark) => Focus::check(language::tip(c, en), self.cfg.dark == dark),
            Lang(english) => Focus::check(language::tip(c, en), self.cfg.en == english),
            Setting(i) => Focus::check(language::setting(i, en), self.option(i)),
            Add => Focus::button(l("Добавить строку", "Add row")),
            Subtract => Focus::button(l("Удалить последнюю строку", "Remove last row")),
            Remove(i) => Focus::button(&row(i, l("Удалить", "Delete"))),
            Key(i) if !profile.rows[i].assigned() => {
                Focus::button(&row(i, l("Выберите клавишу", "Select a key")))
            }
            On(i) => Focus::check(&row(i, l("Включить", "Enable")), profile.rows[i].on),
            Hold(i) => Focus::check(&row(i, l("Удержание", "Hold")), profile.rows[i].hold),
            Key(i) => Focus(
                row(i, &Catalog::Action.label(profile.rows[i].key, en)),
                ROLE_SYSTEM_COMBOBOX,
                0,
            ),
            Interval(i) => Focus(
                row(
                    i,
                    &format!(
                        "{} {} {}",
                        l("Интервал", "Interval"),
                        profile.rows[i].effective_ms(profile.low_load()),
                        l("мс", "ms")
                    ),
                ),
                ROLE_SYSTEM_TEXT,
                0,
            ),
            Start => Focus::button(self.start_text()),
            Process => Focus(self.target_name().into(), ROLE_SYSTEM_COMBOBOX, 0),
            Hot => Focus(
                format!(
                    "{} {}",
                    l("Клавиша активации", "Activation key"),
                    Catalog::Activation.label(profile.hot, en)
                ),
                ROLE_SYSTEM_COMBOBOX,
                0,
            ),
            Profile => Focus(
                format!("{} {}", l("Профиль", "Profile"), profile.name),
                ROLE_SYSTEM_COMBOBOX,
                0,
            ),
            _ => Focus::button(language::tip(c, en)),
        })
    }
}
