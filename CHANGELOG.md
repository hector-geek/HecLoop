# Changelog

[English](#english) | [Русский](#русский)

## English

### 3.2.0

- Kept the tray icon registered across window states and added synchronized RU and EN switches.
- Combined the title bar and toolbar, added delayed tooltips and redesigned the hover hint.
- Grouped profile actions, added name validation and a themed deletion dialog, and protected the last profile.
- Expanded Diablo and Path of Exile image matching and moved version resource checks off the input thread.

### 3.1.0

- Renamed TenKeyClicker to HecLoop and updated Windows resources and tray status icons.
- Added first-run settings and startup migration with support for existing `.tkc` profiles.
- Added persistent per-profile targeting, automatic detection for Path of Exile and Diablo, and a safe unselected state.
- Added shared settings icons, a tray summary and hover-only footer hints.
- Reworked F1 Help into two columns with contextual troubleshooting and a privacy-filtered report.
- Added signed Stable updates, optional background downloads and rollback on a failed launch.
- Pinned the Ed25519 update key and added an isolated signing job with owner approval.
- Restarted the repeat interval after focus returns to avoid replaying missed input.

### 3.0.1

- Added a themed system tray menu with light and dark appearance, current clicker state, selected target, and activation key.
- Updated contextual hints immediately from mouse and keyboard focus events.
- Replaced the process-list button with a refresh icon and preserved the selected target when it remains available.
- Expanded the help and diagnostics window in English and Russian.
- Kept profile formats compatible with 3.0.0 and added no runtime dependencies.
- Standardized stable releases on semantic versioning and gated publication on successful Windows x64 tests and build.

### 3.0.0

- Rewrote the application in Rust and moved click scheduling out of the UI thread.
- Added native Windows input, process targeting, profile import and export, and a standalone executable.
- Rebuilt the interface with Win32, Direct2D, and DirectWrite.

## Русский

### 3.2.0

- Значок трея сохраняется при любом состоянии окна. Переключатели RU и EN синхронизированы.
- Заголовок и шапка объединены. Добавлены всплывающие подсказки с задержкой и обновлена нижняя подсказка.
- Действия с профилями сгруппированы. Добавлены проверка имени и подтверждение удаления в теме приложения. Последний профиль защищён от удаления.
- Расширено распознавание Diablo и Path of Exile. Проверка сведений о версии перенесена из потока ввода.

### 3.1.0

- TenKeyClicker переименован в HecLoop. Обновлены ресурсы Windows и значки состояния трея.
- Добавлен перенос настроек и автозагрузки при первом запуске. Сохранена поддержка профилей `.tkc`.
- Режим сохраняется в профиле. Добавлены автоопределение Path of Exile и Diablo и блокировка ввода без цели.
- Обновлены значки настроек, сводка в трее и подсказки при наведении.
- В справке по F1 появились две колонки, подсказки по текущей ситуации и отчёт без данных профиля.
- Добавлены подписанные стабильные обновления, фоновая загрузка по выбору и откат при ошибке запуска.
- Встроен открытый ключ Ed25519. Для подписания обновлений выделено отдельное задание с подтверждением владельца.
- После возврата фокуса интервал отсчитывается заново, пропущенные нажатия не воспроизводятся.

### 3.0.1

- Добавлено оформленное меню системного трея со светлой и тёмной темами, текущим состоянием кликера, выбранной целью и клавишей активации.
- Контекстные подсказки теперь сразу обновляются по событиям мыши и клавиатурного фокуса.
- Кнопка списка процессов заменена на значок обновления. Выбранная цель сохраняется, пока она доступна.
- Расширено окно справки и диагностики на русском и английском языках.
- Сохранена совместимость форматов профилей с 3.0.0, новых библиотек времени выполнения нет.
- Для стабильных выпусков введено семантическое версионирование. Публикация зависит от успешных тестов и сборки Windows x64.

### 3.0.0

- Приложение переписано на Rust, планировщик нажатий вынесен из потока интерфейса.
- Добавлены нативная обработка ввода Windows, привязка к процессу, импорт и экспорт профилей, автономный исполняемый файл.
- Интерфейс переработан на основе Win32, Direct2D и DirectWrite.
