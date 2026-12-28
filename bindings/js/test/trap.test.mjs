import { test } from "node:test";
import assert from "node:assert/strict";
import { evaluatePredicate, evaluatePredicateJson, _setModuleBytesForTesting } from "../foundation.mjs";
import { wasmBytes, withMemoryMaximum } from "./memory.mjs";

const SMALL = '{"format":"a == 1","object":{"dictionary":{"a":1}},"now":"2026-12-20T00:00:00Z"}';

test("a real trap throws and the next call gets a fresh instance", () => {
  // A memory maximum of 40 pages lets the request be written but makes evaluation run out of memory, which aborts the module (panic=abort).
  _setModuleBytesForTesting(withMemoryMaximum(wasmBytes, 40));
  try {
    const big = `{"format":"${"a".repeat(1 << 20)} == 1","now":"2026-12-20T00:00:00Z"}`;
    assert.throws(() => evaluatePredicateJson(big), (e) => e instanceof Error && /trapped/.test(e.message) && e.cause instanceof WebAssembly.RuntimeError);
    assert.match(evaluatePredicateJson(SMALL), /"result":true/);
    assert.equal(evaluatePredicate("a == 1", { object: { a: 1 } }).result, true);
  } finally {
    _setModuleBytesForTesting(null);
  }
  assert.match(evaluatePredicateJson(SMALL), /"result":true/);
});
