# Sourced by the builds whose output is published: tools/build-wasm-raw.sh, bindings/js/build.sh and tools/python-wheel.sh. Panic and location strings embed absolute paths, which are remapped, so that nothing published has the builder's directories and the paths don't change its size. Both functions print flags as CARGO_ENCODED_RUSTFLAGS has them, separated by the unit separator, since a path may hold a space, where cargo splits RUSTFLAGS.

# remap_rustflags <repo root> prints the flags that remap.
remap_rustflags() {
  local root="$1" sysroot
  sysroot="$(cd "$root/rust" && rustc --print sysroot)" || return 1
  printf '%s\x1f%s\x1f%s\x1f%s' "--remap-path-prefix=$root=/nsp" "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo" "--remap-path-prefix=$sysroot=/rustc" "--remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup"
}

# caller_rustflags prints the flags in the caller's CARGO_ENCODED_RUSTFLAGS, or else in RUSTFLAGS, each followed by the separator, to go before others. It is for a command substitution, since it changes IFS and globbing.
caller_rustflags() {
  if [ -n "${CARGO_ENCODED_RUSTFLAGS+set}" ]; then
    [ -z "$CARGO_ENCODED_RUSTFLAGS" ] || printf '%s\x1f' "$CARGO_ENCODED_RUSTFLAGS"
  else
    local flag
    set -f
    IFS=' '
    for flag in ${RUSTFLAGS:-}; do
      printf '%s\x1f' "$flag"
    done
  fi
}
