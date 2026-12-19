# Stable releases and updates

[English](UPDATES.md) | [Русский](UPDATES.ru.md)

The project uses one public GitHub repository and one Stable release stream. Stable version tags use the exact form `vMAJOR.MINOR.PATCH`. The application has no release-channel setting, and saved profiles do not contain a channel value.

## Release workflow

The Windows x64 workflow runs formatting, documentation checks, native and regression tests, then builds a standalone EXE. A GitHub Release is created only for a valid version tag after that job succeeds. It contains the Windows x64 executable and its SHA-256 checksum. The release notes file in `docs/releases/` is included in English and Russian. Pull requests and ordinary branch pushes never publish releases.

## Existing user data

The application does not store an update channel. Its existing settings and profiles remain in the same Windows registry locations and keep their current TKP1, TKP3, and TKC3 formats. Removing the former channel design therefore requires no profile conversion and does not delete or rewrite user data.

## Update client status

`src/semver.rs` parses and compares strict `MAJOR.MINOR.PATCH` values. Automatic checks against GitHub Releases, download, cryptographic update verification, EXE replacement, and rollback are not implemented in the application. SHA-256 is used by CI to detect file mismatch; it is not a publisher signature. The current app does not download or install updates, so this documentation does not promise an updater that is absent from the code.
