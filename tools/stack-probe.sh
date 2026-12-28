#!/usr/bin/env bash
# Reports the smallest thread stack, in KB, on which the deepest accepted predicates parse, evaluate, print, rebind, are written as predicateFormat has them, are taken apart and put together, and go through call_json in an optimized build on this platform. It runs each release-only stack test in its own process at growing sizes, since an overflow aborts the process. It never fails; it only reports.
set -uo pipefail
cd "$(dirname "$0")/../rust"
cargo test -q --release --test spec_parse --test spec_eval --test canonical --test rebinding --test json_call --test view --test expression --test apple_text --no-run 2>/dev/null
for t in spec_parse:deepest_fits_1_mb spec_eval:deepest_evaluates_1_mb canonical:deepest_prints_1_mb rebinding:deepest_rebinds_1_mb json_call:deepest_calls_1_mb view:deepest_views_1_mb expression:deepest_expressions_1_mb apple_text:deepest_texts_1_mb; do
  found=""
  for kb in 256 320 384 448 512 576 640 704 768 832 896 960 1024 1280 1536 2048 4096; do
    if NSP_STACK_KB=$kb cargo test -q --release --test "${t%%:*}" "${t#*:}" >/dev/null 2>&1; then found=$kb; break; fi
  done
  echo "${t#*:}: ${found:-more than 4096} KB"
done
