# Security

[English](SECURITY.md) · [Русский](SECURITY.ru.md)

## Reporting a vulnerability

Use **Report a vulnerability** under [Security](https://github.com/hector-geek/HecLoop/security) when available. Include the HecLoop version, Windows version, expected behavior and steps to reproduce with sample data. If the button is missing, ask for a private channel in an issue without describing the vulnerability.

Do not post personal information, keys, registry exports or profiles. Review screenshots for private information before sharing them.

## Supported releases and updates

Use the [latest Stable release](https://github.com/hector-geek/HecLoop/releases/latest). Earlier builds remain available for reference. See [release verification](docs/RELEASES.md) for the first download.

The updater verifies the Ed25519 signature of the manifest and checks the downloaded EXE against its SHA-256. This signature covers the update manifest. Windows publisher verification uses a separate Authenticode signature.

## Local data

HecLoop stores settings and profiles in the current user's Windows registry. Exported profiles can contain process names and key assignments. Update checks contact GitHub. Automatic updates are off by default. See [updates and migration](docs/UPDATES.md).

Dependency policy is alert-only. Enable the dependency graph and Dependabot alerts in repository settings. Keep automated security fixes, version update pull requests and auto-merge disabled. Build-time RustSec and Gitleaks checks run independently of the application's opt-in update timer.
