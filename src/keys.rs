// Positional values are part of the persisted 2.5.4 format.
pub const KEYS: [(&str, u16); 119] = [
    ("0", 48),
    ("1", 49),
    ("2", 50),
    ("3", 51),
    ("4", 52),
    ("5", 53),
    ("6", 54),
    ("7", 55),
    ("8", 56),
    ("9", 57),
    ("A", 65),
    ("B", 66),
    ("C", 67),
    ("D", 68),
    ("E", 69),
    ("F", 70),
    ("G", 71),
    ("H", 72),
    ("I", 73),
    ("J", 74),
    ("K", 75),
    ("L", 76),
    ("M", 77),
    ("N", 78),
    ("O", 79),
    ("P", 80),
    ("Q", 81),
    ("R", 82),
    ("S", 83),
    ("T", 84),
    ("U", 85),
    ("V", 86),
    ("W", 87),
    ("X", 88),
    ("Y", 89),
    ("Z", 90),
    ("F2", 113),
    ("F3", 114),
    ("F4", 115),
    ("F5", 116),
    ("F6", 117),
    ("F7", 118),
    ("F8", 119),
    ("F9", 120),
    ("F10", 121),
    ("F11", 122),
    ("F12", 123),
    ("F13", 124),
    ("F14", 125),
    ("F15", 126),
    ("F16", 127),
    ("F17", 128),
    ("F18", 129),
    ("F19", 130),
    ("F20", 131),
    ("F21", 132),
    ("F22", 133),
    ("F23", 134),
    ("F24", 135),
    ("Space", 32),
    ("Enter", 13),
    ("Tab", 9),
    ("Esc", 27),
    ("Backspace", 8),
    ("Shift", 16),
    ("Ctrl", 17),
    ("Alt", 18),
    ("CapsLock", 20),
    ("Left", 37),
    ("Right", 39),
    ("Up", 38),
    ("Down", 40),
    ("Insert", 45),
    ("Delete", 46),
    ("Home", 36),
    ("End", 35),
    ("PgUp", 33),
    ("PgDn", 34),
    ("PrintScreen", 44),
    ("Pause", 19),
    ("NumLock", 144),
    ("ScrollLock", 145),
    ("LWin", 91),
    ("RWin", 92),
    ("Apps", 93),
    ("Numpad0", 96),
    ("Numpad1", 97),
    ("Numpad2", 98),
    ("Numpad3", 99),
    ("Numpad4", 100),
    ("Numpad5", 101),
    ("Numpad6", 102),
    ("Numpad7", 103),
    ("Numpad8", 104),
    ("Numpad9", 105),
    ("Numpad*", 106),
    ("Numpad+", 107),
    ("Numpad-", 109),
    ("Numpad/", 111),
    ("Numpad.", 110),
    ("; :", 186),
    ("= +", 187),
    (", <", 188),
    ("- _", 189),
    (". >", 190),
    ("/ ?", 191),
    ("` ~", 192),
    ("[ {", 219),
    ("\\ |", 220),
    ("] }", 221),
    ("' \"", 222),
    ("LButton", 1),
    ("RButton", 2),
    ("MButton", 4),
    ("XButton1 / G4", 5),
    ("XButton2 / G5", 6),
    ("WheelUp", 0),
    ("WheelDown", 0),
    // Append to preserve the key IDs of every existing TKC profile.
    ("F1", 112),
];
pub const F1_ACTION: usize = 118;
pub const fn is_mouse(key: usize) -> bool {
    matches!(key, 111..=117)
}
pub const fn is_wheel(key: usize) -> bool {
    matches!(key, 116 | 117)
}
pub const HOT: [(&str, u16); 111] = [
    ("F1", 112),
    ("F2", 113),
    ("F3", 114),
    ("F4", 115),
    ("F5", 116),
    ("F6", 117),
    ("F7", 118),
    ("F8", 119),
    ("F9", 120),
    ("F10", 121),
    ("F11", 122),
    ("F12", 123),
    ("F13", 124),
    ("F14", 125),
    ("F15", 126),
    ("F16", 127),
    ("F17", 128),
    ("F18", 129),
    ("F19", 130),
    ("F20", 131),
    ("F21", 132),
    ("F22", 133),
    ("F23", 134),
    ("F24", 135),
    ("0", 48),
    ("1", 49),
    ("2", 50),
    ("3", 51),
    ("4", 52),
    ("5", 53),
    ("6", 54),
    ("7", 55),
    ("8", 56),
    ("9", 57),
    ("A", 65),
    ("B", 66),
    ("C", 67),
    ("D", 68),
    ("E", 69),
    ("F", 70),
    ("G", 71),
    ("H", 72),
    ("I", 73),
    ("J", 74),
    ("K", 75),
    ("L", 76),
    ("M", 77),
    ("N", 78),
    ("O", 79),
    ("P", 80),
    ("Q", 81),
    ("R", 82),
    ("S", 83),
    ("T", 84),
    ("U", 85),
    ("V", 86),
    ("W", 87),
    ("X", 88),
    ("Y", 89),
    ("Z", 90),
    ("Space", 32),
    ("Enter", 13),
    ("Tab", 9),
    ("Esc", 27),
    ("Backspace", 8),
    ("CapsLock", 20),
    ("ScrollLock", 145),
    ("NumLock", 144),
    ("Pause", 19),
    ("PrintScreen", 44),
    ("Insert", 45),
    ("Delete", 46),
    ("Home", 36),
    ("End", 35),
    ("PgUp", 33),
    ("PgDn", 34),
    ("Left", 37),
    ("Right", 39),
    ("Up", 38),
    ("Down", 40),
    ("Numpad0", 96),
    ("Numpad1", 97),
    ("Numpad2", 98),
    ("Numpad3", 99),
    ("Numpad4", 100),
    ("Numpad5", 101),
    ("Numpad6", 102),
    ("Numpad7", 103),
    ("Numpad8", 104),
    ("Numpad9", 105),
    ("Numpad*", 106),
    ("Numpad+", 107),
    ("Numpad-", 109),
    ("Numpad/", 111),
    ("Numpad.", 110),
    ("; :", 186),
    ("= +", 187),
    (", <", 188),
    ("- _", 189),
    (". >", 190),
    ("/ ?", 191),
    ("` ~", 192),
    ("[ {", 219),
    ("\\ |", 220),
    ("] }", 221),
    ("' \"", 222),
    ("MButton", 4),
    ("XButton1 / G4", 5),
    ("XButton2 / G5", 6),
    ("WheelUp", 0),
    ("WheelDown", 0),
];

pub const MIDDLE: usize = 106;
pub const WHEEL_UP: usize = 109;
pub const WHEEL_DOWN: usize = 110;

// Menu positions are never serialized. Each entry indexes its original table.
pub const ACTIONS: [usize; 97] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35, F1_ACTION, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46,
    59, 60, 61, 62, 63, 64, 65, 66, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 85, 86, 87, 88, 89, 90,
    91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111,
    112, 113, 116, 117,
];
pub const ACTIVATIONS: [usize; 37] = [
    MIDDLE, WHEEL_UP, WHEEL_DOWN, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 70, 71, 72, 73, 74, 75, 80, 81,
    82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 68, 66,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Source {
    Keyboard(u16),
    Button(u16),
    WheelUp,
    WheelDown,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Catalog {
    Action,
    Activation,
}
impl Catalog {
    pub fn ids(self) -> &'static [usize] {
        match self {
            Self::Action => &ACTIONS,
            Self::Activation => &ACTIVATIONS,
        }
    }
    pub fn supports(self, id: usize) -> bool {
        self.ids().contains(&id)
    }
    fn entry(self, id: usize) -> Option<(&'static str, u16)> {
        match self {
            Self::Action => KEYS.get(id),
            Self::Activation => HOT.get(id),
        }
        .copied()
    }
    pub fn source(self, id: usize) -> Option<Source> {
        let (_, vk) = self.entry(id)?;
        Some(match (self, id) {
            (Self::Action, 116) | (Self::Activation, WHEEL_UP) => Source::WheelUp,
            (Self::Action, 117) | (Self::Activation, WHEEL_DOWN) => Source::WheelDown,
            _ if vk <= 6 => Source::Button(vk),
            _ => Source::Keyboard(vk),
        })
    }
    pub fn name(self, id: usize, en: bool) -> &'static str {
        let Some((name, vk)) = self.entry(id) else {
            return "—";
        };
        match name {
            "LButton" => {
                if en {
                    "Left mouse"
                } else {
                    "Левая кнопка мыши"
                }
            }
            "RButton" => {
                if en {
                    "Right mouse"
                } else {
                    "Правая кнопка мыши"
                }
            }
            "MButton" => {
                if en {
                    "Middle mouse"
                } else {
                    "Средняя кнопка мыши"
                }
            }
            "WheelUp" => {
                if en {
                    "Wheel up"
                } else {
                    "Колесо вверх"
                }
            }
            "WheelDown" => {
                if en {
                    "Wheel down"
                } else {
                    "Колесо вниз"
                }
            }
            "XButton1 / G4" => "XButton1",
            "XButton2 / G5" => "XButton2",
            "PgUp" => "Page Up",
            "PgDn" => "Page Down",
            "ScrollLock" => "Scroll Lock",
            "NumLock" => "Num Lock",
            "CapsLock" => "Caps Lock",
            "PrintScreen" => "Print Screen",
            _ if (96..=111).contains(&vk) => [
                "Numpad 0",
                "Numpad 1",
                "Numpad 2",
                "Numpad 3",
                "Numpad 4",
                "Numpad 5",
                "Numpad 6",
                "Numpad 7",
                "Numpad 8",
                "Numpad 9",
                "Numpad *",
                "Numpad +",
                "Separator",
                "Numpad -",
                "Numpad .",
                "Numpad /",
            ][usize::from(vk - 96)],
            _ => name,
        }
    }
    pub fn label(self, id: usize, en: bool) -> std::borrow::Cow<'static, str> {
        let name = self.name(id, en);
        if self.supports(id) {
            return name.into();
        }
        let reason = if en {
            "Unsupported"
        } else {
            "Не поддерживается"
        };
        format!("{name} — {reason}").into()
    }
    pub fn matches(self, id: usize, lowercase: &str) -> bool {
        self.supports(id)
            && self.entry(id).is_some_and(|(technical, _)| {
                [technical, self.name(id, true), self.name(id, false)]
                    .iter()
                    .any(|s| s.to_lowercase().contains(lowercase))
            })
    }
}
pub fn conflicts(action: usize, hot: usize) -> bool {
    Catalog::Action
        .source(action)
        .is_some_and(|s| Some(s) == Catalog::Activation.source(hot))
}
