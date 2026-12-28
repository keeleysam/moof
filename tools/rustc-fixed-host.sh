#!/bin/sh
# A RUSTC_WRAPPER for tools/build-wasm-raw.sh. Cargo hashes the full `rustc -vV` text, host line included, into every crate's symbol hash, and rustc orders and inlines code by symbol name, so the same source gives different wasm on aarch64 macOS and x86_64 Linux. Reporting one fixed host in that text makes the bytes identical everywhere. Only the text is changed: every compile still runs the real rustc, and the units built for the wasm target never see the host triple.
rustc="$1"
shift
if [ "${1:-}" = "-vV" ]; then
  out="$("$rustc" "$@")" || exit $?
  printf '%s\n' "$out" | sed 's/^host: .*/host: x86_64-unknown-linux-gnu/'
else
  # for tools/build-wasm-raw.sh --sizes, the linker's list of what is in the module. It isn't one of cargo's flags, which would change the hashes.
  case " $* " in
    *" --crate-name moof_wasm_raw "*) [ -z "${NSP_LINK_MAP:-}" ] || set -- "$@" -C "link-arg=-Map=$NSP_LINK_MAP" ;;
  esac
  exec "$rustc" "$@"
fi
