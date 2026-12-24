# Changelog

[English](#english) | [Русский](#русский)

## English

### 3.4.1

- Keep row controls in place across layouts. Configured rows are removed immediately. Short lists stay centered.
- New General and ambiguous profiles require a target. Saved choices are preserved.
- Reuse the update schedule after restart, verify Windows version resources and recover missed worker notifications. See the [release notes](docs/releases/3.4.1.md).

### 3.4.0

- Profiles now store 1–15 rows. New profiles start with nine disabled assignments. A compact layout fits up to five rows. Key lists, settings and tray controls have clearer groups.
- A profile name can select a game series until you set the target manually. Recognized Path of Exile targets require Low load mode. See the [release notes](docs/releases/3.4.0.md).

### 3.3.1

Intermediate version. Included in [3.4.0](docs/releases/3.4.0.md).

- Low load mode now varies repeats by up to ±15%, keeps 500 ms per key and leaves 30 ms between different inputs. Expired repeats are skipped.
- Corrected the handling of delayed and failed sends. Updated Help and tooltips. See the [release notes](docs/releases/3.3.1.md).

### 3.3.0

Intermediate version. Included in [3.4.0](docs/releases/3.4.0.md).

- Low load mode spreads repeats across rows and temporarily applies a 500 ms minimum per key. Each profile stores its own choice and original intervals.
- Interval edits are validated before use. Coincident repeats of the same key are merged and late wakes no longer trigger an immediate catch-up press.
- Updated the settings and tray menus, Help and category dividers. See the [release notes](docs/releases/3.3.0.md).

### 3.2.6

- Edit and filter actions, activation options, windows and profiles from the keyboard. Search understands aliases and the other keyboard layout.
- Browse grouped assignments, identify windows by PID and see profile modes alongside game icons. The profile selector adapts to the window width. See the [release notes](docs/releases/3.2.6.md).

### 3.2.5

Intermediate version. Included in [3.2.6](docs/releases/3.2.6.md).

- Choose from 97 actions and 37 activation options, including Pause and Scroll Lock for activation only.
- Start or stop with one wheel gesture. Search for mouse assignments by their English, Russian or technical names.
- Keep legacy profile IDs and identify conflicting or unsupported assignments before starting. See the [release notes](docs/releases/3.2.5.md).

### 3.2.4

Intermediate version. Included in [3.2.6](docs/releases/3.2.6.md).

- Choose a theme in the title bar or tray. The process list refreshes on open. New blank profiles require a target and actions.
- Preserved unfinished profile edits in the tray, window selection across deletion and visible keyboard selection after scrolling.
- Added hold safety checks, input failure states and bounded registry retries.
- Check on startup, respect retry delays and defer a pending update without losing the package. See the [release notes](docs/releases/3.2.4.md).

### 3.2.3

- Reorganized Help around setup and target modes. Troubleshooting now suggests an action for the current profile, shortcut and window state.
- Removed the diagnostic report, its buttons and the input counters behind it. Kept input checks and key release retries.
- Combined animation timers for the main controls and Help, limited redraws and reused GDI objects.
- Skipped redundant writes for unchanged window geometry and update schedules.

### 3.2.2

Intermediate version. Included in [3.2.3](docs/releases/3.2.3.md).

- Open Help with **?**. F1 can now be assigned to a row or used for activation.
- Kept one custom title bar, updated resize hit testing and clipped icon painting to damaged regions.
- Added smooth hover transitions and a 180 ms delay before hiding hints.
- Bound manual input to one selected instance and moved window listing and profile file transfers off the UI thread.
- Added 30-minute background checks with conditional requests, retry delays and reuse of verified downloads.
- Added installation status in Help, explicit stop confirmation and a process-based wait for all target clients to exit.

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
- Reworked Help into two columns with contextual troubleshooting and a privacy-filtered report.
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

Historical baseline. No separate tag or release is present in this repository.

- Rewrote the application in Rust and moved click scheduling out of the UI thread.
- Added native Windows input, process targeting, profile import and export, and a standalone executable.
- Rebuilt the interface with Win32, Direct2D, and DirectWrite.

## Русский

### 3.4.1

- Кнопки управления строками остаются на месте при смене компоновки. Настроенные строки удаляются сразу. Короткие списки выровнены по центру.
- Для нового General и профилей с неоднозначным именем нужно выбрать цель. Сохранённые назначения остаются в силе.
- После перезапуска учитывается расписание обновлений. Добавлены проверка ресурса версии Windows и обработка пропущенных уведомлений от фоновых задач. См. [описание выпуска](docs/releases/3.4.1.md).

### 3.4.0

- Профиль хранит от 1 до 15 строк. В новом профиле девять выключенных назначений. До пяти строк действует компактный вид. В списках клавиш, настройках и трее выделены группы.
- Имя профиля определяет серию игр до ручного выбора цели. Для распознанных целей Path of Exile обязателен режим низкой нагрузки. См. [описание выпуска](docs/releases/3.4.0.md).

### 3.3.1

Промежуточная версия. Изменения вошли в [3.4.0](docs/releases/3.4.0.md).

- В режиме низкой нагрузки интервалы повторов меняются в пределах ±15%. Действуют минимумы 500 мс для одной клавиши и 30 мс между разными. Просроченные повторы пропускаются.
- Исправлена обработка задержек и неудачных отправок. Обновлены справка и подсказки. Подробнее в [описании версии](docs/releases/3.3.1.md).

### 3.3.0

Промежуточная версия. Изменения вошли в [3.4.0](docs/releases/3.4.0.md).

- Режим низкой нагрузки разносит повторы строк во времени и временно задаёт минимум 500 мс для каждой клавиши. Профили хранят выбор режима и исходные интервалы.
- Программа проверяет интервалы перед применением, объединяет совпавшие повторы одной клавиши и пропускает запоздавшие повторы без мгновенного догоняющего нажатия.
- Обновлены настройки, меню трея, справка и разделители категорий. Подробности в [описании выпуска](docs/releases/3.3.0.md).

### 3.2.6

- Редактируйте запросы и отбирайте действия, клавиши активации, окна и профили с клавиатуры. Поиск учитывает синонимы и другую раскладку.
- Назначения сгруппированы, у окон виден PID, у профилей — режим и игровая иконка. Поле профиля подстраивается под ширину окна. См. [описание выпуска](docs/releases/3.2.6.md).

### 3.2.5

Промежуточная версия. Изменения вошли в [3.2.6](docs/releases/3.2.6.md).

- Доступны 97 действий и 37 вариантов активации. Pause и Scroll Lock оставлены только для активации.
- Запуск и остановка работают по одному жесту колеса. Назначения мыши можно найти по русским, английским и техническим названиям.
- Старые идентификаторы профилей сохраняются. Перед запуском проверяются конфликты и неподдерживаемые назначения. Подробнее в [описании выпуска](docs/releases/3.2.5.md#русский).

### 3.2.4

Промежуточная версия. Изменения вошли в [3.2.6](docs/releases/3.2.6.md).

- Тема выбирается в заголовке и трее. Список процессов обновляется при открытии. В пустом профиле нужно выбрать цель и действия.
- Сохраняются правка профиля при сворачивании, привязка оставшегося профиля при удалении и видимое выделение после прокрутки.
- Добавлены резервная проверка удержания, состояния ошибок ввода и ограниченные повторы записи в реестр.
- Проверка при запуске учитывает паузы после сбоев. Установку можно отложить без потери пакета. Подробнее в [описании выпуска](docs/releases/3.2.4.md#русский).

### 3.2.3

- Справка объясняет настройку и режимы работы. Подсказка учитывает профиль, клавишу активации и состояние окна.
- Удалены диагностический отчёт, его кнопки и счётчики ввода. Сохранены проверка ввода и повторные попытки отпустить клавиши.
- Переходы элементов главного окна и справки используют общий таймер. Ограничены области перерисовки, повторно используются объекты GDI.
- Убраны лишние записи при неизменных размерах и положении окна или расписании обновлений.

### 3.2.2

Промежуточная версия. Изменения вошли в [3.2.3](docs/releases/3.2.3.md).

- Справка открывается через «?». Теперь F1 можно назначить действием строки или клавишей активации.
- Оставили один собственный заголовок, уточнили области изменения размера и ограничили отрисовку значков обновляемыми участками.
- Добавили плавную подсветку и задержку 180 мс перед скрытием подсказок.
- Закрепили ручную привязку за выбранным экземпляром. Список окон и операции с файлами профилей обрабатываются в фоне.
- Добавлены фоновые проверки каждые 30 минут с условными запросами, паузами между повторами и повторным использованием проверенных загрузок.
- В справке виден статус установки. Остановка требует подтверждения, а установка ждёт завершения всех целевых процессов.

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
- В справке появились две колонки, подсказки по текущей ситуации и отчёт без данных профиля.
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

Исходная версия. В этом репозитории нет отдельного тега или выпуска.

- Приложение переписано на Rust, планировщик нажатий вынесен из потока интерфейса.
- Добавлены нативная обработка ввода Windows, привязка к процессу, импорт и экспорт профилей, автономный исполняемый файл.
- Интерфейс переработан на основе Win32, Direct2D и DirectWrite.
