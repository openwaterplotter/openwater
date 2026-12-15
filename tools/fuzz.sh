#!/usr/bin/env bash
# Run a cargo-fuzz target in WSL (hard rule 5). Set up once with tools/setup-wsl-fuzz.sh.
#
#   bash tools/fuzz.sh                    # list targets
#   bash tools/fuzz.sh parse              # 60 s
#   bash tools/fuzz.sh parse 3600         # an hour
#   bash tools/fuzz.sh nmea0183 parse 60  # crate first, once
#                                                                   there are several
#
# Build output and the growing corpus live in the WSL filesystem (~/fuzz), which is
# much faster than /mnt/c. Crashes are saved to <crate>/fuzz/artifacts/<target>/ in the
# repo, so they show up on Windows; reproduce one with
#   cargo +nightly fuzz run <target> <crash file>
# and turn it into a normal unit test once fixed.
set -euo pipefail
# shellcheck source=/dev/null
source "$HOME/.cargo/env"

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
crate=nmea0183
if [[ -d "$repo/core/${1:-}/fuzz" ]]; then
    crate=$1
    shift
fi
cd "$repo/core/$crate"

if [[ $# -eq 0 ]]; then
    echo "Fuzz targets in $crate:"
    cargo +nightly fuzz list
    exit 0
fi
target=$1
seconds=${2:-60}

corpus="$HOME/fuzz/$crate/corpus/$target"
mkdir -p "$corpus"
export CARGO_TARGET_DIR="$HOME/fuzz/$crate/target"

# A sentence is short; a chart cell or a set of tide files isn't.
max_len=65536
[[ "$crate" == nmea0183 ]] && max_len=512
[[ "$crate" == ais ]] && max_len=2048  # a few lines of sentences
[[ "$crate" == n2k ]] && max_len=4096  # a few dozen gateway lines

# Seeds are read but never written; new interesting inputs go to the corpus.
cargo +nightly fuzz run "$target" "$corpus" "fuzz/seeds/$target" -- \
    -max_total_time="$seconds" -max_len="$max_len" -timeout=5 -print_final_stats=1
