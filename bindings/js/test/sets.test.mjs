// Sets as values: what is read as one, what comes back as one, and nodes that have one.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { inspect } from "node:util";
import { NSComparisonPredicate, NSExpression, NSPredicate, PredicateParseError, evaluatePredicate, parsePredicate, real, Real } from "../foundation.mjs";
import { readView, viewText } from "../nodes.mjs";
import { readExact } from "../compiled.mjs";

const withFormat = (format, ...args) => NSPredicate.predicateWithFormat(format, args);
const constant = (value) => NSExpression.expressionForConstantValue(value);
const key = (path) => NSExpression.expressionForKeyPath(path);
const holds = (format, object, ...args) => withFormat(format, ...args).evaluateWithObject(object);
const valueOf = (format, object, ...args) => NSExpression.expressionWithFormat(format, args).expressionValueWithObject(object);
const readConstant = (value) => readView({ nodes: [{ constant_value: { constant_value: value } }], root: 0 }, "27.3");

test("a Set is read in an object, an argument, a variable and a constant", () => {
  const s = new Set([1, 2]);
  assert.equal(holds("s.@count == 2", { s }), true);
  assert.equal(holds("ANY s == 2", { s }), true);
  assert.equal(holds("2 IN s", { s }), true);
  assert.equal(holds("s IN {%@}", { s: new Set([2, 1]) }, s), true);
  assert.equal(holds("x IN %@", { x: 1 }, s), true);
  assert.equal(holds("%@ == s", { s: new Set([2, 1]) }, s), true);
  assert.equal(withFormat("$v == s").evaluateWithObject({ s }, { v: new Set([2, 1]) }), true);
  assert.equal(new NSComparisonPredicate(key("s"), constant(s), 0, 4).evaluateWithObject({ s: new Set([2, 1]) }), true);
  assert.equal(evaluatePredicate("s == %@", { object: { s }, arguments: [s] }).result, true);
  assert.equal(holds("s == %@", { s: [1, 2] }, s), false);
  assert.equal(holds("s == %@", { s }, [1, 2]), false);
});

test("a set comes back as a Set, in the library's order", () => {
  for (const value of [valueOf("s", { s: new Set([2, 1]) }), valueOf("s.k", { s: new Set([{ k: 2 }, { k: 1 }]) }), valueOf("%@", null, new Set([2, 1]))]) {
    assert.ok(value instanceof Set);
    assert.deepEqual([...value], [1, 2]);
  }
  assert.deepEqual(valueOf("x", { x: new Set() }), new Set());
  const nested = valueOf("x", { x: new Set([{ a: new Set() }, new Set([new Set(), 2])]) });
  const inner = [...nested].find((item) => item instanceof Set);
  assert.deepEqual([...inner].map((item) => (item instanceof Set ? item.size : item)), [2, 0]);
});

test("a set in constants, arguments and substitution", () => {
  const p = withFormat("a == %@ AND b == $v", new Set([2, 1]));
  assert.deepEqual([...p.subpredicates[0].rightExpression.constantValue], [1, 2]);
  const { format, arguments: args } = p.canonicalFormat;
  assert.ok(args[0] instanceof Set);
  assert.equal(NSPredicate.fromCanonical(format, args).equals(p), true);
  const substituted = p.predicateWithSubstitutionVariables({ v: new Set([4, 3]) });
  assert.deepEqual([...substituted.subpredicates[1].rightExpression.constantValue], [3, 4]);
  assert.match(inspect(p.subpredicates[0].rightExpression), /Set\(2\)/);
});

test("equality, hash and stored forms don't depend on the order", () => {
  const items = ["b", "a", 3, real(1.5), true, null, [1, 2], { k: new Set([1, 2]) }];
  const [a, b] = [new Set(items), new Set([...items].reverse())];
  for (const [one, other] of [
    [constant(a), constant(b)],
    [withFormat("x == %@", a), withFormat("x == %@", b)],
    [new NSComparisonPredicate(key("x"), constant(a), 0, 4), new NSComparisonPredicate(key("x"), constant(b), 0, 4)],
  ]) {
    assert.equal(one.equals(other), true);
    assert.equal(one.hash, other.hash);
  }
  assert.equal(constant(new Set([1, 2])).equals(constant([1, 2])), false);
  assert.equal(constant(new Set([1, 2])).equals(constant(new Set([1, 3]))), false);
  // the library drops an item that is there twice
  assert.equal(constant(new Set([1, 1n])).equals(constant(new Set([1]))), true);
  const p = withFormat("x == %@", a);
  assert.equal(NSPredicate.fromJSON(p.toJSON()).equals(p), true);
  assert.equal(constant({ set: [1, 2] }).equals(constant({ set: [2, 1] })), false);
});

test("a constant keeps items that a Set of another language has as one", () => {
  const read = readConstant({ set: [1, true, { real: "1" }, 0, { real: "-0" }] });
  const value = read.constantValue;
  assert.equal(value.size, 5);
  assert.equal(constant(value).equals(read), true);
  assert.equal(read.hash, constant(value).hash);
});

test("arguments are in an order, and variables have names", () => {
  for (const args of [new Set(["x"]), new Set()]) {
    assert.throws(() => evaluatePredicate("a == %@", { object: {}, arguments: args }), { name: "TypeError", message: "the arguments of a format must be an array" });
    assert.throws(() => parsePredicate("a == %@", { arguments: args }), TypeError);
    assert.throws(() => NSPredicate.predicateWithFormat("a == %@", args), TypeError);
  }
  for (const variables of [new Set(["v"]), new Date(), new Map(), real(1), new Uint8Array()]) {
    assert.throws(() => evaluatePredicate("TRUEPREDICATE", { variables }), TypeError);
    assert.throws(() => withFormat("TRUEPREDICATE").evaluateWithObject({}, variables), TypeError);
  }
  assert.throws(() => evaluatePredicate("TRUEPREDICATE", { variables: new (class Names {})() }), { name: "TypeError", message: "variables: cannot encode an instance of Names" });
  assert.throws(() => withFormat("TRUEPREDICATE").evaluateWithObject({}, new (class Names {})()), { name: "TypeError", message: "variables: cannot encode an instance of Names" });
  assert.equal(evaluatePredicate("$v == 1", { variables: { v: 1 } }).result, true);
  assert.equal(evaluatePredicate("TRUEPREDICATE", { variables: null }).result, true);
});

test("finding an item in a set that came back", () => {
  const s = valueOf("s", { s: new Set([1.5, 2]) });
  assert.equal(s.has(1.5), false);
  assert.equal([...s].some((x) => x instanceof Real && x.value === 1.5), true);
});

test("a Set that changes later changes nothing", () => {
  const s = new Set([1, 2]);
  const p = withFormat("x == %@", s);
  const c = constant(s);
  s.add(3);
  assert.equal(p.evaluateWithObject({ x: new Set([1, 2]) }), true);
  assert.equal(c.equals(constant(new Set([1, 2]))), true);
});

test("the nesting limit and what can't be written", () => {
  const nested = (levels) => {
    let value = new Set();
    for (let i = 1; i < levels; i++) value = new Set([value]);
    return value;
  };
  assert.equal(holds("x != nil", { x: nested(60) }), true);
  assert.throws(() => holds("x != nil", { x: nested(70) }), PredicateParseError);
  const loop = new Set();
  loop.add(loop);
  assert.throws(() => constant(loop), RangeError);
  assert.throws(() => withFormat("x == $v").evaluateWithObject({}, { v: { a: new Set([Symbol()]) } }), /variables\["v"\]\["a"\]: cannot encode a value of type symbol/);
  assert.throws(() => constant(new Map()), /instance of Map/);
});

test("every pair of the node equality fixtures", () => {
  const cases = readExact(readFileSync(new URL("../../../spec/foundation/nspredicate/fixtures/node-equality.json", import.meta.url), "utf8"));
  assert.ok(cases.length >= 35);
  for (const { id, a, b, equal, hash_a, hash_b } of cases) {
    const [x, y] = [readConstant(a), readConstant(b)];
    const hex = (node) => node.hash.toString(16).padStart(16, "0");
    assert.deepEqual([hex(x), hex(y)], [hash_a, hash_b], id);
    assert.deepEqual([x.equals(y), y.equals(x)], [equal, equal], id);
  }
});

test("a node is compared and hashed by its dates in the library's form, and writes them as they were", () => {
  const same = [
    ['{"date":"2026-01-01T02:00:00.500+02:00"}', '{"date":"2026-01-01T00:00:00.5Z"}'],
    ['{"date":"2026-01-01T05:30:00.123456789+05:30"}', '{"date":"2026-01-01T00:00:00.123456789Z"}'],
    ['{"date":"2026-01-01T00:00:00.000000000Z"}', '{"date":"2026-01-01T00:00:00Z"}'],
    ['{"date":"2026-01-01t00:00:00z"}', '{"date":"2026-01-01T00:00:00Z"}'],
    ['{"date":"2025-12-31T23:00:00-01:00"}', '{"date":"2026-01-01T00:00:00Z"}'],
    ['{"date":"2024-02-28T23:00:00-02:00"}', '{"date":"2024-02-29T01:00:00Z"}'],
    ['{"date":"2026-12-31T23:59:60Z"}', '{"date":"2027-01-01T00:00:00Z"}'],
    ['{"date":"0000-01-01T01:00:00+01:00"}', '{"date":"0000-01-01T00:00:00Z"}'],
    ['{"date":"0001-01-01T00:00:00+00:01"}', '{"date":"0000-12-31T23:59:00Z"}'],
    ['{"date":"9999-12-31T22:00:00.9-01:59"}', '{"date":"9999-12-31T23:59:00.9Z"}'],
    ['[{"date":"2026-01-01T02:00:00.500+02:00"}]', '[{"date":"2026-01-01T00:00:00.5Z"}]'],
    ['{"dictionary":{"d":{"date":"2026-01-01T02:00:00.500+02:00"}}}', '{"dictionary":{"d":{"date":"2026-01-01T00:00:00.5Z"}}}'],
    ['{"set":[{"date":"2026-01-01T02:00:00.500+02:00"},{"date":"2026-01-01T00:00:00.5Z"}]}', '{"set":[{"date":"2026-01-01T00:00:00.5Z"}]}'],
  ];
  const different = [
    ['{"date":"2026-01-01T01:00:00.123456789+01:00"}', '{"date":"2026-01-01T00:00:00.123456788Z"}'],
    ['{"date":"2026-01-01T00:00:00+01:00"}', '{"date":"2026-01-01T00:00:00Z"}'],
    ['{"dictionary":{"date":"2026-01-01T02:00:00+02:00"}}', '{"dictionary":{"date":"2026-01-01T00:00:00Z"}}'],
  ];
  const read = (value) => readConstant(readExact(value));
  for (const [pairs, equal] of [[same, true], [different, false]]) {
    for (const [a, b] of pairs) {
      const [x, y] = [read(a), read(b)];
      assert.deepEqual([x.equals(y), y.equals(x), x.hash === y.hash], [equal, equal, equal], `${a} ${b}`);
      assert.ok(viewText(x).includes(a), `${a}: ${viewText(x)}`);
    }
  }
  const fine = read('{"date":"2026-01-01T02:00:00.123456789+02:00"}');
  assert.equal(fine.constantValue.value.toISOString(), "2026-01-01T00:00:00.123Z");
  assert.equal(constant(fine.constantValue).equals(fine), true);
});
