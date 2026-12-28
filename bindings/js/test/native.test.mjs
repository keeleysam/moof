import { test } from "node:test";
import assert from "node:assert/strict";
import { ErrorCode, parsePredicate, evaluatePredicate, evaluatePredicateJson, releases, real, date, keyPath } from "../foundation.mjs";

test("int and real are kept apart", () => {
  assert.equal(evaluatePredicate("a == 4", { object: { a: 4 } }).result, true);
  assert.equal(evaluatePredicate("a == 4", { object: { a: real(4) } }).result, true);
  assert.equal(evaluatePredicate("a / 3 == 1", { object: { a: 4 } }).result, true);
  assert.equal(evaluatePredicate("a / 3 == 1", { object: { a: real(4) } }).result, false);
});

test("a parse error carries a character position", () => {
  const r = parsePredicate('"😀" ==');
  assert.equal(r.ok, false);
  assert.equal(r.error.position, 6);
});

test("deep nesting is an error, not a crash", () => {
  const r = evaluatePredicate("(".repeat(100000));
  assert.ok(r.error);
  assert.equal(r.result, undefined);
});

test("now() works without passing now", () => {
  assert.equal(evaluatePredicate("now() > CAST(0, 'NSDate')").result, true);
});

test("a release with no recording warns", () => {
  const r = evaluatePredicate("1 == 1", { release: "15.5" });
  assert.equal(r.result, true);
  assert.ok(r.warnings.some((w) => w.code === "release-not-recorded"), JSON.stringify(r.warnings));
});

test("arguments, dates, data, variables, dictionaries", () => {
  assert.equal(evaluatePredicate("%K == %@", { object: { a: 1 }, arguments: [keyPath("a"), 1] }).result, true);
  assert.equal(parsePredicate("%K == %@", { arguments: [keyPath("a"), 1] }).ok, true);
  assert.equal(evaluatePredicate("d == %@", { object: { d: new Date(1000) }, arguments: [new Date(1000)] }).result, true);
  assert.equal(evaluatePredicate("d == %@", { object: { d: date(new Date(1000)) }, arguments: [date(new Date(1000))] }).result, true);
  assert.equal(evaluatePredicate("x == $v", { object: { x: 5 }, variables: { v: 5 } }).result, true);
  assert.equal(evaluatePredicate("a.b == 2", { object: { a: { b: 2 } } }).result, true);
  assert.equal(evaluatePredicate("a.@count == 3", { object: { a: [1, 2, 3] } }).result, true);
  assert.equal(evaluatePredicate("x == nil", { object: { x: undefined } }).result, true);
  assert.equal(evaluatePredicate("x == %@", { object: { x: new Uint8Array([0, 1, 255]) }, arguments: [new Uint8Array([0, 1, 255])] }).result, true);
});

test("non-integer numbers are reals", () => {
  assert.equal(evaluatePredicate("a == 1.5", { object: { a: 1.5 } }).result, true);
  assert.equal(evaluatePredicate("a / 2 == 0.75", { object: { a: 1.5 } }).result, true);
});

test("unsupported values throw TypeError", () => {
  assert.throws(() => evaluatePredicate("a == 1", { object: { a: () => 1 } }), TypeError);
  assert.throws(() => evaluatePredicate("a == 1", { object: { a: Symbol("x") } }), TypeError);
  assert.throws(() => evaluatePredicate("a == 1", { object: { a: new Map() } }), TypeError);
});

test("variables as a Map or an array throw rather than being dropped", () => {
  for (const variables of [new Map([["v", 1]]), [1]]) {
    assert.throws(() => evaluatePredicate("$v == 1", { variables }), { name: "TypeError", message: "variables must be an object of name to value" });
  }
});

test("releases lists a default", () => {
  const rs = releases();
  assert.ok(Array.isArray(rs) && rs.some((r) => r.default));
});

test("integers beyond 2^53 round-trip exactly", () => {
  assert.equal(evaluatePredicate("a == 9007199254740993", { object: { a: 9007199254740993n } }).result, true);
  assert.equal(evaluatePredicate("a == 9007199254740992", { object: { a: 9007199254740993n } }).result, false);
  assert.equal(evaluatePredicate("a == 9223372036854775807", { object: { a: 9223372036854775807n } }).result, true);
  assert.equal(evaluatePredicate("a == 9007199254740992", { object: { a: 2 ** 53 } }).result, true);
});

test("a bigint outside i64 throws RangeError", () => {
  assert.throws(() => evaluatePredicate("a == 1", { object: { a: 2n ** 63n } }), RangeError);
  assert.throws(() => evaluatePredicate("a == 1", { object: { a: -(2n ** 63n) - 1n } }), RangeError);
});

test("NaN, Infinity and -0 encode as reals", () => {
  assert.equal(evaluatePredicate("a < 1 AND a > -1 AND a != 0", { object: { a: NaN } }).result, true);
  assert.equal(evaluatePredicate("a > 1.0e300", { object: { a: Infinity } }).result, true);
  assert.equal(evaluatePredicate("a < -1.0e300", { object: { a: -Infinity } }).result, true);
  assert.equal(evaluatePredicate("1 / a < 0", { object: { a: -0 } }).result, false);
  assert.equal(evaluatePredicate("1 / a < 0", { object: { a: real(-0) } }).result, true);
  assert.equal(evaluatePredicate("a / 3 == 1", { object: { a: real(4) } }).result, false);
});

test("dates keep milliseconds", () => {
  const a = new Date(1000);
  const b = new Date(1001);
  assert.equal(evaluatePredicate("d == %@", { object: { d: a }, arguments: [b] }).result, false);
  assert.equal(evaluatePredicate("d < %@", { object: { d: a }, arguments: [b] }).result, true);
  assert.equal(evaluatePredicate("d == %@", { object: { d: b }, arguments: [new Date(1001)] }).result, true);
});

test("an invalid Date throws", () => {
  assert.throws(() => evaluatePredicate("a == 1", { object: { a: new Date(NaN) } }), RangeError);
  assert.throws(() => date(new Date(NaN)).value && evaluatePredicate("a == 1", { object: { a: date(new Date(NaN)) } }), RangeError);
});

test("a class instance throws TypeError", () => {
  class Point {
    x = 1;
  }
  assert.throws(() => evaluatePredicate("a == 1", { object: { a: new Point() } }), TypeError);
});

test("a null-prototype object is a dictionary", () => {
  const o = Object.create(null);
  o.b = 2;
  assert.equal(evaluatePredicate("a.b == 2", { object: { a: o } }).result, true);
});

test("an own __proto__ key is kept", () => {
  const o = JSON.parse('{"__proto__": 1}');
  assert.equal(evaluatePredicate("%K == 1", { object: o, arguments: [keyPath("__proto__")] }).result, true);
  const nested = JSON.parse('{"a": {"__proto__": 1, "int": 5}}');
  assert.equal(evaluatePredicate("%K == 1", { object: nested, arguments: [keyPath("a.__proto__")] }).result, true);
  assert.equal(evaluatePredicate("%K == 5", { object: nested, arguments: [keyPath("a.int")] }).result, true);
  assert.equal(evaluatePredicate("x == 1", { object: { x: 1 }, variables: JSON.parse('{"__proto__": 2}') }).result, true);
});

test("sparse array holes encode as nil", () => {
  // eslint-disable-next-line no-sparse-arrays
  assert.equal(evaluatePredicate("a[1] == nil", { object: { a: [1, , 3] } }).result, true);
  assert.equal(evaluatePredicate("a.@count == 3", { object: { a: [1, , 3] } }).result, true);
});

test("an empty, null or undefined release is the default", () => {
  const latest = releases().find((r) => r.default).name;
  for (const release of ["", null, undefined]) {
    const r = evaluatePredicate("1 == 1", { release });
    assert.equal(r.error, null, `${release}: ${JSON.stringify(r.error)}`);
    assert.equal(r.result, true);
    assert.equal(r.release, latest);
  }
  // the raw JSON function still rejects an empty release
  assert.match(evaluatePredicateJson('{"format":"1 == 1","release":"","now":"2026-12-20T00:00:00Z"}'), /"code":"release-invalid"/);
});

test("an injected now is what now() returns", () => {
  const now = new Date(Date.UTC(2001, 0, 1, 0, 0, 0, 500));
  assert.equal(evaluatePredicate("now() == %@", { arguments: [now], now }).result, true);
  assert.equal(evaluatePredicate("now() == %@", { arguments: [now], now: new Date(now.getTime() + 1) }).result, false);
});

test("a 10 MB format of spaces around TRUEPREDICATE is true", () => {
  const pad = " ".repeat(5 << 20);
  const r = evaluatePredicate(`${pad}TRUEPREDICATE${pad}`);
  assert.equal(r.error, null, JSON.stringify(r.error));
  assert.equal(r.result, true);
});

test("the constants are the codes the library reports", () => {
  assert.equal(parsePredicate("a ==").error.code, ErrorCode.EXPECTED_VALUE);
  assert.equal(evaluatePredicate("1 == 1", { release: "15.5" }).warnings[0].code, ErrorCode.RELEASE_NOT_RECORDED);
  assert.ok(Object.isFrozen(ErrorCode));
});

test("parse and evaluate work as callbacks of array methods, which pass an index as the options", () => {
  assert.deepEqual(["TRUEPREDICATE", "a =="].map(parsePredicate).map((r) => r.ok), [true, false]);
  assert.deepEqual(["TRUEPREDICATE", "FALSEPREDICATE"].map(evaluatePredicate).map((r) => r.result), [true, false]);
});
