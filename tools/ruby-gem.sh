#!/usr/bin/env bash
# Usage: tools/ruby-gem.sh OUT_DIR [LIBRARY_DIR]
#        tools/ruby-gem.sh --library
# Builds the Ruby gem for this platform into OUT_DIR, installs it into an empty directory, and runs the Ruby tests against the installed copy. LIBRARY_DIR has a library that tools/build-shared-library.sh has built already, such as in a container with an older glibc. On a Mac the gem is for both processors, because the Ruby that comes with macOS doesn't say which one it runs on.
# With --library it only puts the library for this machine where the tests in the checkout look for it.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
native="$root/bindings/ruby/lib/moof/native"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

out="${1:?usage: tools/ruby-gem.sh OUT_DIR [LIBRARY_DIR] | --library}"
libraries="${2:-$scratch/libraries}"
targets=()
[ "$out" = --library ] || [ "$(uname)" != Darwin ] || targets=(aarch64-apple-darwin x86_64-apple-darwin)
[ $# -gt 1 ] || "$root/tools/build-shared-library.sh" "$libraries" ${targets[@]+"${targets[@]}"}

found="$(cd "$libraries" && echo */)"
case "$found" in
  "macos-aarch64/ macos-x86_64/") platform=universal-darwin ;;
  "macos-aarch64/" | "macos-x86_64/") platform= ;;
  "linux-x86_64/") platform=x86_64-linux-gnu ;;
  "linux-aarch64/") platform=aarch64-linux-gnu ;;
  "windows-x86_64/") platform=x64-mingw-ucrt ;;
  *) echo "$0: no gem for the libraries $found" >&2; exit 2 ;;
esac

rm -rf "$native"
mkdir -p "$native"
if [ "$platform" = universal-darwin ]; then
  lipo -create "$libraries"/*/libmoof_c.dylib -output "$native/libmoof_c.dylib"
else
  cp "$libraries"/*/* "$native/"
fi
[ "$out" != --library ] || exit 0
[ -n "$platform" ] || { echo "$0: the gem for macOS needs the libraries for both processors" >&2; exit 2; }

mkdir -p "$out"
out="$(cd "$out" && pwd)"
version="$(sed -n 's/^ *VERSION = "\(.*\)"/\1/p' "$root/bindings/ruby/lib/moof/version.rb")"
gem="$out/moof-$version-$platform.gem"
(cd "$root/bindings/ruby" && MOOF_GEM_PLATFORM="$platform" gem build -q moof.gemspec -o "$gem")

# What the gem needs has to come with Ruby, so nothing is fetched. Loading it fails if something is missing.
gem install -q --local --no-document --install-dir "$scratch/gems" --ignore-dependencies "$gem"
cd "$scratch"
gems="$scratch/gems"
separator=:
# Ruby for Windows doesn't know the paths of this shell.
if command -v cygpath >/dev/null 2>&1; then gems="$(cygpath -m "$gems")"; separator=";"; fi
GEM_PATH="$gems$separator$(gem env gempath)" ruby -w -e 'gem "moof"; require "moof"; puts "testing the installed copy at #{$LOADED_FEATURES.grep(/moof\.rb/).first}"; $LOAD_PATH.unshift ARGV[0]; load "#{ARGV[0]}/all.rb"; ARGV.clear' "$root/bindings/ruby/test"
