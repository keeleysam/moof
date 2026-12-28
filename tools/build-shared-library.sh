#!/usr/bin/env bash
# Usage: tools/build-shared-library.sh DIR [RUST_TARGET ...]
# Builds the shared library that the Java, Ruby and PHP packages call, for this machine or for the Rust targets named, into a directory for each platform in DIR. Java's is bindings/java/native and PHP's is bindings/php/native, which aren't in git. The jar takes everything that is there, so a jar for all platforms is one that is built with the directories of other machines' copied in.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"

mkdir -p "${1:?usage: tools/build-shared-library.sh DIR [RUST_TARGET ...]}"
out="$(cd "$1" && pwd)"
shift
[ $# -gt 0 ] || set -- "$(cd "$root/rust" && rustc -vV | sed -n 's/^host: //p' | tr -d '\r')"
# shellcheck source=remap-flags.sh
. "$root/tools/remap-flags.sh"
flags="$(caller_rustflags)$(remap_rustflags "$root")"
export MACOSX_DEPLOYMENT_TARGET=11.0

for target in "$@"; do
  # the directory is named as Native.java and Native.php name the platform
  case "$target" in
    *-apple-darwin) system=macos lib=libmoof_c.dylib ;;
    *-windows-*) system=windows lib=moof_c.dll ;;
    *-linux-gnu*) system=linux lib=libmoof_c.so ;;
    *) echo "$0: no name for the library of $target" >&2; exit 2 ;;
  esac
  (cd "$root/rust" && CARGO_ENCODED_RUSTFLAGS="$flags" cargo rustc -q --locked --release -p moof-ffi-c --crate-type cdylib --target "$target" -- -C strip=symbols)
  directory="$out/$system-${target%%-*}"
  mkdir -p "$directory"
  # A program that has the old library loaded keeps it: the new one is another file, put in its place.
  cp "${CARGO_TARGET_DIR:-$root/rust/target}/$target/release/$lib" "$directory/$lib.new"
  mv -f "$directory/$lib.new" "$directory/$lib"
done
