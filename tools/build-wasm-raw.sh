#!/usr/bin/env bash
# Usage: tools/build-wasm-raw.sh [--check | --sizes]
# Builds the raw WebAssembly module and translates it to Go with wasm2go for the Go packages. --check changes nothing, and fails if the committed Go code isn't what a fresh build gives. The build is reproducible: absolute paths that panic and location strings would embed are remapped, and tools/rustc-fixed-host.sh hides the host triple from cargo's symbol hashes, so any host produces the same bytes. --sizes changes nothing and lists the largest functions: the size of each in bytes, its number, which is the N of fnN in the Go code, and its Rust name.
set -euo pipefail

mode="${1:-}"
case "$mode" in
  "" | --check | --sizes) ;;
  *) echo "usage: $0 [--check | --sizes]" >&2; exit 2 ;;
esac

root="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=remap-flags.sh
. "$root/tools/remap-flags.sh"
# The caller's own flags are left out, since the output has to be the same everywhere.
flags="$(remap_rustflags "$root")"

cd "$root/rust"
if [ "$mode" = --sizes ]; then
  map="$(mktemp)"
  trap 'rm -f "$map"' EXIT
  export NSP_LINK_MAP="$map"
  # one that is built already isn't linked again
  cargo clean -q -p moof-wasm-raw --profile wasm --target wasm32-unknown-unknown
fi
# Cargo can't run a script as the wrapper on Windows, so what is built there works and isn't identical.
case "$(uname)" in
  MINGW* | MSYS* | CYGWIN*) [ "$mode" != --check ] || { echo "the module can't be compared on Windows" >&2; exit 1; } ;;
  *) export RUSTC_WRAPPER="$root/tools/rustc-fixed-host.sh" ;;
esac
CARGO_ENCODED_RUSTFLAGS="$flags" \
  cargo build --locked -p moof-wasm-raw --profile wasm --target wasm32-unknown-unknown
wasm="target/wasm32-unknown-unknown/wasm/moof_wasm_raw.wasm"

if [ "$mode" = --sizes ]; then
  # Each function has a line for its object file, which has a colon, and one for its symbol: address, offset, size and name.
  number=0
  sed -n '/ CODE$/,/ DATA$/p' "$map" | grep -v ':' | while read -r _ _ size name; do
    case "$name" in CODE | DATA) continue ;; esac
    echo "$((16#$size)) $number ${name%17h????????????????E}"
    number=$((number + 1))
  done | sort -rn | sed -n 1,40p
  exit 0
fi

wasm="$root/rust/$wasm"

# The version of wasm2go is in tools/go.mod.
committed="$root/internal/core/module/module.go"
out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT
(cd "$root/tools" && go tool wasm2go -pkg module -interrupt -unsafe -o "$out/translated.go" "$wasm")
# wasm2go only has one memory limit for every instance, and a pool has its own, so the instance gets a field for it.
awk '
  NR == 1 { print; print "// It is the Rust library, compiled to WebAssembly and translated to Go by tools/build-wasm-raw.sh. CI checks that it is what the code in rust/ gives."; next }
  /^type wasmMemory struct \{$/ { print; print "\t// MaxPages is the most memory that the instance may have, in pages of 64 KiB."; print "\tMaxPages int64"; fields++; next }
  /memory_grow\(&m\.memory, .*, maxMem\)/ && !/min\(/ { sub(/, maxMem\)/, ", m.MaxPages)"); grows++ }
  { print }
  END { if (fields != 1 || grows != 1) { print "FAIL: wasm2go writes " fields + 0 " memories and " grows + 0 " calls that grow one, not 1 and 1" > "/dev/stderr"; exit 1 } }
' "$out/translated.go" >"$out/module.go"

if [ "$mode" = --check ]; then
  cmp "$out/module.go" "$committed" || { echo "FAIL: internal/core/module/module.go isn't what the Rust code gives; run tools/build-wasm-raw.sh" >&2; exit 1; }
  echo "internal/core/module/module.go is what the Rust code gives"
  exit 0
fi
cmp -s "$out/module.go" "$committed" || { cp "$out/module.go" "$committed"; chmod 644 "$committed"; }
