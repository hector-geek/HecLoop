# Changelog

[English](#english) | [Русский](#русский)

## English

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
