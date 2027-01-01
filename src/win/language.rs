use super::*;
pub fn setting(i: usize, en: bool) -> &'static str {
    [
        ["Работать везде", "Work everywhere"],
        ["Автоопределение Path of Exile", "Auto-detect Path of Exile"],
        ["Автоопределение Diablo", "Auto-detect Diablo"],
        ["Имитация человека", "Human simulation"],
        ["Поверх всех окон", "Always on top"],
        ["Запуск сразу в трей", "Start in tray"],
        ["Автозапуск с Windows", "Start with Windows"],
        ["Защита от двойного запуска", "Prevent multiple instances"],
    ][i][en as usize]
}
pub fn issue(i: Issue, en: bool) -> &'static str {
    let pair = match i {
        Issue::NoTarget => [
            "Выберите приложение или режим работы перед запуском.",
            "Select an application or work mode before starting.",
        ],
        Issue::Empty => [
            "Включите хотя бы одно действие",
            "Enable at least one action",
        ],
        Issue::Wheel => [
            "Колесо мыши нельзя удерживать",
            "Cannot hold a wheel action",
        ],
        Issue::Conflict => [
            "Эта клавиша используется для запуска и остановки.",
            "This key is used to start and stop automation.",
        ],
        Issue::HotConflict => [
            "Эта клавиша уже назначена активному действию.",
            "This key is already assigned to an enabled action.",
        ],
        Issue::UnsupportedAction(_) => [
            "В профиле обнаружена неподдерживаемая клавиша. Выберите замену или отключите соответствующее действие.",
            "This profile contains an unsupported key. Choose a replacement or disable the affected action.",
        ],
        Issue::UnsupportedHot => [
            "Для продолжения выберите поддерживаемую клавишу активации.",
            "Choose a supported activation key to continue.",
        ],
        Issue::Unavailable => [
            "Выбранная клавиша активации недоступна. Выберите другую клавишу.",
            "The selected activation key is unavailable. Choose another key.",
        ],
        Issue::Duplicate => [
            "Повтор названия или конфликт удержания",
            "Duplicate name or conflicting hold",
        ],
        Issue::Invalid => [
            "Проверьте название и настройки профиля",
            "Check profile name and settings",
        ],
        Issue::Full => ["Заняты все 24 профиля", "All 24 profiles are in use"],
    };
    pair[en as usize]
}
pub fn forced(en: bool) -> &'static str {
    [
        "Для Path of Exile режим обязателен. Интервалы между повторами меняются случайно. Минимум — 400 мс.",
        "Required for Path of Exile. Randomizes the timing between repeats. Minimum interval: 400 ms.",
    ][en as usize]
}
pub fn forced_tray(en: bool) -> &'static str {
    [
        "Обязательно для Path of Exile. Случайные интервалы между повторами от 400 мс.",
        "Required for Path of Exile. Randomizes repeat intervals. Minimum: 400 ms.",
    ][en as usize]
}

pub fn simulation_enabled(en: bool) -> &'static str {
    [
        "Включено. Вносит случайные изменения в интервалы между действиями. Минимальный интервал — 400 мс.",
        "On. Randomizes the timing between actions. Minimum interval: 400 ms.",
    ][en as usize]
}

pub fn category(i: usize, en: bool) -> &'static str {
    [["Режим работы", "Work mode"], ["Настройки", "Settings"]][i][en as usize]
}
pub fn tip(c: Control, en: bool) -> &'static str {
    use Control::*;
    let pair = match c {
        Counter => [
            "Сколько строк включено из всех настроенных.",
            "Enabled rows out of the total number of rows.",
        ],
        Add => ["Добавить строку.", "Add a row."],
        Subtract => ["Удалить последнюю строку.", "Remove the last row."],
        Remove(_) => ["Удалить эту строку.", "Remove this row."],
        On(_) => [
            "Включить или отключить эту строку",
            "Enable or disable this row",
        ],
        Key(_) => [
            "Поиск по названию и категории. Enter — выбрать, Esc — очистить или закрыть.",
            "Search by name or category. Enter selects, Esc clears or closes.",
        ],
        Hold(_) => [
            "Удерживает выбранную клавишу вместо повторных нажатий. Интервал не используется.",
            "Keeps the selected key down instead of repeating it. The interval is ignored.",
        ],
        Interval(_) => [
            "Задаёт задержку между нажатиями от 1 до 600 000 мс. Стрелки ↑ и ↓ меняют её на 1 мс.",
            "Sets the delay between presses from 1 to 600,000 ms. Use ↑ and ↓ to adjust by 1 ms.",
        ],
        Profile => [
            "Загружает действия, приложение и клавишу активации из выбранного профиля.",
            "Loads actions, the application and the activation key from a saved profile.",
        ],
        Manage => [
            "Создайте, измените, импортируйте или экспортируйте профиль.",
            "Create, edit, import or export a profile.",
        ],
        Process => [
            "При ручном выборе нажатия получает только активное окно выбранного приложения.",
            "Manual selection sends input only to a matching foreground window.",
        ],
        Hot => [
            "Нажмите клавишу или прокрутите колесо вне HecLoop. Прокрутка также может передаваться активному окну.",
            "Press the key or scroll outside HecLoop. The active app can also receive the scroll.",
        ],
        Theme(false) => ["Светлая тема", "Light theme"],
        Theme(true) => ["Тёмная тема", "Dark theme"],
        Lang(false) => [
            "Устанавливает русский язык интерфейса.",
            "Switches the interface to Russian.",
        ],
        Lang(true) => [
            "Устанавливает английский язык интерфейса.",
            "Switches the interface to English.",
        ],
        Minimize => [
            "Скрывает окно в системном трее.",
            "Hides the window in the system tray.",
        ],
        Maximize => [
            "Разворачивает окно или возвращает прежний размер.",
            "Maximizes or restores the window.",
        ],
        Close => [
            "Останавливает нажатия и закрывает HecLoop.",
            "Stops input and exits HecLoop.",
        ],
        Info => [
            "Показывает, как настроить нажатия, запустить кликер и проверить обновления.",
            "Learn how to set up actions, start automation and check for updates.",
        ],
        Start => [
            "Запускает выбранные действия или останавливает их и отпускает удерживаемые клавиши.",
            "Starts enabled actions or stops them and releases any held keys.",
        ],
        Setting(0) => [
            "Нажатия получает любое активное приложение. Режим сохранится в этом профиле.",
            "Sends input to any foreground app. This choice is saved in this profile.",
        ],
        Setting(1) => [
            "Ждёт активного окна Path of Exile или Path of Exile 2. Выключите режим, чтобы снять выбор.",
            "Waits for Path of Exile or Path of Exile 2 to be in front. Turn off to clear the selection.",
        ],
        Setting(2) => [
            "Нажатия получает только активная игра серии Diablo. Выключите режим, чтобы снять выбор.",
            "Sends input only to a Diablo game in the foreground. Turn off to clear the selection.",
        ],
        Setting(LOW_LOAD_SETTING) => [
            "Вносит случайные изменения в интервалы между действиями. Минимальный интервал — 400 мс.",
            "Randomizes the timing between actions. Minimum interval: 400 ms.",
        ],
        Setting(ALWAYS_ON_TOP_SETTING) => [
            "Удерживает окно HecLoop поверх других приложений.",
            "Keeps the HecLoop window above other applications.",
        ],
        Setting(5) => [
            "При следующем запуске оставляет значок в трее и скрывает главное окно.",
            "Hides the main window and shows the tray icon the next time you open the app.",
        ],
        Setting(6) => [
            "Запускает HecLoop при входе в Windows под вашей учётной записью.",
            "Opens HecLoop when you sign in to Windows.",
        ],
        Setting(_) => [
            "При повторном запуске открывает окно уже работающего экземпляра.",
            "Restores the existing window when you launch HecLoop again.",
        ],
    };
    pair[en as usize]
}

pub fn interval(ms: u32, simulation: bool, forced: bool, en: bool) -> String {
    if !simulation {
        return if en {
            format!("Repeat every {ms} ms. Use ↑ or ↓ to adjust by 1 ms.")
        } else {
            format!("Интервал между нажатиями — {ms} мс. Шаг стрелок ↑ и ↓ — 1 мс.")
        };
    }
    let message = if forced {
        [
            "Случайные интервалы между повторами · Минимум 400 мс · Обязательно для Path of Exile",
            "Randomized repeat intervals · Minimum 400 ms · Required for Path of Exile",
        ]
    } else if ms < MIN_KEY_INTERVAL_MS {
        [
            "Случайные интервалы между повторами · Минимум 400 мс · Исходная настройка сохранена",
            "Randomized repeat intervals · Minimum 400 ms · Original setting preserved",
        ]
    } else {
        [
            "Случайные интервалы между повторами · Минимум 400 мс",
            "Randomized repeat intervals · Minimum 400 ms",
        ]
    };
    message[en as usize].to_owned()
}

#[test]
fn interval_explains_temporary_minimum() {
    for en in [true, false] {
        let saved = if en {
            "Original setting preserved"
        } else {
            "Исходная настройка сохранена"
        };
        let minimum = MIN_KEY_INTERVAL_MS.to_string();
        assert!(simulation_enabled(en).contains(&minimum));
        assert!(tip(Control::Setting(LOW_LOAD_SETTING), en).contains(&minimum));
        for ms in [1, 10, 100, 399, 400, 401, 480, 500, 1000, 600000] {
            let regular = interval(ms, false, false, en);
            assert!(regular.contains(&ms.to_string()));
            assert!(!regular.contains(" · "));
            for forced in [false, true] {
                let text = interval(ms, true, forced, en);
                assert!(text.contains(&minimum));
                assert_eq!(text.contains("Path of Exile"), forced);
                assert_eq!(text.contains(saved), !forced && ms < MIN_KEY_INTERVAL_MS);
                assert!(!text.contains(['%', '–']));
            }
        }
        assert!(!interval(1, false, false, en).contains(&minimum));
        assert_ne!(
            simulation_enabled(en),
            tip(Control::Setting(LOW_LOAD_SETTING), en)
        );
        for hint in [
            forced(en),
            forced_tray(en),
            simulation_enabled(en),
            tip(Control::Setting(LOW_LOAD_SETTING), en),
        ] {
            assert!(
                hint.to_lowercase()
                    .contains(if en { "random" } else { "случайн" })
            );
            assert!(hint.contains(&minimum) && !hint.contains('%'));
        }
        assert!(forced(en).contains("Path of Exile") && forced_tray(en).contains("Path of Exile"));
    }
}
