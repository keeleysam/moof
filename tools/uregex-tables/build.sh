#!/usr/bin/env bash
# Writes rust/core/src/uregex/tables.rs and rust/uregex/tests/data/properties.tsv from ICU 78, and on a Mac whose own ICU is 78 as well, which macOS 27 has, rust/core/src/uregex/apple.rs from that. With --check it writes elsewhere and compares with the committed files, and where ICU 78 isn't installed it says so and succeeds. ICU78_PREFIX names the directory ICU 78 is installed in.
set -euo pipefail

check=0
case "${1:-}" in
  "") ;;
  --check) check=1 ;;
  *) echo "usage: $0 [--check]" >&2; exit 2 ;;
esac

here="$(cd "$(dirname "$0")" && pwd)"
rust="$here/../../rust"
icu="${ICU78_PREFIX:-/opt/homebrew/opt/icu4c@78}"

if ! grep -qs 'define U_ICU_VERSION_MAJOR_NUM 78$' "$icu/include/unicode/uvernum.h"; then
  if [ "$check" = 1 ]; then
    echo "SKIP uregex tables: ICU 78 not found in $icu (set ICU78_PREFIX)"
    exit 0
  fi
  echo "ICU 78 not found in $icu (set ICU78_PREFIX)" >&2
  exit 1
fi

out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT

# The static libraries where there are any, so that no other version of ICU is loaded at run time.
libraries=()
for name in icui18n icuuc icudata; do
  if [ -f "$icu/lib/lib$name.a" ]; then
    libraries+=("$icu/lib/lib$name.a")
  else
    libraries+=("-L$icu/lib" "-Wl,-rpath,$icu/lib" "-l$name")
  fi
done
cxx=-lstdc++
[ "$(uname)" = Darwin ] && cxx=-lc++

"${CC:-cc}" -std=c11 -O2 -Wall -Wextra -Werror -I"$icu/include" "$here/tables.c" "${libraries[@]}" "$cxx" -lm -lpthread -o "$out/tables"
"$out/tables" "$out/tables.rs" "$out/properties.tsv"

# The ICU of macOS has no headers, and its functions have no version in their names.
pairs=("tables.rs core/src/uregex/tables.rs" "properties.tsv uregex/tests/data/properties.tsv")
if [ "$(uname)" = Darwin ]; then
  "${CC:-cc}" -std=c11 -O2 -Wall -Wextra -Werror -DU_DISABLE_RENAMING=1 -I"$icu/include" "$here/tables.c" -licucore -o "$out/apple"
  code=0
  "$out/apple" --apple "$out/apple.rs" || code=$?
  case "$code" in
    0) pairs+=("apple.rs core/src/uregex/apple.rs") ;;
    3) echo "SKIP Apple's characters" ;;
    *) exit "$code" ;;
  esac
fi

if [ "$check" = 0 ]; then
  for pair in "${pairs[@]}"; do
    read -r new committed <<<"$pair"
    cp "$out/$new" "$rust/$committed"
  done
  exit 0
fi
status=0
for pair in "${pairs[@]}"; do
  read -r new committed <<<"$pair"
  if ! cmp -s "$out/$new" "$rust/$committed"; then
    echo "rust/$committed is not what tools/uregex-tables/build.sh writes" >&2
    status=1
  fi
done
exit $status
