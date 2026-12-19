# Build and test

[English](BUILD.md) | [Русский](BUILD.ru.md)

## Windows x64

Install the Rust toolchain selected by `rust-toolchain.toml`, the `x86_64-pc-windows-msvc` target, Python 3.11 or newer for repository checks, Visual Studio Build Tools with **Desktop development with C++**, and the Windows SDK. The resource compiler `rc.exe` must be available on `PATH`. Run the commands below from an x64 Developer PowerShell in the repository root. Python is not needed to run the application.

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

The standalone executable is written to `target\x86_64-pc-windows-msvc\release\TenKeyClicker.exe`. `.cargo/config.toml` enables static CRT linking.

## Linux checks

Linux can run formatting, documentation checks, and the platform-independent regression suite. Run `bash tools/setup-linux.sh` to install the pinned Rust toolchain when needed, fetch locked dependencies, and run those checks. Building the Windows executable requires the Windows MSVC SDK and libraries; the supported release build runs on a Windows GitHub Actions runner.

## Pre-push checks

After cloning, enable the repository hook once so the public file audit and documentation checks run before every push:

```powershell
git config core.hooksPath .githooks
```

## Stable releases

GitHub Actions verifies documentation and version metadata, runs tests, builds the Windows x64 executable, and checks its PE architecture and SHA-256. A release is published only when the workflow succeeds for a matching `vMAJOR.MINOR.PATCH` tag on `main`. The release contains `TenKeyClicker.exe` and `SHA256.txt`. See the [release policy](RELEASES.md).
