<img src="assets/HecLoop.png" width="84" alt="HecLoop">

# HecLoop 3.1.0

[English](README.md) | [Русский](README.ru.md)

[Стабильные выпуски](https://github.com/hector-geek/HecLoop/releases) · [История изменений](CHANGELOG.md) · Автор проекта: [Hector Geek](https://github.com/hector-geek)

Лёгкая программа с открытым исходным кодом для автоматизации нажатий клавиатуры и мыши в Windows. HecLoop написана на Rust и запускается одним EXE в Windows 10 22H2 и Windows 11 x64.

## Возможности

- Настройка до десяти клавиатурных или мышиных действий с отдельными интервалами и режимом удержания.
- Запуск и остановка действий назначенной клавишей активации. По умолчанию используется средняя кнопка мыши.
- Привязка к выбранному окну приложения или включение режима «Работать везде».
- Несколько профилей с импортом и экспортом в файл `.tkc`.
- Светлая и тёмная темы, английский и русский интерфейс, меню системного трея.
- Справка по **F1** с управлением, возможностями, диагностикой, ссылками и обновлениями.

Синтетический ввод подчиняется ограничениям Windows `SendInput`. Windows может блокировать события для приложения, запущенного с повышенными правами. Соблюдайте правила программы, в которой используете кликер.

## Загрузка и запуск

Скачайте [`HecLoop.exe`](https://github.com/hector-geek/HecLoop/releases/latest/download/HecLoop.exe) из последнего стабильного выпуска и проверьте его по приложенному файлу `SHA256.txt`. Установщик, .NET и Visual C++ Redistributable не нужны. Перед включением автозапуска выберите постоянную папку для файла.

Для первой проверки откройте пустой документ в Блокноте и выберите его окно в разделе «Окно / процесс». Включите строку, настройте действие и интервал, затем нажмите «Старт». Чтобы отправлять нажатия, переместите фокус в целевое окно. Нажмите клавишу активации или «Стоп», чтобы остановить кликер.

По умолчанию для активации используется средняя кнопка мыши (`MButton`). Ручная привязка запоминает имя исполняемого файла. Если запущено несколько процессов с таким именем, может быть выбрано активное окно любого из них. Режим «Работать везде» выключается при выходе из приложения.

Индикатор строки показывает её состояние: серый — выключена, зелёный — повторное нажатие, синий — удержание. Удерживаемая клавиша отпускается при остановке или потере целевого окна. Удержание колеса мыши недоступно.

## Профили и пользовательские данные

Профили хранятся в параметрах реестра Windows текущего пользователя. Для импорта и экспорта используются файлы `.tkc`. Перед переносом или переустановкой приложения сохраните отдельную копию важных профилей.

Закройте TenKeyClicker 3.0.1 до запуска HecLoop. При первом запуске приложение скопирует поддерживаемые настройки и перенесёт распознанную запись автозагрузки. [Перенос и возврат](docs/UPDATES.ru.md).

## Скриншоты

<table width="100%">
  <tr>
    <td width="50%" align="center"><strong>Тёмная тема</strong><br><a href="docs/screenshots/main-dark-ru.png"><img src="docs/screenshots/main-dark-ru.png" alt="Главное окно HecLoop, тёмная тема, русский интерфейс" width="100%"></a></td>
    <td width="50%" align="center"><strong>Светлая тема</strong><br><a href="docs/screenshots/main-light-en.png"><img src="docs/screenshots/main-light-en.png" alt="Главное окно HecLoop, светлая тема, английский интерфейс" width="100%"></a></td>
  </tr>
  <tr>
    <td width="50%" align="center"><strong>Справка · Тёмная тема</strong><br><a href="docs/screenshots/help-dark-ru.png"><img src="docs/screenshots/help-dark-ru.png" alt="Справка HecLoop, тёмная тема, русский интерфейс" width="100%"></a></td>
    <td width="50%" align="center"><strong>Справка · Светлая тема</strong><br><a href="docs/screenshots/help-light-en.png"><img src="docs/screenshots/help-light-en.png" alt="Справка HecLoop, светлая тема, английский интерфейс" width="100%"></a></td>
  </tr>
</table>

## Сборка и тестирование в Windows

Установите стабильный Rust для MSVC, Python 3.11 или новее для проверок репозитория, Visual Studio Build Tools с компонентом «Разработка классических приложений на C++» и Windows SDK. Откройте Developer PowerShell для x64 в корне репозитория. Python не нужен для запуска приложения.

```powershell
.\tools\build_windows.ps1
Get-FileHash .\dist\HecLoop.exe -Algorithm SHA256
```

Скрипт локально собирает и проверяет `dist/HecLoop.exe` и `dist/SHA256.txt`.

## Документация

- [Архитектура](docs/ARCHITECTURE.ru.md) · [Architecture](docs/ARCHITECTURE.md)
- [Сборка](docs/BUILD.ru.md) · [Build guide](docs/BUILD.md)
- [Участие в разработке](docs/CONTRIBUTING.ru.md) · [Contributing](docs/CONTRIBUTING.md)
- [Ограничения](docs/LIMITATIONS.ru.md) · [Known limitations](docs/LIMITATIONS.md)
- [Стабильные выпуски](docs/RELEASES.ru.md) · [Stable releases](docs/RELEASES.md)
- [Выпуски и обновления](docs/UPDATES.ru.md) · [Release and update policy](docs/UPDATES.md)
- [Указатель документации](docs/INDEX.ru.md) · [Documentation index](docs/INDEX.md)
- [Лицензия MIT](LICENSE)

Для стабильного выпуска нужны успешные проверки Windows и подтверждение хеша конкретной сборки. Для ручной проверки выберите **F1 → Проверить обновления**. Автообновление при следующем запуске по умолчанию выключено.
