// The seed of random() and randomn:.
import { test } from "node:test";
import assert from "node:assert/strict";
import { evaluatePredicate, NSCompoundPredicate, NSExpression, NSNotPredicateType, NSPredicate, _setModuleBytesForTesting } from "../foundation.mjs";
import { testing } from "../module.mjs";

const predicate = (format) => NSPredicate.predicateWithFormat(format);
const MOST = (1n << 64n) - 1n;
// true for about half of all seeds, so what many of them give tells two seeds apart
const coin = predicate("randomn:(2) == 0");
const many = Array(200).fill(null);
const flips = (options, objects = many) => coin.evaluateMany(objects, null, options).map((r) => r.result).join();
const flipsOneByOne = (options) => many.map(() => coin.evaluateWithObject(null, null, options));

test("the same seed gives the same numbers", () => {
  for (const [format, expected] of [["randomn:(1000) == 718", true], ["random() == 0.5665615750476718", true], ["randomn:(1000) == 719", false]]) {
    for (const random of [1, 1n]) {
      assert.equal(predicate(format).evaluateWithObject(null, null, { random }), expected, format);
      assert.equal(predicate(format).evaluateDetailed(null, null, { random }).result, expected, format);
      assert.equal(evaluatePredicate(format, { random }).result, expected, format);
      assert.equal(predicate(format).evaluateMany([null], null, { random })[0].result, expected, format);
      assert.equal(NSPredicate.evaluateAll([predicate(format)], null, null, { random })[0].result, expected, format);
    }
  }
  const expression = NSExpression.expressionWithFormat("random()");
  assert.equal(expression.expressionValueWithObject(null, null, { random: 1 }).value ?? expression.expressionValueWithObject(null, null, { random: 1 }), 0.5665615750476718);
});

test("without a seed two calls differ", () => {
  assert.notEqual(flips(), flips());
  assert.notDeepEqual(flipsOneByOne(), flipsOneByOne());
  assert.notDeepEqual(flipsOneByOne({ random: null }), flipsOneByOne({ random: null }));
  const formats = () => many.map(() => evaluatePredicate("randomn:(2) == 0").result);
  assert.notDeepEqual(formats(), formats());
  const all = () => NSPredicate.evaluateAll(many.map(() => coin)).map((r) => r.result);
  assert.notDeepEqual(all(), all());
});

test("a predicate that hasn't asked for a seed yet gets one, in every way of evaluating it", () => {
  const fresh = () => predicate("randomn:(2) == 0");
  const results = (all) => all.map((r) => r.result ?? r.error.code);
  const both = (all) => all.filter((x) => x === true).length > 0 && all.filter((x) => x === false).length > 0;
  assert.equal(typeof fresh().evaluateWithObject(null), "boolean");
  assert.equal(typeof fresh().evaluateDetailed(null).result, "boolean");
  // more than one chunk, of which the second doesn't repeat the first
  const batch = results(fresh().evaluateMany(Array(5000).fill(null)));
  assert.ok(both(batch));
  assert.notDeepEqual(batch.slice(0, 200), batch.slice(4096, 4296));
  // among predicates that need no seed
  const mixed = results(NSPredicate.evaluateAll([...many.map(() => predicate("TRUEPREDICATE")), ...many.map(fresh)]));
  assert.ok(mixed.slice(0, 200).every((x) => x === true));
  assert.ok(both(mixed.slice(200)));
});

test("the item at a place in a batch has the seed and the place", () => {
  const one = (random) => coin.evaluateWithObject(null, null, { random });
  for (const random of [0n, 5n, MOST - 100n, MOST]) {
    const expected = many.map((_, i) => one(BigInt.asUintN(64, random + BigInt(i)))).join();
    assert.equal(flips({ random }), expected, `${random}`);
    assert.equal(NSPredicate.evaluateAll(many.map(() => coin), null, null, { random }).map((r) => r.result).join(), expected, `${random}`);
  }
});

test("a batch that is split gives what one that isn't does", () => {
  // more items than one chunk takes, and items too large for one chunk
  const whole = coin.evaluateMany(Array(5000).fill(null), null, { random: 9 }).map((r) => r.result);
  assert.deepEqual(coin.evaluateMany(Array(100).fill(null), null, { random: 9 + 4096 }).map((r) => r.result), whole.slice(4096, 4196));
  const large = coin.evaluateMany(Array(5).fill({ text: "x".repeat(700_000) }), null, { random: 9 }).map((r) => r.result);
  assert.deepEqual(large, whole.slice(0, 5));
  const all = NSPredicate.evaluateAll(Array(5000).fill(coin), null, null, { random: 9 }).map((r) => r.result);
  assert.deepEqual(all, whole);
});

test("a predicate that the library has forgotten keeps its place", () => {
  const predicates = Array.from({ length: 40 }, (_, i) => predicate(`randomn:(2) == 0 AND ${i} == ${i}`));
  const results = () => NSPredicate.evaluateAll(predicates, null, null, { random: 3 }).map((r) => r.result);
  const expected = results();
  // a new module remembers none of them, and then half of them
  _setModuleBytesForTesting();
  assert.deepEqual(results(), expected);
  _setModuleBytesForTesting();
  predicates.forEach((p, i) => i % 2 && p.evaluateWithObject(null));
  assert.deepEqual(results(), expected);
});

test("a wrong seed is refused", () => {
  const calls = (random) => [
    () => coin.evaluateWithObject(null, null, { random }),
    () => coin.evaluateDetailed(null, null, { random }),
    () => coin.evaluateMany([], null, { random }),
    () => NSPredicate.evaluateAll([], null, null, { random }),
    () => evaluatePredicate("TRUEPREDICATE", { random }),
    () => NSExpression.expressionWithFormat("1").expressionValueWithObject(null, null, { random }),
  ];
  for (const random of ["1", true, {}]) for (const call of calls(random)) assert.throws(call, TypeError, String(random));
  for (const random of [-1, -1n, 1n << 64n, 1.5, 2 ** 53, NaN, Infinity]) for (const call of calls(random)) assert.throws(call, RangeError, String(random));
});

test("a predicate that can't be compiled keeps its place in evaluateAll", () => {
  const nothing = new NSCompoundPredicate(NSNotPredicateType, []);
  const results = (all) => all.map((r) => r.result);
  for (const count of [2, 200, 5000]) {
    const expected = results(coin.evaluateMany(Array(count + 1).fill(null), null, { random: 7 })).slice(1);
    const got = NSPredicate.evaluateAll([nothing, ...Array(count).fill(coin)], null, null, { random: 7 });
    assert.ok(got[0].error);
    assert.deepEqual(results(got.slice(1)), expected, `${count}`);
  }
  // and among ones that the library has forgotten
  const predicates = Array.from({ length: 40 }, (_, i) => predicate(`randomn:(2) == 0 AND ${i} == ${i}`));
  const expected = results(NSPredicate.evaluateAll([coin, ...predicates], null, null, { random: 7 })).slice(1);
  _setModuleBytesForTesting();
  assert.deepEqual(results(NSPredicate.evaluateAll([nothing, ...predicates], null, null, { random: 7 })).slice(1), expected);
  // without a seed the others still get one, and those that can't be compiled give their error
  const unseededResults = NSPredicate.evaluateAll([nothing, ...Array(200).fill(null).map(() => predicate("randomn:(2) == 0"))]);
  assert.ok(unseededResults[0].error && unseededResults.slice(1).every((r) => r.error === null));
});

test("a one-shot call that says random, and an expression that has asked before, evaluate once", () => {
  const calls = (f) => {
    const before = testing.calls;
    f();
    return testing.calls - before;
  };
  assert.equal(calls(() => evaluatePredicate("1 == 1")), 1);
  assert.equal(calls(() => evaluatePredicate("random() < 2")), 1);
  assert.equal(calls(() => evaluatePredicate("RanDomn:(1) == 0 OR randomn:(1) == 0")), 1);
  const expression = NSExpression.expressionWithFormat("random()");
  const value = () => expression.expressionValueWithObject(null);
  assert.equal(calls(value), 2);
  assert.equal(calls(value), 1);
});
