# Build and test

[English](BUILD.md) | [Русский](BUILD.ru.md)

## Windows x64

Install Rust via rustup, Python 3.11+, Visual Studio Build Tools with Desktop development with C++ and a Windows SDK. Use an x64 Developer PowerShell in the source root. The toolchain file selects Rust 1.93.1, rustfmt and Clippy. The Windows SDK supplies `rc.exe`. Only the build machine needs these tools.

```powershell
.\tools\build_windows.ps1
Get-FileHash .\dist\HecLoop.exe -Algorithm SHA256
```

The [script](../tools/build_windows.ps1) checks the sources and documentation, downloads the dependencies in `Cargo.lock`, checks formatting and lints, runs all targets serially, and builds `HecLoop` in Release mode for `x86_64-pc-windows-msvc` with the static CRT. It verifies PE metadata and generates `dist/SHA256.txt`. A source export can build locally without Git history. Publication requires a complete checkout.

## Linux

Run `bash tools/setup-linux.sh` for portable checks in a Git checkout. The optional [cross-build recipe](../tools/cross_build.py) uses Zig 0.13.0 on PATH for resources and runtime support, Rust LLD, and the x64 library directory from Debian mingw-w64-x86-64-dev 12.0.0-5. It uses the MSVC Rust target with MinGW-w64 startup and Windows system MSVCRT. A small ABI descriptor is compiled only in this mode.

```sh
rustup target add x86_64-pc-windows-msvc
cargo fetch --locked --target x86_64-pc-windows-msvc
python3 tools/cross_build.py /usr/x86_64-w64-mingw32/lib --runner /usr/lib/wine/wine64
```

Use an isolated graphical Wine prefix. Without `--runner` the script only builds and packages. Native and cross-build toolchains can produce different bytes. Test each new SHA-256 separately. See [release verification](RELEASES.md).

Refresh the [Rust dependency notices](../assets/LICENSE-Rust.md) when updating Cargo.lock. The build embeds the notices in the EXE.

## Build checks

The Windows workflow runs on branch pushes, pull requests and manual dispatch. There is no scheduled run. Gitleaks and cargo-audit 0.23.0 check Git history and Cargo.lock against the RustSec database in the build. To repeat the dependency check locally, run `cargo audit` with an up-to-date database. The [Windows replacement tests](../src/win/install/tests.rs) use a temporary directory, a separate registry key and short-lived child processes. No test key is trusted by the application.
