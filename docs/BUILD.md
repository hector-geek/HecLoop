# Building from source

## Windows x64

Install Rust via rustup, Python 3.11+, Visual Studio Build Tools with Desktop development with C++ and a Windows SDK. Use an x64 Developer PowerShell in the source root. The toolchain file selects Rust 1.93.1, rustfmt and Clippy. The Windows SDK supplies `rc.exe`. The standalone EXE needs no installer, .NET runtime, or Visual C++ Redistributable.

```powershell
.\tools\build_windows.ps1
Get-FileHash .\dist\HecLoop.exe -Algorithm SHA256
```

The [script](../tools/build_windows.ps1) checks the source and documentation, fetches locked dependencies, runs rustfmt and Clippy, and tests all targets serially. It builds `dist/HecLoop.exe` for `x86_64-pc-windows-msvc` in release mode with a static CRT, verifies PE metadata, and writes `dist/SHA256.txt`.

A source export can build locally without Git history. Publication requires a complete checkout.

## Building for Windows on Linux

Run `bash tools/setup-linux.sh` in a Git checkout to check formatting and run portable regression tests. The script also enables the upstream pre-push hook. If you work on a fork, follow the [contributor instructions](CONTRIBUTING.md#external-contributors) instead. The optional [cross-build recipe](../tools/cross_build.py) uses Zig 0.13.0 on PATH for resources and runtime support, Rust LLD, and the x64 library directory from Debian mingw-w64-x86-64-dev 12.0.0-5. It uses the MSVC Rust target with MinGW-w64 startup and Windows system MSVCRT. A small ABI descriptor is compiled only in this mode.

```sh
rustup target add x86_64-pc-windows-msvc
cargo fetch --locked --target x86_64-pc-windows-msvc
python3 tools/cross_build.py /usr/x86_64-w64-mingw32/lib --runner /usr/lib/wine/wine64
```

Use an isolated graphical Wine prefix. Without `--runner` the script only builds and packages. The cross-build includes the Zig and MinGW license notices in the executable. The native Windows build omits those two notices, so its bytes differ. Test each new SHA-256 separately. See [release verification](RELEASES.md).

The screenshots in the [README](../README.md) were captured under Wine using the same sample profile. Rendering may differ slightly on Windows.

Refresh the [Rust dependency notices](../assets/LICENSE-Rust.md) when updating Cargo.lock. The build embeds the notices in the EXE.

## Build checks

The Windows workflow runs on branch pushes, pull requests and manual dispatch. There is no scheduled run. Gitleaks and cargo-audit 0.23.0 check Git history and Cargo.lock against the RustSec database in the build. To repeat the dependency check locally, run `cargo audit` with an up-to-date database. The [Windows replacement tests](../src/win/install/tests.rs) use a temporary directory, a separate registry key and short-lived child processes. No test key is trusted by the application.
