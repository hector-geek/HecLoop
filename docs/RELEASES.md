# Stable releases

[English](RELEASES.md) | [Русский](RELEASES.ru.md) · Project: [hector-geek/TenKeyClicker](https://github.com/hector-geek/TenKeyClicker)

TenKeyClicker publishes Windows x64 builds as stable GitHub Releases. Each release uses semantic versioning: `MAJOR.MINOR.PATCH`, with a matching `vMAJOR.MINOR.PATCH` Git tag.

GitHub Actions runs the documentation checks, tests, Windows build, executable architecture validation, and SHA-256 verification before publishing. The release job is skipped if any preceding job fails. A successful release contains only the standalone `TenKeyClicker.exe` and its `SHA256.txt` checksum. Release notes are maintained in English and Russian under [`docs/releases/`](releases/3.0.1.md).

Download the current version from [GitHub Releases](https://github.com/hector-geek/TenKeyClicker/releases). Verify the downloaded executable before running it:

```powershell
Get-FileHash .\TenKeyClicker.exe -Algorithm SHA256
```

Compare the result with the `TenKeyClicker.exe` entry in the release's `SHA256.txt` file. A checksum detects accidental file changes; it is not a digital publisher signature.
