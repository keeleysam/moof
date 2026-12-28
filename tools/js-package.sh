#!/usr/bin/env bash
# Usage: tools/js-package.sh OUT_DIR
# Builds the JavaScript package into OUT_DIR, as the file that npm publishes. Runs the tests with the files that are in it, and then installs it and uses it from another directory.
set -euo pipefail

out="${1:?usage: tools/js-package.sh OUT_DIR}"
root="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

"$root/bindings/js/build.sh"
file="$out/$(cd "$root/bindings/js" && npm pack --silent --ignore-scripts --pack-destination "$out")"

# the tests look for spec/ from where they are
mkdir -p "$scratch/checkout/bindings/js" "$scratch/program"
ln -s "$root/spec" "$scratch/checkout/spec"
tar -xzf "$file" -C "$scratch/checkout/bindings/js" --strip-components=1
cp -R "$root/bindings/js/test" "$scratch/checkout/bindings/js/"
(cd "$scratch/checkout" && node --test 'bindings/js/test/*.test.mjs')

cd "$scratch/program"
npm install --silent --no-audit --no-fund --offline "$file"
node --input-type=module -e '
  import { NSPredicate } from "@keeleysam/moof/foundation";
  import { compareVersions } from "@keeleysam/moof/installerjs";
  if (!NSPredicate.predicateWithFormat("a == %@", [1]).evaluateWithObject({ a: 1 }) || compareVersions("1.9", "1.10") !== -1) process.exit(1);
'
echo "built $file"
