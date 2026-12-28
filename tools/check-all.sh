#!/usr/bin/env bash
# Runs each language section whose toolchain is present. With --require-all a skipped section is a failure. With --parallel they all run at the same time, and what one prints is shown only if it fails.
set -euo pipefail

require_all=0
only=""
parallel=0
while [ $# -gt 0 ]; do
  case "$1" in
    --require-all) require_all=1; shift ;;
    --parallel) parallel=1; shift ;;
    --only) only="${2:?--only needs a section name}"; shift 2 ;;
    *) echo "usage: $0 [--require-all] [--parallel | --only rust|rust-release|uregex|c|apple|swift|js|go|java|python|ruby|perl|php|core.wasm]" >&2; exit 2 ;;
  esac
done

root="$(cd "$(dirname "$0")/.." && pwd)"
skipped=0

# at_once <program> <options>... runs the program with each of the options at the same time, shows what each run printed in their order, and fails if one of them did.
at_once() {
  local program="$1" logs pids=() failed=0 i options
  shift
  logs="$(mktemp -d)"
  for options in "$@"; do
    # shellcheck disable=SC2086 # the options are words
    "$program" $options >"$logs/${#pids[@]}" 2>&1 &
    pids+=($!)
  done
  for i in "${!pids[@]}"; do
    wait "${pids[$i]}" || failed=1
    cat "$logs/$i"
  done
  rm -rf "$logs"
  return "$failed"
}

# section <name> runs one section, and prints how long it took, what it skipped, and everything if it failed.
section() {
  local log status=0 args=(--only "$1")
  [ "$require_all" = 0 ] || args+=(--require-all)
  log="$(mktemp)"
  SECONDS=0
  "$root/tools/check-all.sh" "${args[@]}" >"$log" 2>&1 || status=$?
  if [ "$status" = 0 ]; then
    echo "ok $1 ${SECONDS}s"
    grep '^SKIP ' "$log" || true
  else
    cat "$log"
    echo "FAIL $1 ${SECONDS}s"
  fi
  rm -f "$log"
  return "$status"
}

if [ "$parallel" = 1 ]; then
  [ -z "$only" ] || { echo "--parallel runs every section, so it can't be used with --only" >&2; exit 2; }
  sections=(rust rust-release c swift js go java python ruby perl php core.wasm)
  [ "$(uname)" != Darwin ] || sections+=(uregex apple)
  pids=()
  for name in "${sections[@]}"; do
    section "$name" &
    pids+=($!)
  done
  failed=0
  for pid in "${pids[@]}"; do
    wait "$pid" || failed=1
  done
  exit "$failed"
fi

# want <section> is true when no --only was given or it names this section.
want() {
  [ -z "$only" ] || [ "$only" = "$1" ]
}

skip() {
  echo "SKIP $1: $2 not found"
  skipped=1
}

# Rust
if ! want rust; then
  :
elif command -v cargo >/dev/null 2>&1; then
  echo "== rust"
  (
    cd "$root/rust"
    cargo fmt --check
    cargo clippy --workspace --all-targets -- -D warnings
    # what docs.rs shows of the crate
    RUSTDOCFLAGS="-D warnings" cargo doc -q -p moof --no-deps
    cargo test --workspace
    cargo run -q -p spec-tool -- fixtures --check
    cargo run -q -p spec-tool -- codes --check
    cargo run -q -p spec-tool -- types --check
    cargo run -q -p spec-tool -- notices --check
  )
else
  skip rust cargo
fi

# The tests that have more to say about an optimized build: the 1 MB stack tests (deepest_*_1_mb) only exist in one.
if ! want rust-release; then
  :
elif command -v cargo >/dev/null 2>&1; then
  echo "== rust-release"
  (
    cd "$root/rust"
    cargo test -q --release --test spec_parse --test spec_eval --test canonical --test rebinding --test json_call --test view --test built --test expression
  )
else
  skip rust-release cargo
fi

# The regular expressions and their tables, against ICU 78. The section rust has their tests, which don't need ICU, so elsewhere than on a Mac this is only for whoever has it.
icu="${ICU78_PREFIX:-/opt/homebrew/opt/icu4c@78}"
if ! want uregex; then
  :
elif [ ! -e "$icu/include/unicode/uregex.h" ]; then
  if [ "$(uname)" = Darwin ] || [ "$only" = uregex ]; then
    skip uregex "ICU 78 (icu4c@78 of Homebrew, or ICU78_PREFIX)"
  else
    echo "no ICU 78 here, so the regular expressions aren't compared with it"
  fi
elif command -v cargo >/dev/null 2>&1 && command -v cc >/dev/null 2>&1; then
  echo "== uregex"
  "$root/tools/uregex-tables/build.sh" --check
  "$root/tools/uregex-compare/run.sh" 200000
else
  skip uregex "cargo or cc"
fi

# C: the header and the static library, from C and from C++.
if ! want c; then
  :
elif command -v cargo >/dev/null 2>&1 && command -v cc >/dev/null 2>&1 && command -v c++ >/dev/null 2>&1; then
  echo "== c"
  (
    out="$(mktemp -d)"
    trap 'rm -rf "$out"' EXIT
    cd "$root/rust"
    cargo build -q --release -p moof-ffi-c
    flags=(-Wall -Wextra -Werror -pedantic -Iffi-c/include)
    libs=(target/release/libmoof_c.a)
    [ "$(uname)" = Darwin ] || libs+=(-lpthread -ldl -lm)
    cc -std=c99 "${flags[@]}" ffi-c/tests/c_test.c "${libs[@]}" -o "$out/c"
    c++ "${flags[@]}" -x c++ ffi-c/tests/c_test.c -x none "${libs[@]}" -o "$out/cpp"
    "$out/c"
    "$out/cpp"
  )
else
  skip c "cargo, cc or c++"
fi

# Apple: the same questions for NSPredicate on this Mac and for the library, those of the fixtures, 20,000 random predicates, 20,000 made from their parts, 20,000 with sets and 10,000 random patterns. There is nothing to ask on another system, so there it isn't a skipped section.
if ! want apple; then
  :
elif [ "$(uname)" != Darwin ]; then
  echo "== apple: only on a Mac"
elif command -v cargo >/dev/null 2>&1 && command -v clang >/dev/null 2>&1; then
  echo "== apple"
  # built once here, rather than waited for by all of them
  (cd "$root/rust" && cargo build -q --release -p moof-ffi-c -p spec-tool)
  at_once "$root/tools/compare-apple/run.sh" "" "--random 20000" "--built 20000" "--expressions 20000" "--texts 20000" "--sets 20000" "--patterns 10000" "--regex 20000" "--strings 100000"
else
  skip apple "cargo or clang"
fi

# Swift, with the static library built for this machine, or with the bundle that is there already if SWIFT_LIBRARY=present. The tests ask NSPredicate the same on a Mac as this library elsewhere.
# On a Mac with only the command line tools, SwiftPM 6.4 forgets the directory of the testing macros in about half of its builds, so it is named here.
# SWIFT_DEVELOPER_DIR names an Xcode for this section alone, where the one in use has a Swift older than the 6.2 that the package needs.
if ! want swift; then
  :
elif command -v swift >/dev/null 2>&1 && { [ "${SWIFT_LIBRARY:-}" = present ] || command -v cargo >/dev/null 2>&1; }; then
  echo "== swift"
  (
    cd "$root"
    [ -z "${SWIFT_DEVELOPER_DIR:-}" ] || export DEVELOPER_DIR="$SWIFT_DEVELOPER_DIR"
    [ "${SWIFT_LIBRARY:-}" = present ] || tools/build-swift-library.sh
    flags=()
    macros="$(xcode-select -p 2>/dev/null || true)/usr/lib/swift/host/plugins/testing"
    [ ! -d "$macros" ] || flags=(-Xswiftc -plugin-path -Xswiftc "$macros")
    swift test ${flags[@]+"${flags[@]}"}
    # A program written for a Mac, which has to compile as it is and print the same everywhere. The names of Apple's classes depend on how the compiler looks them up, so it is built the way a program is, as a package of its own.
    printed="$(swift run ${flags[@]+"${flags[@]}"} --package-path bindings/swift/Sample --scratch-path .build/sample)"
    diff <(tr -d '\r' < bindings/swift/Sample/expected.txt) <(tr -d '\r' <<<"$printed")
    # The optimizer sees what a debug build doesn't, and can fail on it. The program builds the package too, and on Linux and Windows the drop-in is in it.
    swift build -c release
    swift build -c release --package-path bindings/swift/Sample --scratch-path .build/sample
  )
else
  skip swift "swift or cargo"
fi

# JS (wasm-bindgen)
if ! want js; then
  :
elif command -v node >/dev/null 2>&1 && command -v cargo >/dev/null 2>&1 && command -v wasm-bindgen >/dev/null 2>&1; then
  echo "== js"
  # The package has no dependencies to bring a tsc, so it is one on PATH, or the one TSC names.
  tsc="${TSC:-tsc}"
  types=1
  command -v "$tsc" >/dev/null 2>&1 || types=0
  (
    cd "$root"
    bindings/js/build.sh
    tools/size-budget.sh js
    node --test 'bindings/js/test/*.test.mjs'
    node --check tools/bench/bench.mjs
    if [ "$types" = 1 ]; then
      "$tsc" -p bindings/js/test
      "$tsc" -p bindings/js/test --module esnext --moduleResolution bundler
    fi
  )
  [ "$types" = 1 ] || skip "js types" "$tsc"
else
  skip js "node, cargo or wasm-bindgen"
fi

# Go, which has the library as Go code that is made from core.wasm. The section core.wasm checks that it is up to date.
# The tests that share an engine between goroutines run again under the race detector, for about 10 seconds. The detector needs cgo and a C compiler, except on macOS, and is skipped with a note where there is none.
if ! want go; then
  :
elif command -v go >/dev/null 2>&1; then
  echo "== go"
  # CC is a command line, which the go command splits at spaces, keeping a quoted field whole. The compiler is its first field.
  cc="$(go env CC)"
  case "$cc" in
    \"*) cc="${cc#\"}"; cc="${cc%%\"*}" ;;
    \'*) cc="${cc#\'}"; cc="${cc%%\'*}" ;;
    *) cc="${cc%% *}" ;;
  esac
  cgo=1
  command -v "$cc" >/dev/null 2>&1 || cgo=0
  race=1
  [ "$cgo" = 1 ] || [ "$(go env GOOS)" = darwin ] || race=0
  (
    cd "$root"
    test -z "$(gofmt -l foundation installerjs internal/core/*.go)"
    go vet ./foundation ./installerjs ./internal/core
    # It is generated, and has code that is never reached.
    go vet -unreachable=false ./internal/core/module
    CGO_ENABLED=0 go test -count=1 ./...
    if [ "$race" = 1 ]; then
      CGO_ENABLED="$cgo" go test -race -count=1 -run 'Concurrent|Close|Disturb|HoldUp' ./...
    fi
  )
  [ "$race" = 1 ] || skip "go -race" "a C compiler"
else
  skip go go
fi

# Java, with the shared library built here. Maven needs a JDK 25 or newer.
if ! want java; then
  :
elif command -v mvn >/dev/null 2>&1 && command -v java >/dev/null 2>&1 && command -v cargo >/dev/null 2>&1; then
  echo "== java"
  (
    "$root/tools/build-shared-library.sh" "$root/bindings/java/native"
    cd "$root/bindings/java"
    mvn -B -q -ntp test
  )
else
  skip java "mvn, java or cargo"
fi

# Python (UniFFI wheel built with maturin). 0.32 of uniffi-bindgen is not on PyPI, so maturin gets one built from the ffi-python crate. Needs uv, which fetches maturin (and a Python if there is none).
# Built optimized like the published wheels: an unoptimized build overflows the 1 MB Windows main thread on the deepest predicates.
if ! want python; then
  :
elif command -v uv >/dev/null 2>&1 && command -v cargo >/dev/null 2>&1; then
  echo "== python"
  (
    venv="$(mktemp -d)"
    trap 'rm -rf "$venv"' EXIT
    cd "$root/rust"
    cargo build -q --manifest-path ffi-python/Cargo.toml --features cli --bin uniffi-bindgen
    cd "$root/bindings/python"
    uv venv -q "$venv/venv"
    PATH="$root/rust/target/debug:$PATH" VIRTUAL_ENV="$venv/venv" uvx maturin@1.17.1 develop -q --release
    py="$venv/venv/bin/python"
    [ -x "$py" ] || py="$venv/venv/Scripts/python.exe"
    "$py" -m unittest discover tests
    # only to see that it runs
    "$py" "$root/tools/bench/bench.py" "$root/tools/bench/cases.json" >/dev/null
  )
else
  skip python "uv and cargo"
fi

# Ruby, with the shared library built here, and on a Mac also with the Ruby 2.6 that comes with it.
if ! want ruby; then
  :
elif command -v ruby >/dev/null 2>&1 && command -v cargo >/dev/null 2>&1; then
  echo "== ruby"
  (
    "$root/tools/ruby-gem.sh" --library
    cd "$root/bindings/ruby"
    rubies=(ruby)
    [ "$(uname)" != Darwin ] || [ ! -x /usr/bin/ruby ] || [ "$(command -v ruby)" = /usr/bin/ruby ] || rubies+=(/usr/bin/ruby)
    for ruby in "${rubies[@]}"; do
      "$ruby" -v
      "$ruby" -w -Ilib -Itest test/all.rb
    done
  )
else
  skip ruby "ruby or cargo"
fi

# Perl, as a C extension that has the library in it. It needs the headers of a Perl that is 5.36 or newer, which the one of macOS isn't.
if ! want perl; then
  :
elif command -v perl >/dev/null 2>&1 && command -v cargo >/dev/null 2>&1 && perl -MConfig -e 'exit !($] >= 5.036 && -e "$Config{archlibexp}/CORE/perl.h")'; then
  echo "== perl"
  (
    cd "$root/bindings/perl"
    perl Makefile.PL
    make
    prove -b -j3 t
  )
else
  skip perl "perl 5.36 with its headers, or cargo"
fi

# PHP, with the shared library built here
if ! want php; then
  :
elif command -v php >/dev/null 2>&1 && command -v cargo >/dev/null 2>&1 && php -r 'exit(PHP_VERSION_ID >= 80200 && extension_loaded("ffi") && extension_loaded("mbstring") ? 0 : 1);'; then
  echo "== php"
  "$root/tools/build-shared-library.sh" "$root/bindings/php/native"
  # Xdebug ends a script at 512 levels of calls, which is before the library finds an array that is in itself.
  XDEBUG_MODE=off php "$root/bindings/php/tests/run.php"
else
  skip php "php 8.2 with FFI and mbstring, or cargo"
fi

# The Go code that is made from core.wasm is what the Rust code gives, and core.wasm isn't too large.
if ! want core.wasm; then
  :
elif command -v cargo >/dev/null 2>&1 && command -v go >/dev/null 2>&1 && rustup target list --installed 2>/dev/null | grep '^wasm32-unknown-unknown$' >/dev/null; then
  echo "== core.wasm"
  "$root/tools/build-wasm-raw.sh" --check
  "$root/tools/size-budget.sh" core.wasm
else
  skip core.wasm "cargo, go or the wasm32-unknown-unknown target"
fi

if [ "$require_all" = 1 ] && [ "$skipped" = 1 ]; then
  echo "FAIL: a section was skipped and --require-all is set"
  exit 1
fi
