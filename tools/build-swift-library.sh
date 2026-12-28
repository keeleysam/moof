#!/usr/bin/env bash
# Usage: tools/build-swift-library.sh [RUST_TARGET ...]
# Builds the static library that the Swift package links, for this machine or for the Rust targets named, into the artifact bundle that Package.swift reads. The bundle isn't in git.
# The bundle's index lists every library in it, so a bundle for all platforms is this machine's with the directories of other machines' copied in, and then the script run again with --index, which builds nothing.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
bundle="$root/bindings/swift/moof_c.artifactbundle"

# triple prints the Swift triple for a Rust target: Swift has names of its own for Apple's and Windows'.
triple() {
  case "$1" in
    aarch64-apple-darwin) echo arm64-apple-macosx ;;
    x86_64-apple-darwin) echo x86_64-apple-macosx ;;
    *-pc-windows-msvc) echo "${1/-pc-/-unknown-}" ;;
    *) echo "$1" ;;
  esac
}

if [ "${1:-}" != --index ]; then
  [ $# -gt 0 ] || set -- "$(cd "$root/rust" && rustc -vV | sed -n 's/^host: //p' | tr -d '\r')"
  # shellcheck source=remap-flags.sh
  . "$root/tools/remap-flags.sh"
  flags="$(caller_rustflags)$(remap_rustflags "$root")"
  # what Package.swift asks for, or the linker warns about the parts that a C compiler builds
  export MACOSX_DEPLOYMENT_TARGET=11.0
  for target in "$@"; do
    (cd "$root/rust" && CARGO_ENCODED_RUSTFLAGS="$flags" cargo build -q --locked --release -p moof-ffi-c --target "$target")
    lib=libmoof_c.a
    case "$target" in *-windows-msvc) lib=moof_c.lib ;; esac
    mkdir -p "$bundle/$target"
    cp "${CARGO_TARGET_DIR:-$root/rust/target}/$target/release/$lib" "$bundle/$target/"
  done
fi

mkdir -p "$bundle/include"
cp "$root"/{LICENSE,THIRD-PARTY-NOTICES.txt} "$bundle/"
cp "$root/rust/ffi-c/include/moof.h" "$bundle/include/"
# The number that Library.swift asks for, so that the package can tell a library from before an update. Raise both when the Swift code needs something new of the library, or an older one gives other answers.
printf '\n#define MOOF_SWIFT_LIBRARY 3\n' >> "$bundle/include/moof.h"
printf 'module moof_c {\n  header "moof.h"\n  export *\n}\n' > "$bundle/include/module.modulemap"

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/rust/ffi-c/Cargo.toml" | head -1)"
{
  printf '{\n  "schemaVersion": "1.0",\n  "artifacts": {\n    "moof_c": {\n      "type": "staticLibrary",\n      "version": "%s",\n      "variants": [' "$version"
  separator=""
  for path in "$bundle"/*/*moof_c.*; do
    target="$(basename "$(dirname "$path")")"
    printf '%s\n        {"path": "%s", "supportedTriples": ["%s"], "staticLibraryMetadata": {"headerPaths": ["include"], "moduleMapPath": "include/module.modulemap"}}' "$separator" "$target/$(basename "$path")" "$(triple "$target")"
    separator=,
  done
  printf '\n      ]\n    }\n  }\n}\n'
} > "$bundle/info.json"
