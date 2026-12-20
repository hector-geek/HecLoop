# Stable releases

[English](RELEASES.md) | [Русский](RELEASES.ru.md)

HecLoop uses the `hecloop` branch and Stable tags of the form `vMAJOR.MINOR.PATCH`. The version in `Cargo.toml` drives the window title, Help, manifest and EXE resources. Keep the lockfile, READMEs, changelog and [bilingual notes](releases/3.1.0.md) synchronized.

1. Review the changes and enable `git config core.hooksPath .githooks`. Run the [checks](CONTRIBUTING.md) and [Windows build](BUILD.md).
2. Test the exact binary and record its SHA-256. Check that branch CI passed on that revision before tagging. Pushes, pull requests and tags run checks only.
3. A maintainer can dispatch the Windows workflow on a matching tag after manual approval. Enter the full tested SHA-256. A different build requires a new manual test. The workflow checks repository identity, branch ancestry, metadata and files, and only creates a new release. Never replace published assets.

[Releases](https://github.com/hector-geek/HecLoop/releases) have two uploaded files, `HecLoop.exe` and `SHA256.txt`. Compare `Get-FileHash .\HecLoop.exe -Algorithm SHA256` with the checksum before running. The checksum detects changes but cannot authenticate the publisher.
