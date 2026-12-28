import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";
import * as raw from "../foundation.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const dir = path.join(here, "..", "..", "..", "spec", "foundation", "nspredicate", "fixtures");

// The fixture `call` names map onto the raw JSON functions. Requests are passed verbatim, never parsed and re-serialized.
const exports = {
  parse: (request) => raw.parsePredicateJson(request),
  evaluate: (request) => raw.evaluatePredicateJson(request),
  releases: () => raw.releasesJson(),
  // the request of this call names the op, and holds its request as text
  call: (wrapper) => {
    const { op, request } = JSON.parse(wrapper);
    return raw.callJson(op, request);
  },
};

let total = 0;
const calls = new Set();
for (const file of readdirSync(dir).filter((f) => f.endsWith(".ndjson")).sort()) {
  const lines = readFileSync(path.join(dir, file), "utf8").split("\n").filter((l) => l.length > 0);
  test(`fixtures ${file}`, () => {
    for (const line of lines) {
      const fx = JSON.parse(line);
      const call = exports[fx.call];
      assert.ok(call, `unknown call ${fx.call} in ${fx.id}`);
      assert.equal(call(fx.request), fx.response, fx.id);
      total++;
      calls.add(fx.call);
    }
  });
}

test("fixtures ran", () => {
  assert.ok(total > 23000, `only ${total} fixtures`);
  assert.deepEqual([...calls].sort(), Object.keys(exports).sort());
});
