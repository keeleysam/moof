#!/usr/bin/env bash
# Usage: tools/python-wheel.sh OUT_DIR
# Builds a release wheel of the Python binding into OUT_DIR, installs it into a fresh virtual environment, and runs the Python tests against the installed copy from outside the source tree, so the source package can't be imported by mistake.
# maturin comes from $MATURIN (default `uvx maturin@1.17.1`), and extra maturin arguments (such as `--compatibility manylinux_2_28`) from $MATURIN_ARGS. The fresh environment is made with uv when it is installed, and otherwise with $PYTHON (default python3) and pip, which is how the manylinux container runs it.
# With TEST_WHEEL=no it only builds, for a wheel that this machine can't run.
set -euo pipefail

out="${1:?usage: tools/python-wheel.sh OUT_DIR}"
root="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
target="${CARGO_TARGET_DIR:-$root/rust/target}"

# uniffi-bindgen 0.32 is not on PyPI, so maturin gets one built from the ffi-python crate, as check-all.sh does.
(cd "$root/rust" && cargo build -q --locked --manifest-path ffi-python/Cargo.toml --features cli --bin uniffi-bindgen)
export PATH="$target/debug:$PATH"

# shellcheck source=remap-flags.sh
. "$root/tools/remap-flags.sh"
flags="$(caller_rustflags)$(remap_rustflags "$root")"

# shellcheck disable=SC2086 # MATURIN and MATURIN_ARGS are word lists on purpose.
(cd "$root/bindings/python" && CARGO_ENCODED_RUSTFLAGS="$flags" ${MATURIN:-uvx maturin@1.17.1} build --release ${MATURIN_ARGS:-} -o "$out")
wheel="$(ls "$out"/*.whl | head -1)"
echo "built $wheel"
[ "${TEST_WHEEL:-yes}" = yes ] || exit 0

venv="$(mktemp -d)"
trap 'rm -rf "$venv"' EXIT
if command -v uv >/dev/null 2>&1; then
  uv venv -q "$venv/v"
  py="$venv/v/bin/python"
  [ -x "$py" ] || py="$venv/v/Scripts/python.exe"
  uv pip install -q --python "$py" "$wheel"
else
  "${PYTHON:-python3}" -m venv "$venv/v"
  py="$venv/v/bin/python"
  "$py" -m pip install -q "$wheel"
fi

cd "$venv"
"$py" -c "import sys, moof as m; print('testing the installed copy at', m.__file__)"
"$py" -m unittest discover -s "$root/bindings/python/tests" -t "$root/bindings/python/tests"
