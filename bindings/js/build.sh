#!/usr/bin/env bash
# Builds the wasm module and generates the Node glue into bindings/js/pkg/ (gitignored).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
# shellcheck source=../../tools/remap-flags.sh
. "$root/tools/remap-flags.sh"
flags="$(caller_rustflags)$(remap_rustflags "$root")"

cd "$root/rust"
CARGO_ENCODED_RUSTFLAGS="$flags" \
  cargo build -p moof-wasm-js --profile wasm --target wasm32-unknown-unknown
# --target bundler writes the glue as an ES module (pkg/*_bg.js) that is handed its instance through __wbg_set_wasm and never loads the wasm itself, so foundation.mjs can instantiate the module and replace an instance that trapped. pkg/*.js, which would import the .wasm directly, is not used.
rm -rf "$here/pkg"
wasm-bindgen --target bundler --out-dir "$here/pkg" target/wasm32-unknown-unknown/wasm/moof_wasm_js.wasm
