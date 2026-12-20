# Сборка и тестирование

[English](BUILD.md) | [Русский](BUILD.ru.md)

## Windows x64

Установите Rust через rustup, Python 3.11+, Visual Studio Build Tools с компонентом «Разработка классических приложений на C++» и Windows SDK. Откройте Developer PowerShell x64 в корне исходников. Файл инструментов задаёт Rust 1.93.1, rustfmt и Clippy. Компилятор ресурсов `rc.exe` входит в Windows SDK. Все эти инструменты нужны только для сборки.

```powershell
.\tools\build_windows.ps1
Get-FileHash .\dist\HecLoop.exe -Algorithm SHA256
```

[Скрипт](../tools/build_windows.ps1) проверяет исходники и документацию, загружает зависимости из `Cargo.lock`, проверяет форматирование и код, последовательно выполняет тесты всех целей и собирает `HecLoop` в режиме Release для `x86_64-pc-windows-msvc` со статической CRT. Затем он проверяет метаданные PE и создаёт `dist/SHA256.txt`. Для локальной сборки из архива история Git не нужна. Для публикации требуется полный клон.

## Linux

Для переносимых проверок в Git выполните `bash tools/setup-linux.sh`. Дополнительный [скрипт кросс-сборки](../tools/cross_build.py) использует Zig 0.13.0 из PATH для ресурсов и поддержки среды выполнения, Rust LLD и каталог библиотек x64 из пакета Debian mingw-w64-x86-64-dev 12.0.0-5. Он сочетает целевую платформу Rust MSVC со стартовым кодом MinGW-w64 и системной MSVCRT Windows. Небольшой дескриптор ABI компилируется только в этом режиме.

```sh
rustup target add x86_64-pc-windows-msvc
cargo fetch --locked --target x86_64-pc-windows-msvc
python3 tools/cross_build.py /usr/x86_64-w64-mingw32/lib --runner /usr/lib/wine/wine64
```

Используйте изолированный графический префикс Wine. Без `--runner` скрипт только собирает и проверяет файлы. Нативная и кросс-сборка могут различаться побайтно. Проверяйте каждую новую сборку с другим SHA-256 отдельно. См. [проверку выпуска](RELEASES.ru.md).

Обновляйте [лицензии зависимостей Rust](../assets/LICENSE-Rust.md) вместе с Cargo.lock. Сборка встраивает текст уведомлений в EXE.
