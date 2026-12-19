# Стабильные выпуски

[English](RELEASES.md) | [Русский](RELEASES.ru.md) · Проект: [hector-geek/TenKeyClicker](https://github.com/hector-geek/TenKeyClicker)

TenKeyClicker публикует сборки Windows x64 в виде стабильных GitHub Releases. Для версий используется семантическая схема `MAJOR.MINOR.PATCH`, тег Git имеет вид `vMAJOR.MINOR.PATCH` и совпадает с версией приложения.

До публикации GitHub Actions проверяет документацию, запускает тесты и сборку Windows, проверяет архитектуру исполняемого файла и его SHA-256. Задача публикации пропускается при ошибке любого предыдущего этапа. В успешный выпуск входят только автономный `TenKeyClicker.exe` и его контрольная сумма `SHA256.txt`. Описания выпусков на английском и русском хранятся в [`docs/releases/`](releases/3.0.1.md).

Скачайте текущую версию из раздела [GitHub Releases](https://github.com/hector-geek/TenKeyClicker/releases). Перед запуском проверьте файл:

```powershell
Get-FileHash .\TenKeyClicker.exe -Algorithm SHA256
```

Сравните результат со строкой `TenKeyClicker.exe` в `SHA256.txt` из того же выпуска. Контрольная сумма обнаруживает случайные изменения файла, но не является цифровой подписью издателя.
