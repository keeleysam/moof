#!/usr/bin/env bash
# Usage: tools/uregex-compare/run.sh [COUNT] [SEED]
# Asks ICU 78 and uregex the same random questions (100,000 unless COUNT says otherwise) and fails on a difference. Four processes share the work, each with a seed of its own. ICU78_PREFIX says where ICU 78 is installed. Without it, this is skipped.
set -euo pipefail

count="${1:-100000}"
seed="${2:-1}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
prefix="${ICU78_PREFIX:-/opt/homebrew/opt/icu4c@78}"
if [ ! -e "$prefix/include/unicode/uregex.h" ]; then
  echo "SKIP uregex-compare: no ICU 78 at $prefix"
  exit 0
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
"${CC:-cc}" -O2 -I"$prefix/include" "$root/tools/uregex-compare/icu.c" -L"$prefix/lib" -Wl,-rpath,"$prefix/lib" -licui18n -licuuc -licudata -o "$work/icu"
cargo build -q --release --manifest-path "$root/rust/Cargo.toml" -p uregex --example compare
pids=()
for part in 1 2 3 4; do
  "$root/rust/target/release/examples/compare" "$work/icu" $((count / 4)) $((seed * 4 + part)) > "$work/$part.txt" &
  pids+=($!)
done
failed=0
for pid in "${pids[@]}"; do wait "$pid" || failed=1; done
cat "$work"/?.txt
exit "$failed"
