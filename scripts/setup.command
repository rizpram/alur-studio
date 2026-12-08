#!/bin/bash
# Alur Studio developer setup for macOS (Apple Silicon). UNVERIFIED: not yet run on a Mac.
set -euo pipefail
cd "$(dirname "$0")/.."
echo "Alur Studio setup — $(uname -sm), $(sw_vers -productVersion 2>/dev/null || echo '?')"
need() { command -v "$1" >/dev/null 2>&1 || { echo "Missing: $1. $2"; exit 1; }; }
need brew "Install Homebrew from https://brew.sh"
command -v rustup >/dev/null || { echo "Missing rustup: https://rustup.rs"; exit 1; }
FREE_GB=$(df -g . | awk 'NR==2{print $4}')
[ "$FREE_GB" -ge 10 ] || { echo "Need >=10 GB free, have ${FREE_GB} GB"; exit 1; }
for p in ffmpeg pkg-config; do brew list "$p" >/dev/null 2>&1 || brew install "$p"; done
rustup show active-toolchain
cargo build --release --locked
echo "Done. Next: cargo test -p alur-core && cargo run --release -p alur-spike -- run --skip-mlt"
