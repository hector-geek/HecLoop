use super::*;
pub fn setting(i: usize, en: bool) -> &'static str {
    [
        ["Работать везде", "Work everywhere"],
        ["Поверх всех окон", "Always on top"],
        ["Запуск сразу в трей", "Start in tray"],
        ["Автозапуск с Windows", "Start with Windows"],
        ["Защита от двойного запуска", "Prevent multiple instances"],
    ][i][en as usize]
}
pub fn issue(i: Issue, en: bool) -> &'static str {
    let pair = match i {
        Issue::Empty => [
            "Включите хотя бы одно действие",
            "Enable at least one action",
        ],
        Issue::Wheel => [
            "Колесо мыши нельзя удерживать",
            "Cannot hold a wheel action",
        ],
        Issue::Conflict => [
            "Клавиша запуска уже используется в строке",
            "Activation key is in use",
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
pub fn tip(c: Control, en: bool) -> &'static str {
    use Control::*;
    let pair = match c {
        On(_) => [
            "Включить или отключить эту строку",
            "Enable or disable this row",
        ],
        Key(_) => [
            "Выберите клавишу или кнопку мыши. В списке можно искать по названию",
            "Choose a key or mouse button. Type to search",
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
            "Ограничивает нажатия активным окном выбранного процесса. Для мыши наведите курсор на это окно.",
            "Limits input to the selected app in the foreground. For mouse actions, keep the pointer over its window.",
        ],
        Refresh => ["Обновить список процессов", "Refresh process list"],
        Hot => [
            "Одно нажатие запускает действия, следующее останавливает их. Работает и в трее.",
            "Press once to start and again to stop, even when the app is in the tray.",
        ],
        Theme => [
            "Меняет светлое и тёмное оформление окна и меню трея.",
            "Switches the window and tray menu between light and dark themes.",
        ],
        Lang => [
            "Переключает интерфейс на английский язык.",
            "Switches the interface to Russian.",
        ],
        Info => [
            "Объясняет настройки и позволяет скопировать диагностику сеанса.",
            "Explains the settings and lets you copy session diagnostics.",
        ],
        Start => [
            "Запускает выбранные действия или останавливает их и отпускает удерживаемые клавиши.",
            "Starts enabled actions or stops them and releases any held keys.",
        ],
        Setting(0) => [
            "Разрешает отправку нажатий независимо от выбранного процесса до выхода из программы.",
            "Allows input regardless of the selected process until you exit TenKeyClicker.",
        ],
        Setting(1) => [
            "Удерживает окно TenKeyClicker поверх других приложений.",
            "Keeps the TenKeyClicker window above other applications.",
        ],
        Setting(2) => [
            "При следующем запуске оставляет значок в трее и скрывает главное окно.",
            "Hides the main window and shows the tray icon the next time you open the app.",
        ],
        Setting(3) => [
            "Запускает TenKeyClicker при входе в Windows под вашей учётной записью.",
            "Opens TenKeyClicker when you sign in to Windows.",
        ],
        Setting(_) => [
            "При повторном запуске открывает окно уже работающего экземпляра.",
            "Restores the existing window when you launch TenKeyClicker again.",
        ],
    };
    pair[en as usize]
}
