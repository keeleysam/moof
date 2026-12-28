#!/usr/bin/env bash
# Usage: tools/bench/run.sh [--report] [--require-all]
# Benchmarks each language whose toolchain is present over cases.json and prints one table. It fails when a benchmark doesn't give exactly one row for every case, or the three-clause case's compiled/one-shot ratio is over the language's limit; --report prints the same and never fails. With --require-all a skipped language is a failure.
set -euo pipefail

require_all=0
report=0
while [ $# -gt 0 ]; do
  case "$1" in
    --require-all) require_all=1; shift ;;
    --report) report=1; shift ;;
    *) echo "usage: $0 [--report] [--require-all]" >&2; exit 2 ;;
  esac
done

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
cases="$here/cases.json"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
skipped=0
failed=0
# The languages whose benchmarks ran, each of which the table's script holds to a row for every case.
ran=()

skip() {
  echo "SKIP $1: $2 not found"
  skipped=1
}

# Each bench_<language> writes a line per case to $tmp/<language>.tsv: the case, the microseconds of a one-shot call, of a compiled one and of one object of a batch, and the calls a second of 8 threads.
bench_rust() {
  cd "$root/rust"
  cargo run -q --release -p moof --example bench -- "$cases" >"$tmp/rust.tsv"
}

bench_js() {
  cd "$root"
  bindings/js/build.sh >"$tmp/js.log" 2>&1 || { cat "$tmp/js.log"; return 1; }
  node tools/bench/bench.mjs "$cases" >"$tmp/js.tsv"
}

# The Go benchmarks print in the testing package's own format, which the table's script reads. The test binary is run four times, rather than once with -count 4, so that one-shot and compiled are measured in turns.
bench_go() {
  cd "$root/foundation"
  CGO_ENABLED=0 go test -c -o "$tmp/go.test" .
  for _ in 1 2 3 4; do
    "$tmp/go.test" -test.run '^$' -test.bench '^BenchmarkCases$' -test.benchtime 100ms -test.timeout 10m >>"$tmp/go.tsv" || { cat "$tmp/go.tsv"; return 1; }
  done
}

bench_java() {
  "$root/tools/build-shared-library.sh" "$root/bindings/java/native" >"$tmp/java.log" 2>&1 || { cat "$tmp/java.log"; return 1; }
  cd "$root/bindings/java"
  mvn -B -q -ntp test-compile org.apache.maven.plugins:maven-dependency-plugin:3.11.0:build-classpath -Dmdep.outputFile="$tmp/classpath"
  java --enable-native-access=ALL-UNNAMED -cp "target/test-classes:target/classes:$(cat "$tmp/classpath")" net.keeley.moof.foundation.Bench "$cases" >"$tmp/java.tsv"
}

bench_python() {
  cd "$root/rust"
  cargo build -q --manifest-path ffi-python/Cargo.toml --features cli --bin uniffi-bindgen
  cd "$root/bindings/python"
  uv venv -q "$tmp/venv"
  PATH="$root/rust/target/debug:$PATH" VIRTUAL_ENV="$tmp/venv" uvx maturin@1.17.1 develop -q --release >"$tmp/python.log" 2>&1 || { cat "$tmp/python.log"; return 1; }
  py="$tmp/venv/bin/python"
  [ -x "$py" ] || py="$tmp/venv/Scripts/python.exe"
  "$py" "$here/bench.py" "$cases" >"$tmp/python.tsv"
}

# run <language> runs its benchmark in a subshell that stops at the first failing command, and notes a failure.
run() {
  echo "== $1" >&2
  set +e
  (set -e; "bench_$1")
  local status=$?
  set -e
  if [ "$status" != 0 ]; then
    echo "FAIL $1: the benchmark didn't run"
    rm -f "$tmp/$1.tsv"
    failed=1
  else
    ran+=("$1")
  fi
}

if command -v cargo >/dev/null 2>&1; then run rust; else skip rust cargo; fi
if command -v node >/dev/null 2>&1 && command -v cargo >/dev/null 2>&1 && command -v wasm-bindgen >/dev/null 2>&1; then run js; else skip js "node, cargo or wasm-bindgen"; fi
if command -v go >/dev/null 2>&1; then run go; else skip go go; fi
if command -v mvn >/dev/null 2>&1 && command -v java >/dev/null 2>&1; then run java; else skip java "mvn and java"; fi
if command -v uv >/dev/null 2>&1 && command -v cargo >/dev/null 2>&1; then run python; else skip python "uv and cargo"; fi

bad=0
python3 -I - "$tmp" "$cases" ${ran[@]+"${ran[@]}"} <<'IN' || bad=1
import collections, json, math, os, re, sys

tmp, ran = sys.argv[1], sys.argv[3:]
cases = [case["name"] for case in json.load(open(sys.argv[2], encoding="utf-8"))]
limits = {"rust": 0.60, "js": 0.60, "go": 0.60, "java": 0.60, "python": 0.70}
gated = "three clauses"


def go_rows(path):
    best, allocations = {}, {}
    for line in open(path):
        match = re.match(r"BenchmarkCases/(\d+)/(\w+?)(?:-\d+)?\s+\d+\s+([\d.]+) ns/op(?:.*?(\d+) allocs/op)?", line)
        if match:
            key = (int(match[1]), match[2])
            best[key] = min(best.get(key, float("inf")), float(match[3]))
            allocations[key] = match[4]
    for n, name in enumerate(cases):
        us = [best[n, metric] / 1e3 for metric in ("oneshot", "compiled", "many")]
        yield [name, us[0], us[1], us[2] / 100, 1e9 / best[n, "together"], f"{allocations[n, 'oneshot']} / {allocations[n, 'compiled']}"]


def tsv_rows(path):
    for line in open(path, encoding="utf-8"):
        name, one_shot, compiled, many, together = line.rstrip("\n").split("\t")
        yield [name, float(one_shot), float(compiled), float(many), float(together) if together else None, ""]


def rows(language):
    """The rows of a language, one for each case and in their order. Anything else raises ValueError, so that no limit is passed for want of a figure."""
    path = os.path.join(tmp, language + ".tsv")
    try:
        found = list((go_rows if language == "go" else tsv_rows)(path))
    except (OSError, KeyError, ValueError, ZeroDivisionError) as e:
        raise ValueError(f"its output can't be read: {type(e).__name__}: {e}") from None
    if collections.Counter(row[0] for row in found) != collections.Counter(cases):
        raise ValueError(f"wanted one row for each of {cases}, and got {[row[0] for row in found]}")
    for name, *figures, _ in found:
        if language == "js":
            figures = figures[:3]
        if not all(figure is not None and math.isfinite(figure) and figure > 0 for figure in figures):
            raise ValueError(f"the figures of {name!r} aren't all positive numbers: {figures}")
    return sorted(found, key=lambda row: cases.index(row[0]))


def per_second(calls):
    return "-" if calls is None else f"{calls / 1000:,.0f}k"


line = "{:<8} {:<14} {:>10} {:>10} {:>10} {:>6} {:>9} {:>9}  {}"
print(line.format("language", "case", "one-shot", "compiled", "many", "ratio", "1 thread", "8 threads", "allocs"))
failures = []
if gated not in cases:
    failures.append(f"FAIL: there is no case {gated!r}, which the limits are for")
for language, limit in limits.items():
    if language not in ran:
        continue
    try:
        found = rows(language)
    except ValueError as e:
        failures.append(f"FAIL {language}: {e}")
        continue
    for name, one_shot, compiled, many, together, allocations in found:
        ratio = compiled / one_shot
        # JavaScript has no threads to share a predicate between.
        alone = None if language == "js" else 1e6 / compiled
        print(line.format(language, name, f"{one_shot:.2f}", f"{compiled:.2f}", f"{many:.2f}", f"{ratio:.2f}", per_second(alone), per_second(together), allocations).rstrip())
        if name == gated and ratio > limit:
            failures.append(f"OVER {language}: the {gated} ratio is {ratio:.2f}, and the limit is {limit:.2f}")
for failure in failures:
    print(failure)
sys.exit(1 if failures else 0)
IN

if [ "$report" = 1 ]; then
  exit 0
fi
if [ "$require_all" = 1 ] && [ "$skipped" = 1 ]; then
  echo "FAIL: a language was skipped and --require-all is set"
  exit 1
fi
[ "$failed" = 0 ] && [ "$bad" = 0 ]
