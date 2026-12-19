#!/usr/bin/env bash
# Set up the Rust toolchain and run portable checks from a TenKeyClicker checkout.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$HOME/.cargo/bin:$PATH"

if ! command -v rustup >/dev/null; then
    case "$(uname -sm)" in
        'Linux x86_64') host=x86_64-unknown-linux-gnu ;;
        'Linux aarch64') host=aarch64-unknown-linux-gnu ;;
        *) echo 'Install rustup for this host first.' >&2; exit 1 ;;
    esac
    tmp="$(mktemp -d)"
    trap 'rm -f "$tmp/rustup-init" "$tmp/rustup-init.sha256"; rmdir "$tmp"' EXIT
    (
        cd "$tmp"
        url="https://static.rust-lang.org/rustup/dist/$host/rustup-init"
        curl -fsS --retry 3 "$url" -o rustup-init
        curl -fsS --retry 3 "$url.sha256" -o rustup-init.sha256
        sha256sum --check rustup-init.sha256
        chmod +x rustup-init
        ./rustup-init -y --profile minimal --default-toolchain none
    )
fi

# rustup reads rust-toolchain.toml in the repository root.
rustup show active-toolchain
rustc --version
cargo --version
git config core.hooksPath .githooks
cargo fetch --locked --target x86_64-pc-windows-msvc
cargo fmt --all --check
cargo test --locked --offline --test regression
