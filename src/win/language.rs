use super::*;
pub fn setting(i: usize, en: bool) -> &'static str {
    [
        ["Работать везде", "Work everywhere"],
        ["Автоопределение Path of Exile", "Auto-detect Path of Exile"],
        ["Автоопределение Diablo", "Auto-detect Diablo"],
        ["Режим низкой нагрузки", "Low load mode"],
        ["Поверх всех окон", "Always on top"],
        ["Запуск сразу в трей", "Start in tray"],
        ["Автозапуск с Windows", "Start with Windows"],
        ["Защита от двойного запуска", "Prevent multiple instances"],
    ][i][en as usize]
}
pub fn issue(i: Issue, en: bool) -> &'static str {
    let pair = match i {
        Issue::NoTarget => [
            "Выберите целевое окно или включите режим автоматизации.",
            "Select a target window or enable an automation mode.",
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
        "Для выбранного режима Path of Exile режим низкой нагрузки включён автоматически. Чтобы отключить его, измените целевой режим или выбранный процесс.",
        "Low load mode is automatically enabled for the selected Path of Exile target. Change the target mode or selected process to disable it.",
    ][en as usize]
}
pub fn category(i: usize, en: bool) -> &'static str {
    [
        ["РЕЖИМ РАБОТЫ", "TARGET MODE"],
        ["ПРОИЗВОДИТЕЛЬНОСТЬ", "PERFORMANCE"],
        ["ПРИЛОЖЕНИЕ", "APPLICATION"],
    ][i][en as usize]
}
pub fn tip(c: Control, en: bool) -> &'static str {
    use Control::*;
    let pair = match c {
        Counter => [
            "Количество включённых строк из общего количества.",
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
            "Загружает действия, процесс и клавишу активации из выбранного профиля.",
            "Loads actions, the target process and the activation key from a saved profile.",
        ],
        Manage => [
            "Создайте, измените, импортируйте или экспортируйте профиль.",
            "Create, edit, import or export a profile.",
        ],
        Process => [
            "Выбор EXE выключает три режима. Нажатия получит только активное окно этого процесса.",
            "Selecting an EXE turns off the three switches. Only a matching foreground window receives input.",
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
            "Ждёт активного окна Path of Exile или Path of Exile 2. Снимите флажок, чтобы отменить выбор.",
            "Waits for Path of Exile or Path of Exile 2 to be in front. Turn off to clear the selection.",
        ],
        Setting(2) => [
            "Нажатия получает только активная игра серии Diablo. Снимите флажок, чтобы отменить выбор.",
            "Sends input only to a Diablo game in the foreground. Turn off to clear the selection.",
        ],
        Setting(LOW_LOAD_SETTING) => [
            "Распределяет нажатия во времени и меняет интервалы до ±15%. Минимум на клавишу — 500 мс.",
            "Spreads key presses over time and varies intervals by up to ±15%. Minimum per key — 500 ms.",
        ],
        Setting(4) => [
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
