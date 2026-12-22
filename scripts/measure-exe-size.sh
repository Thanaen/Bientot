#!/usr/bin/env bash
# Builds the release executable the way CI does, on Linux or macOS, then prints its stripped
# size, its largest sections (on Linux) and the crates that weigh most in it
# (docs/perf/exe-size.md).
#
# A lever is tried through Cargo's environment, which also reaches cargo-bloat:
#   CARGO_PROFILE_RELEASE_OPT_LEVEL=z scripts/measure-exe-size.sh
#   RUSTFLAGS="-C link-arg=-Wl,--icf=all" scripts/measure-exe-size.sh
# Needs cargo-bloat (`cargo install cargo-bloat`), and binutils on Linux or the Xcode command line
# tools on macOS.
set -euo pipefail

cd "$(dirname "$0")/.."
out=${OUT:-target/exe-size}
mkdir -p "$out"

# cargo-bloat reads the symbols, so the build keeps them and `strip` removes them afterwards, as
# `strip = true` does for the shipped executable.
CARGO_PROFILE_RELEASE_STRIP=false cargo bloat --release --locked -p bientot-app --bin bientot \
  --features release --crates -n 30 > "$out/crates.txt"
if [ "$(uname)" = Darwin ]; then
  # Apple's strip removes every symbol it can from an executable by default, and its stat has no -c.
  strip -o "$out/bientot" target/release/bientot
  printf 'Stripped executable: %s bytes\n\n' "$(stat -f %z "$out/bientot")"
else
  strip --strip-all -o "$out/bientot" target/release/bientot
  printf 'Stripped executable: %s bytes\n\n' "$(stat -c %s "$out/bientot")"
  printf 'Largest sections (bytes):\n'
  size -A "$out/bientot" | awk '$1 ~ /^\./ { printf "%-20s %10d\n", $1, $2 }' | sort -k2 -nr | head -8
  printf '\n'
fi
cat "$out/crates.txt"
