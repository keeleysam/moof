# Contributing

If the library gives a different answer than your Mac does, please report it with the format string, the object, both answers and the macOS version. `tools/compare-apple/run.sh` ([more about it](testing.md#comparing-with-your-own-mac)) is a good way to find those.

Report security problems [privately](../SECURITY.md) instead.

## How it fits together

All of the logic is in one Rust crate. The other languages only convert values and call into it.

```mermaid
flowchart LR
    core["rust/core"] --> ffi["rust/ffi-c<br/>C library"]
    core --> raw["rust/wasm-raw<br/>core.wasm"]
    core --> js["rust/wasm-js"]
    ffi --> swift["Swift"]
    ffi --> python["Python"]
    raw -->|wasm2go| go["Go"]
    ffi --> java["Java"]
    ffi --> ruby["Ruby"]
    ffi --> perl["Perl"]
    ffi --> php["PHP"]
    js --> node["JavaScript"]
```

| Directory | What is in it |
| --- | --- |
| `rust/core` | The parser and evaluator. The regular expression engine for `MATCHES` and NSRegularExpression, which is a port of ICU's, is in `src/uregex`. |
| `rust/uregex` | The same engine as a crate of its own, with its tests and the comparison with ICU |
| `rust/ffi-c`, `rust/ffi-python`, `rust/wasm-js`, `rust/wasm-raw` | What the other languages call |
| `rust/spec-tool` | Generates the fixtures, the error codes in each language, the tables in the core and the license notices |
| `foundation/`, `installerjs/`, `internal/` | The Go packages. They are at the top so that `go/` is not in what you import. The `go.mod` files in `rust/`, `spec/`, `bindings/` and `tools/` keep those out of what `go get` downloads. |
| `bindings/` | JavaScript, Java, Perl, PHP, Python, Ruby and Swift. `Package.swift` is at the top because SwiftPM needs it there. |
| `spec/` | What the library has to do, as data, and the recordings of Apple's answers. See [`spec/README.md`](../spec/README.md). |
| `tools/` | Scripts, benchmarks, and the [recorder](../tools/legacy-recorder/README.md) which runs on old Macs |

## License of contributions

What you contribute is under the [MIT license](../LICENSE), the same as the rest of the project, and you keep your copyright. There is no agreement to sign.

Sign off your commits with `git commit -s`. The `Signed-off-by` line that adds means that you wrote the code or have the right to submit it, as the [Developer Certificate of Origin](https://developercertificate.org) says. If you wrote it at work, check that your employer is okay with it.

Please don't copy code from Apple, or from projects under the GPL. To find out what Apple does, ask a Mac and record the answer. If you use code from anywhere else, say where it is from and what its license is.

## Running the tests

```sh
tools/check-all.sh --parallel
```

This runs everything that you have the tools for, all at the same time, and tells you what it skipped. It takes a few minutes and most of the machine. Without `--parallel` the sections run one after another and you see everything they print. The sections are `rust`, `rust-release`, `uregex`, `c`, `apple`, `swift`, `js`, `go`, `java`, `python`, `ruby`, `perl`, `php` and `core.wasm`, and `--only go` runs just one of them. `--require-all` makes it fail if anything is skipped, which is how CI runs it.

If you are only working on the Rust code, `cargo test` in `rust/` is quicker.

## Changing what a predicate does

1. Find out what Apple does. Check whether it has been recorded already, or ask a Mac. If the releases aren't the same as each other, it needs an entry in `spec/foundation/nspredicate/apple-version-differences.yml` and a switch with the same id in `rust/core/src/foundation/behavior.rs`.
2. Add a case to `spec/foundation/nspredicate/eval.yml`, or to `spec/foundation/nspredicate/parse.yml` if it is about what parses.
3. Change the Rust code. If something that was listed as a [known difference](testing.md#known-differences) is now right, the tests will tell you to take it out of the list.
4. Update the generated files, which are listed below.
5. Run `tools/check-all.sh --parallel`.

## Generated files

Don't edit these by hand. The tests fail if they are out of date.

| Files | How to update them |
| --- | --- |
| `spec/foundation/nspredicate/fixtures/`, after changing `spec/` | `cargo run -p spec-tool -- fixtures` in `rust/` |
| `spec/foundation/regular-expressions.ndjson` and `spec/foundation/string-comparisons.ndjson`, after changing the questions in `rust/spec-tool/src/foundation.rs` | `tools/compare-apple/run.sh --record`, on a Mac with macOS 27 |
| `spec/installerjs/versions.json` | `python3 -I tools/record-installerjs-versions.py`, on a Mac |
| The error codes in each language and the tables of messages and releases in `rust/core/src/foundation/`, after changing `spec/foundation/messages.yml` or adding a recording to `spec/foundation/nspredicate/apple-answers/` | `cargo run -p spec-tool -- codes` in `rust/` |
| `THIRD-PARTY-NOTICES.txt` and the copies of the licenses in every package, after changing dependencies or a license | `cargo run -p spec-tool -- notices` in `rust/` |
| `internal/core/module/module.go`, the library as Go code, after changing the Rust code | `tools/build-wasm-raw.sh`, with Go 1.26 or newer |

`module.go` is made by compiling the Rust code to WebAssembly, and translating that to Go with [wasm2go](https://github.com/ncruces/wasm2go). It comes out the same on macOS and Linux, so CI makes it again and compares. You can't make an identical one on Windows. There is also a maximum size for the WebAssembly modules in `tools/size-budget.txt`.

## Working on one language

| Language | Build | Test |
| --- | --- | --- |
| JavaScript | `bindings/js/build.sh` | `node --test 'bindings/js/test/*.test.mjs'` |
| Go | `tools/build-wasm-raw.sh` | `go test ./...` |
| Java | `tools/build-shared-library.sh bindings/java/native` | `mvn test` in `bindings/java` |
| Swift | `tools/build-swift-library.sh` | `swift test` |
| Python | `tools/check-all.sh --only python` does both | |
| Ruby | `tools/ruby-gem.sh --library` | `ruby -Ilib -Itest test/all.rb` in `bindings/ruby` |
| Perl | `perl Makefile.PL && make` in `bindings/perl` | `make test` |
| PHP | `tools/build-shared-library.sh bindings/php/native` | `php bindings/php/tests/run.php` |

You only need the build for Go if you changed the Rust code. The TypeScript definitions are checked if you have `tsc`.

`tools/python-wheel.sh DIR` builds a release wheel into a directory, installs it into a fresh environment and tests that. `tools/ruby-gem.sh DIR` does the same with the Ruby gem, and `tools/js-package.sh DIR` with the package for npm.

## Continuous integration

`.github/workflows/ci.yml` runs all of the tests on every push to a branch, on Linux (x86_64 and arm64), macOS and Windows. Each group of sections has a job of its own. Perl and PHP only run on Linux. On Windows it leaves out the C tests and the comparison of `module.go`. It also builds the packages for Python, Ruby and JavaScript and the Swift library for every platform, and keeps those for 14 days as build artifacts. The packages for macOS are built on an Intel Mac, because GitHub often has no Apple Silicon one free, and a job of its own tests them on Apple Silicon.

`.github/workflows/release.yml` runs when a version tag such as `v0.1.0` is pushed. It builds the packages for Python, Ruby and JavaScript in the same way, puts them on PyPI, RubyGems and npm, puts the crate `moof` on crates.io and makes a release on GitHub. The versions in `bindings/python/pyproject.toml`, `rust/core/Cargo.toml`, `bindings/ruby/lib/moof/version.rb` and `bindings/js/package.json` have to be that of the tag, and `CHANGELOG.md` has to have an entry for it with the date. Go takes its version from the same tag.
