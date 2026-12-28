// The WebAssembly module and its one instance, which foundation.mjs and installerjs.mjs share.
import { readFileSync } from "node:fs";
import * as glue from "./pkg/moof_wasm_js_bg.js";

export { glue };

// For tests only: what the tests reach that the package doesn't export.
export const testing = { calls: 0 };

const moduleBytes = readFileSync(new URL("./pkg/moof_wasm_js_bg.wasm", import.meta.url));
let compiled = new WebAssembly.Module(moduleBytes);
let instance = null;

// WebAssembly memory never shrinks, so an instance that has grown past this is dropped after the call, and one huge request doesn't cost a server that much for good.
const MEMORY_CAP = 256 << 20;

// instantiate starts an instance of the module and hands it to the glue. The module imports only the glue's own functions.
function instantiate() {
  const imports = {};
  for (const { module } of WebAssembly.Module.imports(compiled)) imports[module] = glue;
  const next = new WebAssembly.Instance(compiled, imports);
  glue.__wbg_set_wasm(next.exports);
  next.exports.__wbindgen_start();
  instance = next;
}

/*
call runs one glue function on the current instance, starting one first if there is none.

A throw from inside the module is a trap (panic=abort turns a Rust panic, such as running out of memory, into WebAssembly.RuntimeError) or the engine's stack running out (RangeError), and either leaves the instance's memory in an unknown state. So the instance is discarded and the next call starts a fresh one, as the Go and Java bindings do, and the caller gets an Error with the original as its cause.
*/
export function call(name, fn, ...args) {
  if (instance === null) instantiate();
  testing.calls++;
  let response;
  try {
    response = fn(...args);
  } catch (e) {
    discard();
    throw new Error(`moof: ${name} trapped: ${e?.message ?? e}`, { cause: e });
  }
  if (instance.exports.memory.buffer.byteLength > MEMORY_CAP) discard();
  return response;
}

// discard drops the instance. Its memory is detached first, which is what growing memory does, so the glue rebuilds its cached views of memory for the next instance instead of reading the old one.
function discard() {
  if (instance === null) return;
  const old = instance;
  instance = null;
  try {
    old.exports.memory.grow(0);
  } catch {
    // a memory that can't even grow by nothing is dropped all the same
  }
}

// For tests only: use these module bytes (a copy with a tiny memory maximum, say) for the next instance, or the packaged ones again with null.
export function _setModuleBytesForTesting(bytes) {
  compiled = new WebAssembly.Module(bytes ?? moduleBytes);
  discard();
}
