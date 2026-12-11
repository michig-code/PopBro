#!/usr/bin/env bash
# Cross-builds the PopBro Windows installer on Linux (cargo-xwin + NSIS).
# Prereqs: rustup target add x86_64-pc-windows-msvc, cargo install --locked cargo-xwin,
#          apt: nsis lld llvm clang; Node 20+. Output: dist-installer/PopBro-*-setup.exe
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target-win}"
export PATH="$HOME/.cargo/bin:$PATH"
command -v makensis >/dev/null || { echo "makensis missing (apt install nsis)"; exit 1; }
command -v cargo-xwin >/dev/null || { echo "cargo-xwin missing (cargo install --locked cargo-xwin)"; exit 1; }
rustup target add x86_64-pc-windows-msvc
[ -d node_modules ] || npm ci
npx tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc --bundles nsis
mkdir -p dist-installer
cp "$CARGO_TARGET_DIR"/x86_64-pc-windows-msvc/release/bundle/nsis/*-setup.exe dist-installer/
ls -la dist-installer
sha256sum dist-installer/*-setup.exe
