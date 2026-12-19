# Сборка и тестирование

[English](BUILD.md) | [Русский](BUILD.ru.md)

## Windows x64

Установите набор Rust из `rust-toolchain.toml`, цель `x86_64-pc-windows-msvc`, Python 3.11 или новее для проверок репозитория, Visual Studio Build Tools с компонентом «Разработка классических приложений на C++» и Windows SDK. Компилятор ресурсов `rc.exe` должен быть доступен в `PATH`. Выполняйте команды в Developer PowerShell для x64 из корня репозитория. Python не нужен для запуска приложения.

```powershell
rustup target add x86_64-pc-windows-msvc
cargo fetch --locked --target x86_64-pc-windows-msvc
cargo fmt --all --check
python tools/author_preflight.py
python tools/public_preflight.py
python tools/handbook.py check
python tools/release_preflight.py
cargo test --frozen --release --target x86_64-pc-windows-msvc -- --test-threads 1
cargo build --frozen --release --target x86_64-pc-windows-msvc --bin TenKeyClicker
```

Автономный EXE появится в `target\x86_64-pc-windows-msvc\release\TenKeyClicker.exe`. Файл `.cargo/config.toml` включает статическую компоновку CRT.

## Проверки в Linux

В Linux можно выполнить форматирование, проверки документации и регрессионный набор для платформенно-независимой части. Запустите `bash tools/setup-linux.sh`, чтобы при необходимости установить выбранный Rust, получить закреплённые зависимости и выполнить эти проверки. Для сборки Windows-приложения нужны библиотеки и SDK MSVC; официальная сборка выпускается на runner Windows в GitHub Actions.

## Проверки перед отправкой

После клонирования один раз включите hook репозитория, чтобы аудит публичных файлов и проверки документации запускались перед каждой отправкой:

```powershell
git config core.hooksPath .githooks
```

## Стабильные выпуски

GitHub Actions проверяет документацию и версии, запускает тесты, собирает приложение Windows x64 и проверяет архитектуру PE и SHA-256. Выпуск публикуется только после успешного workflow для соответствующего тега `vMAJOR.MINOR.PATCH` в `main`. В релиз входят `TenKeyClicker.exe` и `SHA256.txt`. См. [правила выпусков](RELEASES.ru.md).
