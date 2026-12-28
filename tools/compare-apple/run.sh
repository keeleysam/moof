#!/usr/bin/env bash
# Asks NSPredicate on this Mac and this library the same questions, and prints where they differ: the questions of the fixtures, or with --random N that many predicates made up from a seed, or with --patterns N that many patterns for MATCHES, or with --built N that many predicates made with NSPredicate's constructors, or with --expressions N the values of that many expressions, or with --texts N only the texts of that many predicates of every kind, or with --sets N that many predicates and expressions with sets. With --regex N it asks NSRegularExpression that many questions, and with --strings N compare:options:. With --record it asks the questions of spec/foundation/regular-expressions.ndjson and spec/foundation/string-comparisons.ndjson, and writes this Mac's answers there. Fails on a difference that isn't listed. With --timing it measures how long both take instead, and doesn't fail because of what it finds.
set -euo pipefail

usage() {
  echo "usage: $0 [--random N | --patterns N | --built N | --expressions N | --texts N | --sets N | --regex N | --strings N | --record | --timing] [--seed S] [--release R]" >&2
  exit 2
}

root="$(cd "$(dirname "$0")/../.." && pwd)"
made=() foundation=() seed=1 release=() timing=()
while [ $# -gt 0 ]; do
  if [ "$1" = --timing ]; then
    timing=(timing)
    shift
    continue
  fi
  if [ "$1" = --record ]; then
    foundation=(record)
    shift
    continue
  fi
  [ $# -ge 2 ] || usage
  case "$1" in
    --random | --patterns | --built | --expressions | --texts | --sets) made=("$1" "$2") ;;
    --regex | --strings) foundation=("$1" "$2") ;;
    --seed) seed="$2" ;;
    --release) release=("$2") ;;
    *) usage ;;
  esac
  shift 2
done
[ ${#timing[@]} = 0 ] || [ ${#made[@]} = 0 ] || usage

out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT
cd "$root/rust"
cargo build -q --release -p moof-ffi-c -p spec-tool
compile() {
  clang -fobjc-arc -O1 -Wall -Wextra -Werror -Wno-unused-parameter -Iffi-c/include "$root/tools/compare-apple/$1.m" target/release/libmoof_c.a -framework Foundation -o "$out/$1"
}
if [ "${foundation[*]:-}" = record ]; then
  compile foundation
  for file in regex:regular-expressions strings:string-comparisons; do
    target/release/spec-tool foundation --recorded "${file%:*}" > "$out/questions.ndjson"
    "$out/foundation" "$out/questions.ndjson" record > "$root/spec/foundation/${file#*:}.ndjson"
  done
  exit
fi
if [ ${#foundation[@]} != 0 ]; then
  target/release/spec-tool foundation "${foundation[@]}" --seed "$seed" > "$out/questions.ndjson"
  compile foundation
  "$out/foundation" "$out/questions.ndjson"
  exit
fi
questions=(questions)
if [ ${#timing[@]} != 0 ]; then
  questions+=(--timing)
elif [ ${#made[@]} != 0 ]; then
  questions+=("${made[@]}" --seed "$seed")
fi
target/release/spec-tool "${questions[@]}" > "$out/questions.ndjson"
compile compare
"$out/compare" "$out/questions.ndjson" ${timing[@]+"${timing[@]}"} ${release[@]+"${release[@]}"}
