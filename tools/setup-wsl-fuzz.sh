#!/usr/bin/env bash
# Sets up WSL2 Debian for fuzzing the Rust parsers with cargo-fuzz (hard rule 5,
# FR-DAT-009). See docs/setup/windows-dev-setup.md, step 7b. Safe to re-run.
#
# Run inside Debian:  bash tools/setup-wsl-fuzz.sh
# Then fuzz with:     bash tools/fuzz.sh <target> [seconds]
#
# Why WSL: libFuzzer and its sanitizers work best on Linux. Why nightly: cargo-fuzz
# builds with `-Zsanitizer=address`, which only the nightly compiler accepts. Nightly
# is only used for fuzzing; normal builds stay on stable.
#
# Licences (NFR-MNT-006): cargo-fuzz and libfuzzer-sys are MIT/Apache-2.0, libFuzzer
# itself Apache-2.0 with LLVM exception. Dev tools only, never shipped.
set -euo pipefail

if ! command -v cc >/dev/null 2>&1; then
    echo "== Installing a C compiler (libFuzzer is built from C++ source) =="
    sudo apt-get update
    sudo apt-get install -y build-essential
fi

if [[ ! -x "$HOME/.cargo/bin/rustup" ]]; then
    echo "Rust is missing: run tools/setup-wsl-cross.sh first." >&2
    exit 1
fi
# shellcheck source=/dev/null
source "$HOME/.cargo/env"

echo "== Nightly Rust (for fuzzing only) =="
rustup toolchain install nightly --profile minimal

echo "== cargo-fuzz =="
cargo install cargo-fuzz --locked

echo
echo "Done:"
rustc +nightly --version
cargo fuzz --version
