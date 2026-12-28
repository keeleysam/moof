import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

export const wasmBytes = readFileSync(new URL("../pkg/moof_wasm_js_bg.wasm", import.meta.url));

// leb reads an unsigned LEB128 number at bytes[i], returning it and the index after it.
function leb(bytes, i) {
  let n = 0;
  let shift = 0;
  for (;;) {
    const b = bytes[i++];
    n += (b & 0x7f) * 2 ** shift;
    shift += 7;
    if (b < 0x80) return [n, i];
  }
}

function lebBytes(n) {
  const out = [];
  do {
    let b = n & 0x7f;
    n = Math.floor(n / 128);
    if (n > 0) b |= 0x80;
    out.push(b);
  } while (n > 0);
  return out;
}

/*
withMemoryMaximum returns a copy of a wasm module whose one memory has the given maximum in 64 KiB pages, like Go's newEngine(ctx, limitPages) and Java's Engine(int).

It rewrites the memory section (id 5) and leaves every other section as it is.
*/
export function withMemoryMaximum(bytes, pages) {
  const out = [...bytes.subarray(0, 8)];
  let i = 8;
  while (i < bytes.length) {
    const id = bytes[i];
    const [size, start] = leb(bytes, i + 1);
    const end = start + size;
    if (id === 5) {
      const [count, j] = leb(bytes, start);
      assert.equal(count, 1);
      assert.ok(bytes[j] === 0 || bytes[j] === 1, "a 32-bit memory");
      const [initial] = leb(bytes, j + 1);
      assert.ok(initial <= pages, `the module starts with ${initial} pages`);
      const body = [1, 1, ...lebBytes(initial), ...lebBytes(pages)];
      out.push(5, ...lebBytes(body.length), ...body);
    } else {
      for (let k = i; k < end; k++) out.push(bytes[k]);
    }
    i = end;
  }
  return new Uint8Array(out);
}
