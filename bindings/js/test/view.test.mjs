// What a predicate is made of: NSComparisonPredicate, NSCompoundPredicate and NSExpression, taken apart and put together.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { inspect } from "node:util";
import * as moof from "../foundation.mjs";
import KINDS from "../view.mjs";
import { readExact } from "../compiled.mjs";
import { readView, viewText } from "../nodes.mjs";
import {
  ErrorCode,
  PredicateEvaluationError,
  NSAndPredicateType,
  NSAnyPredicateModifier,
  NSBeginsWithPredicateOperatorType,
  NSCaseInsensitivePredicateOption,
  NSComparisonPredicate,
  NSCompoundPredicate,
  NSContainsPredicateOperatorType,
  NSDirectPredicateModifier,
  NSEqualToPredicateOperatorType,
  NSExpression,
  NSExpressionType,
  NSFunctionExpressionType,
  NSGreaterThanOrEqualToPredicateOperatorType,
  NSGreaterThanPredicateOperatorType,
  NSNotPredicateType,
  NSOrPredicateType,
  NSPredicate,
  NSPredicateOperatorType,
  PredicateParseError,
  date,
  keyPath,
  real,
} from "../foundation.mjs";

const parsed = (format, args, options) => NSPredicate.predicateWithFormat(format, args, options);
const key = (path) => NSExpression.expressionForKeyPath(path);
const constant = (value) => NSExpression.expressionForConstantValue(value);
const variable = (name) => NSExpression.expressionForVariable(name);
const call = (...args) => NSExpression.expressionForFunction(...args);
const list = (items) => NSExpression.expressionForAggregate(items);
const both = (all, options) => NSCompoundPredicate.andPredicateWithSubpredicates(all, options);
const either = (all, options) => NSCompoundPredicate.orPredicateWithSubpredicates(all, options);
const equal = (left, right, type = NSEqualToPredicateOperatorType, options = 0, more) => NSComparisonPredicate.predicateWithLeftExpression(left, right, NSDirectPredicateModifier, type, options, more);
const codes = (warnings) => warnings.map((w) => w.code);

const refused = (run, code, Kind = PredicateParseError) =>
  assert.throws(run, (e) => {
    assert.ok(e instanceof Kind, e.stack);
    assert.equal(e.code, code);
    return true;
  });

// same checks that two are equal by every way there is of asking, and different that they aren't.
function same(a, b) {
  assert.ok(a.equals(b) && b.equals(a));
  assert.equal(a.hash, b.hash);
  assert.deepStrictEqual(a, b);
}

function different(a, b) {
  assert.ok(!a.equals(b) && !b.equals(a));
  assert.notDeepStrictEqual(a, b);
}

test("set expressions, conditionals and ANYKEY made from parts", () => {
  const one = equal(key("a"), constant(1));
  const data = { a: 1, l: [1, 2], r: [2, 3] };
  const union = NSExpression.expressionForUnionSet(key("l"), key("r"));
  const intersect = NSExpression.expressionForIntersectSet(key("l"), key("r"));
  const minus = NSExpression.expressionForMinusSet(key("l"), key("r"));
  const conditional = NSExpression.expressionForConditional(one, constant(2), constant(3));
  const anyKey = NSExpression.expressionForAnyKey();
  for (const [built, text] of [[union, "l UNION r"], [intersect, "l INTERSECT r"], [minus, "l MINUS r"], [conditional, "TERNARY(a == 1, 2, 3)"], [anyKey, "ANYKEY"]]) {
    const read = NSExpression.expressionWithFormat(text);
    same(built, read);
    assert.equal(String(built), text);
    assert.equal(built.expressionType, read.expressionType);
    assert.ok(equal(built, key("a")).isEqual(parsed(`${text} == a`)), text);
    if (text !== "ANYKEY") assert.deepStrictEqual(built.expressionValueWithObject(data), read.expressionValueWithObject(data));
    else for (const e of [built, read]) refused(() => e.expressionValueWithObject(data), ErrorCode.ANY_KEY, PredicateEvaluationError);
  }
  assert.deepStrictEqual([...union.expressionValueWithObject(data)], [1, 2, 3]);
  assert.deepStrictEqual([intersect, minus].map((e) => [...e.expressionValueWithObject(data)]), [[2], [1]]);
  assert.deepStrictEqual([1, 0].map((a) => conditional.expressionValueWithObject({ a })), [2, 3]);
  for (const [built, make] of [[union, NSExpression.expressionForUnionSet], [intersect, NSExpression.expressionForIntersectSet], [minus, NSExpression.expressionForMinusSet]]) {
    const read = equal(built, key("a")).leftExpression;
    same(make(read.leftExpression, read.rightExpression), built);
  }
  const read = equal(conditional, key("a")).leftExpression;
  same(read.predicate, one);
  same(read.trueExpression, constant(2));
  same(read.falseExpression, constant(3));
  same(NSExpression.expressionForConditional(read.predicate, read.trueExpression, read.falseExpression), conditional);
  assert.throws(() => union.predicate, /has no predicate/);
  assert.throws(() => conditional.leftExpression, /has no leftExpression/);
  assert.throws(() => anyKey.collection, /has no collection/);
  for (const wrong of [
    () => NSExpression.expressionForUnionSet(key("l"), [1]),
    () => NSExpression.expressionForMinusSet("l", key("r")),
    () => NSExpression.expressionForConditional(key("a"), constant(2), constant(3)),
    () => NSExpression.expressionForConditional(one, 2, constant(3)),
  ]) assert.throws(wrong, TypeError, String(wrong));
});

test("older releases of the forms made from parts", () => {
  const union = NSExpression.expressionForUnionSet(key("l"), key("r"));
  const conditional = NSExpression.expressionForConditional(equal(key("a"), constant(1)), constant(2), constant(3));
  for (const [expression, release, works] of [[union, "10.4.11", false], [union, "10.5.8", true], [conditional, "10.5.8", false], [conditional, "10.6.8", true]]) {
    const p = equal(key("a"), expression, NSEqualToPredicateOperatorType, 0, { release });
    if (works) assert.equal(p.evaluateDetailed({ a: 1, l: [], r: [] }).error, null, release);
    else refused(() => p.release, ErrorCode.CONSTRUCTOR_UNAVAILABLE);
  }
});

test("an assignment is read, printed and compared", () => {
  const first = NSExpression.expressionWithFormat("$x := 5");
  same(first, NSExpression.expressionWithFormat("$x := 5"));
  assert.equal(String(first), "$x := 5");
  assert.deepStrictEqual([first.expressionType, first.className, first.text], [12, "NSVariableAssignmentExpression", "$x := 5"]);
  different(first, NSExpression.expressionWithFormat("$x := 6"));
  for (const evaluate of [() => first.expressionValueWithObject({}), () => equal(key("a"), first).evaluateWithObject({})]) {
    assert.throws(evaluate, (e) => e instanceof PredicateParseError && e.code === ErrorCode.VIEW_NOT_MODELLED && e.message.includes("$x := 5"));
  }
});

test("the same predicate twice, from a format and from parts", () => {
  const p = parsed("age >= 18 AND name BEGINSWITH[c] 'a'");
  const q = both([
    equal(key("age"), constant(18), NSGreaterThanOrEqualToPredicateOperatorType),
    equal(key("name"), constant("a"), NSBeginsWithPredicateOperatorType, NSCaseInsensitivePredicateOption),
  ]);
  for (const x of [p, q]) {
    assert.equal(x.constructor, NSCompoundPredicate);
    assert.equal(x.compoundPredicateType, NSAndPredicateType);
    assert.equal(x.subpredicates.length, 2);
  }
  p.subpredicates.forEach((a, i) => {
    const b = q.subpredicates[i];
    assert.equal(a.constructor, NSComparisonPredicate);
    for (const name of ["comparisonPredicateModifier", "predicateOperatorType", "options"]) assert.equal(a[name], b[name], name);
    same(a.leftExpression, b.leftExpression);
    same(a.rightExpression, b.rightExpression);
  });
  for (const object of [{ age: 20, name: "Anna" }, { age: 17, name: "Anna" }, { age: 20, name: "Bo" }]) assert.equal(q.evaluateWithObject(object), p.evaluateWithObject(object));
  assert.ok(q.isEqual(p) && p.isEqual(q) && q.sameTree(p));
  different(p, q);
  assert.deepEqual(q.canonicalFormat, p.canonicalFormat);
});

test("a built predicate's evaluateWithObject goes to array methods as it is", () => {
  const macs = [{ os: 14 }, { os: 15 }, { os: 26 }];
  const p = equal(key("os"), constant(15), NSGreaterThanOrEqualToPredicateOperatorType);
  assert.deepEqual(macs.filter(p.evaluateWithObject), macs.slice(1));
  assert.deepEqual(p.evaluateMany(macs).map((r) => r.result), [false, true, true]);
  assert.deepEqual(NSPredicate.evaluateAll([p, parsed("os == 14")], macs[0]).map((r) => r.result), [false, true]);
});

test("the class says what a predicate is, whichever way it is made", () => {
  for (const [format, Class] of [["a == 1", NSComparisonPredicate], ["NOT a == 1", NSCompoundPredicate], ["TRUEPREDICATE", NSPredicate]]) {
    const p = parsed(format);
    for (const q of [p, p.withRelease("15.5"), NSPredicate.fromJSON(p.toJSON()), p.predicateWithSubstitutionVariables({}), NSComparisonPredicate.predicateWithFormat(format)]) {
      assert.equal(q.constructor, Class, format);
      assert.ok(q instanceof NSPredicate && Object.isFrozen(q));
    }
  }
  // 10.4 has two comparisons for a BETWEEN
  assert.equal(parsed("a BETWEEN {1, 2}").withRelease("10.4.11").constructor, NSCompoundPredicate);
});

test("subclasses of the caller's own", () => {
  class Mine extends NSComparisonPredicate {
    flag = true;
  }
  const built = new Mine(key("a"), constant(1), NSDirectPredicateModifier, NSEqualToPredicateOperatorType);
  for (const p of [Mine.predicateWithFormat("a == 1"), Mine.predicateWithLeftExpression(key("a"), constant(1), 0, 4), built, built.withRelease("15.5")]) {
    assert.ok(p instanceof Mine && p.flag);
    assert.equal(p.leftExpression.keyPath, "a");
    assert.equal(p.evaluateWithObject({ a: 1 }), true);
  }
  // it can't be a class of comparisons
  assert.equal(Mine.predicateWithFormat("NOT a == 1").constructor, NSCompoundPredicate);
  // one made while another is being constructed leaves both whole
  class Nested extends NSComparisonPredicate {
    constructor() {
      const inner = new NSComparisonPredicate(key("b"), constant(2), 0, 4);
      super(inner.leftExpression, constant(3), 0, 4);
      this.constructor.inner = inner;
    }
  }
  assert.equal(String(Nested.predicateWithFormat("a == 1")), "a == 1");
  assert.equal(String(Nested.inner), "b == 2");
  assert.equal(String(new Nested()), "b == 3");
});

test("every part of a format", () => {
  const p = parsed("NONE a.b[0] IN[cd] {$x, SELF, SUBQUERY(l, $y, $y.k == uppercase:('a'))}");
  assert.equal(p.compoundPredicateType, NSNotPredicateType);
  const [inner] = p.subpredicates;
  assert.deepEqual([inner.comparisonPredicateModifier, inner.options], [NSAnyPredicateModifier, 3]);
  const { leftExpression: left, rightExpression: right } = inner;
  assert.deepEqual([left.expressionType, left.function], [NSFunctionExpressionType, "valueForKeyPath:"]);
  same(left.operand, key("a"));
  assert.deepStrictEqual(left.arguments[0].arguments, Object.freeze([key("b"), constant(0)]));
  const [x, evaluated, subquery] = right.collection;
  same(x, variable("x"));
  same(evaluated, NSExpression.expressionForEvaluatedObject());
  same(subquery.collection, key("l"));
  assert.equal(subquery.variable, "y");
  const compared = subquery.predicate;
  const [specifier] = compared.leftExpression.arguments;
  assert.deepEqual([specifier.className, specifier.text, specifier.expressionType], ["NSKeyPathSpecifierExpression", "k", 10]);
  assert.deepEqual([compared.rightExpression.function, compared.rightExpression.operand], ["uppercase:", null]);
  assert.ok(NSCompoundPredicate.notPredicateWithSubpredicate(inner).isEqual(p));
});

test("parts in another order, and one in two places", () => {
  const p = parsed("(a == 1 OR b == 2) AND (c == 3 OR d == 4)");
  const [first, second] = p.subpredicates;
  const q = either([second, first.subpredicates[1], second]);
  assert.equal(q.compoundPredicateType, NSOrPredicateType);
  assert.deepEqual([[0, 0], [2, 0], [0, 3]].map(([b, c]) => q.evaluateWithObject({ a: 0, b, c, d: 0 })), [false, true, true]);
  assert.equal(q.canonicalFormat.format, "(c == 3 OR d == 4) OR b == 2 OR (c == 3 OR d == 4)");
});

test("every constructor", () => {
  const items = list([constant(1), key("b"), variable("v")]);
  const above = NSExpression.expressionForSubquery(items, "x", equal(variable("x"), constant(1), NSGreaterThanPredicateOperatorType));
  const p = equal(call("count:", [above]), call("add:to:", [constant(1), constant(1)]));
  assert.deepEqual(p.canonicalFormat, { format: "count:(SUBQUERY({1, b, $v}, $x, $x > 1)) == 1 + 1", arguments: [] });
  assert.equal(p.evaluateWithObject({ b: 2 }, { v: 3 }), true);
  const length = call(variable("v"), "valueForKeyPath:", [constant("a.length")]);
  same(length.operand, variable("v"));
  assert.equal(length.function, "valueForKeyPath:");
  same(length.arguments[0], constant("a.length"));
  assert.equal(equal(length, constant(3)).evaluateWithObject(null, { v: { a: "abc" } }), true);
  // any iterable is a list
  same(call("now", new Set()), call("now", []));
  same(new NSCompoundPredicate(NSOrPredicateType, new Set([p])), either([p]));
  same(new NSComparisonPredicate(key("a"), constant(1), 0, 4), equal(key("a"), constant(1)));
  refused(() => equal(call("nonsense:", [constant(1)]), constant(1)).evaluateWithObject({}), ErrorCode.VIEW_INVALID);
});

test("compounds that no format has", () => {
  assert.deepEqual([both([]), either([]), both([equal(key("a"), constant(1))])].map((p) => p.evaluateWithObject({ a: 1 })), [true, false, true]);
  const p = both([either([])], { release: "27.3" });
  assert.deepEqual(p.canonicalFormat, { format: "FALSEPREDICATE", arguments: [] });
  assert.deepEqual(codes(p.canonicalWarnings), [ErrorCode.CANONICAL_APPROXIMATE]);
  assert.deepEqual(p.warnings, []);
  assert.deepEqual(parsed("a == 1").canonicalWarnings, []);
  assert.deepEqual(codes(p.withRelease("12.7.6").warnings), []);
  refused(() => new NSCompoundPredicate(NSNotPredicateType, []).release, ErrorCode.NOT_WITHOUT_PREDICATE);
  // a NOT of several answers for the first
  const several = new NSCompoundPredicate(NSNotPredicateType, [equal(key("a"), constant(2)), equal(key("a"), constant(1))]);
  assert.equal(several.evaluateWithObject({ a: 1 }), true);
  assert.deepEqual([codes(several.warnings), several.canonicalFormat.format, codes(several.canonicalWarnings)], [[ErrorCode.NOT_IGNORES_PREDICATES], "NOT a == 2", [ErrorCode.CANONICAL_APPROXIMATE]]);
  refused(() => equal(key("a"), constant("b"), NSContainsPredicateOperatorType, 0, { release: "10.4.11" }).release, ErrorCode.CONSTRUCTOR_UNAVAILABLE);
});

test("an expression has the fields of its type and no others", () => {
  const names = ["constantValue", "variable", "function", "operand", "arguments", "collection", "predicate", "leftExpression", "rightExpression", "trueExpression", "falseExpression", "className", "text"];
  for (const name of names) assert.throws(() => key("a")[name], { name: "TypeError", message: `moof: an expression of the type NSKeyPathExpressionType has no ${name}` });
  assert.throws(() => constant(1).keyPath, { name: "TypeError", message: /NSConstantValueExpressionType has no keyPath/ });
  assert.equal(constant(1).expressionType, NSExpressionType.NSConstantValueExpressionType);
});

test("nodes never change", () => {
  assert.throws(() => new NSExpression("a"), { name: "TypeError", message: /expressionForKeyPath/ });
  assert.throws(() => new (class extends NSExpression {})(), TypeError);
  const values = [1, [2], new Date(0), new Uint8Array([1])];
  const e = constant(values);
  values[1].push(3);
  values[2].setTime(1);
  values[3][0] = 2;
  const read = e.constantValue;
  read.push(4);
  read[2].value.setTime(2);
  assert.deepEqual(e.constantValue, [1, [2], date(new Date(0)), new Uint8Array([1])]);
  const p = parsed("NOT f(a) == {1, b}".replace("f(a)", "count:(a)"));
  const q = both([p]);
  const [inner] = p.subpredicates;
  for (const node of [p, p.subpredicates, inner, inner.leftExpression, inner.leftExpression.arguments, inner.rightExpression, inner.rightExpression.collection, q, q.subpredicates, e]) {
    assert.ok(Object.isFrozen(node), inspect(node));
  }
  assert.throws(() => (e.constantValue = 1), TypeError);
  assert.throws(() => (e.extra = 1), TypeError);
  assert.throws(() => q.subpredicates.push(p), TypeError);
  assert.throws(() => structuredClone(e), { name: "DataCloneError" });
  // what is read is kept
  assert.equal(p.subpredicates, p.subpredicates);
});

test("equality of expressions is strict", () => {
  const values = [1, real(1), true, "1", null, NaN, real(-0), real(0), 0, [1], [real(1)], { a: 1 }, { a: real(1) }, new Uint8Array([49]), 2n ** 53n, 2n ** 53n + 1n, new Date(0)];
  const all = [...values.map(constant), key("1"), variable("1"), list([constant(1)])];
  assert.equal(new Set(all.map((e) => e.hash)).size, all.length);
  all.forEach((a, i) => all.forEach((b, j) => assert.equal(a.equals(b), i === j, `${inspect(a)} ${inspect(b)}`)));
  different(constant(1), constant(true));
  same(constant(NaN), constant(real(NaN)));
  same(constant({ a: 1, "": 2, 10: 3, 9: 4 }), constant({ 9: 4, 10: 3, "": 2, a: 1 }));
  for (const other of ["a", null, undefined, {}, parsed("a == 1")]) assert.equal(key("a").equals(other), false);
});

test("integers past 2^53 are bigints", () => {
  for (const n of [2n ** 53n, -(2n ** 63n), 2n ** 63n - 1n]) {
    assert.equal(constant(n).constantValue, n);
    assert.equal(parsed("a == %@", [n]).rightExpression.constantValue, n);
  }
  assert.equal(constant(9007199254740991n).constantValue, 9007199254740991);
  const exact = equal(key("a"), constant(9007199254740993n));
  assert.deepEqual([9007199254740993n, 9007199254740992n].map((a) => exact.evaluateWithObject({ a })), [true, false]);
});

test("equality of built predicates", () => {
  const [a, b] = [equal(key("a"), constant(1)), equal(key("a"), constant(1))];
  same(a, b);
  different(a, equal(key("a"), constant(real(1))));
  assert.ok(a.isEqual(equal(key("a"), constant(real(1)))));
  for (const again of [NSPredicate.fromJSON(a.toJSON()), a.withRelease("")]) same(again, a);
  const old = equal(key("a"), constant(1), 4, 0, { release: "10.9" });
  same(NSPredicate.fromJSON(old.toJSON()), old);
  same(a.withRelease("10.9"), old);
  same(equal(key("a"), constant(1), 4, 0, { release: "" }), a);
  different(a, old);
  // the release is as it was given, whatever it is found to be
  different(old, equal(key("a"), constant(1), 4, 0, { release: old.release }));
  // neither is the one with a format, whichever way it is asked
  const p = parsed("a == 1");
  different(a, p);
  different(a, p.predicateWithSubstitutionVariables({}));
  same(both([p]), both([a]));
  assert.ok(!both([both([a, b]), a]).isEqual(parsed("(a == 1 AND a == 1) AND a == 1")));
  assert.ok(both([a, b, a]).isEqual(parsed("a == 1 AND a == 1 AND a == 1")));
});

test("the release of a built one", () => {
  const old = equal(key("a"), constant(1), 4, 0, { release: "10.9" });
  assert.ok(old.release.startsWith("10.9.5"));
  assert.ok(old.withRelease("10.11").release.startsWith("10.11.6"));
  assert.equal(parsed("NOT a == 1", [], { release: "10.9" }).subpredicates[0].release, old.release);
  assert.throws(() => equal(key("a"), constant(1), 4, 0, { release: 10 }), TypeError);
  assert.throws(() => equal(key("a"), constant(1), 4, 0, "10.9"), TypeError);
  assert.throws(() => both([old], "10.9"), TypeError);
});

test("what can't be compiled can still be looked at and compared", () => {
  const odd = equal(key("a"), constant(1), 77);
  assert.equal(odd.predicateOperatorType, 77);
  same(odd, equal(key("a"), constant(1), 77));
  assert.match(inspect(odd), /^NSComparisonPredicate \{[^]*77/);
  for (const use of [() => odd.evaluateWithObject({ a: 1 }), () => odd.release, () => odd.toJSON()]) refused(use, ErrorCode.OPERATOR_TYPE_UNKNOWN);

  const deep = () => {
    let p = equal(key("a"), constant(1));
    for (let i = 0; i < 100_000; i++) p = NSCompoundPredicate.notPredicateWithSubpredicate(p);
    return p;
  };
  const one = deep();
  refused(() => one.evaluateWithObject({}), ErrorCode.NESTING_TOO_DEEP);
  const other = deep();
  assert.ok(one.equals(other) && one.hash === other.hash);
  const wide = (value) => {
    let p = equal(key("a"), constant(value));
    for (let i = 0; i < 60; i++) p = both([p, p]);
    return p;
  };
  refused(() => wide(1).evaluateWithObject({}), ErrorCode.COMPILED_TOO_LARGE);
  assert.ok(wide(1).equals(wide(1)) && !wide(1).equals(wide(2)));
  assert.equal(wide(1).hash, wide(1).hash);
});

test("half a surrogate pair is a RangeError, and printing one says so", () => {
  for (const value of ["\ud800", { "\udfff": 1 }]) assert.throws(() => constant(value), RangeError);
  for (const e of [key("\ud800"), variable("a\udc00")]) {
    assert.throws(() => equal(e, constant(1)).evaluateWithObject({}), RangeError);
    assert.equal(typeof e.hash, "bigint");
    assert.throws(() => e.expressionValueWithObject({}), RangeError);
    for (const text of [String(e), String(equal(e, constant(1))), inspect(equal(e, constant(1)))]) assert.ok(text.length > 0);
  }
});

test("wrong arguments throw", () => {
  const [a, one] = [key("a"), constant(1)];
  for (const wrong of [
    () => equal("a", one),
    () => equal(a, 1),
    () => equal(a, one, "=="),
    () => equal(a, one, true),
    () => new NSComparisonPredicate(),
    () => new NSCompoundPredicate(NSAndPredicateType, [a]),
    () => new NSCompoundPredicate(NSAndPredicateType, parsed("a == 1")),
    () => both(),
    () => key(1),
    () => variable(null),
    () => constant(() => 1),
    () => constant(new Map()),
    () => call("abs:", [1]),
    () => call("abs:"),
    () => call(1, []),
    () => call(a, []),
    () => list(a),
    () => NSExpression.expressionForSubquery(a, "x", a),
    () => NSExpression.expressionWithFormat(1),
    () => NSExpression.expressionWithFormat("a", "b"),
    () => a.expressionValueWithObject(() => 1),
    () => a.expressionValueWithObject(null, ["v"]),
    () => a.expressionValueWithObject(null, null, "10.9"),
  ]) {
    assert.throws(wrong, TypeError, String(wrong));
  }
  for (const number of [-1, 1.5, 2 ** 53, NaN]) assert.throws(() => equal(a, one, number), RangeError, String(number));
  assert.throws(() => constant(2n ** 63n), RangeError);
});

test("options keep bits without a name", () => {
  const p = equal(key("a"), constant("A"), NSEqualToPredicateOperatorType, NSCaseInsensitivePredicateOption | 8);
  assert.equal(p.options, 9);
  assert.equal(p.evaluateWithObject({ a: "a" }), true);
});

test("a forgotten id is sent again to read the parts", () => {
  const kept = Array.from({ length: 1100 }, (_, i) => parsed(`a == ${i}`));
  assert.deepEqual(kept.map((p) => p.rightExpression.constantValue), Array.from({ length: 1100 }, (_, i) => i));
});

test("a key path of any kind is only keys, and is one in the canonical format too", () => {
  for (const [path, object] of [["b c", { "b c": 1 }], ["", { "": 1 }], ["a.", { a: { "": 1 } }], ["and", { and: 1 }], ["self", { self: 1 }], ["SELF", { SELF: 1 }], ["l[0]", { "l[0]": 1 }]]) {
    const p = equal(key(path), constant(1));
    assert.equal(p.evaluateWithObject(object), true, path);
    const { format, arguments: args } = p.canonicalFormat;
    const again = NSPredicate.fromCanonical(format, args);
    assert.ok(again.sameTree(p) && again.leftExpression.keyPath === path, format);
  }
});

test("inspecting shows the parts", () => {
  assert.equal(inspect(key("a.b")), "NSExpression { expressionType: NSKeyPathExpressionType, keyPath: 'a.b' }");
  assert.equal(inspect(constant([1, real(2)])), "NSExpression {\n  expressionType: NSConstantValueExpressionType,\n  constantValue: [ 1, Real { value: 2 } ]\n}");
  assert.equal(inspect({ a: { b: [key("a")] } }), "{ a: { b: [ [NSExpression] ] } }");
  const p = equal(key("a"), constant(1));
  assert.equal(inspect(p), `NSComparisonPredicate { format: 'a == 1', release: '${p.release}' }`);
  assert.equal(inspect(parsed("NOT a == 1")), `NSCompoundPredicate { format: 'NOT a == 1', release: '${p.release}' }`);
});

test("the constants are there on their own and in their enums, and nothing else of view.mjs is", () => {
  for (const [name, members] of Object.entries(moof)) {
    if (!/^NS\w+(Type|Modifier|Options)$/.test(name) || typeof members !== "object") continue;
    assert.ok(Object.isFrozen(members), name);
    for (const [member, number] of Object.entries(members)) assert.equal(moof[member], number, member);
  }
  assert.equal(NSPredicateOperatorType.NSBetweenPredicateOperatorType, 100);
  assert.equal(moof.default, undefined);
  assert.equal(moof.KINDS, undefined);
});

/*
Every view of the fixtures is read, written again as it was, hashed, and compared with itself read again and with the one before it.
*/
test("every view of the fixtures", () => {
  const lines = readFileSync(new URL("../../../spec/foundation/nspredicate/fixtures/view.ndjson", import.meta.url), "utf8").split("\n").filter((l) => l !== "");
  let views = 0;
  let before;
  const kinds = new Set();
  for (const line of lines) {
    const { id, request, response, hash } = JSON.parse(line);
    if (hash === undefined) continue;
    const holder = response.startsWith('{"view":') ? response : JSON.parse(request).request;
    const [one, again] = [0, 1].map(() => readView(readExact(holder).view, "27.3"));
    const text = viewText(one);
    assert.ok(holder.startsWith(`{"view":${text}`), `${id}: ${text}`);
    assert.equal(one.hash.toString(16).padStart(16, "0"), hash, id);
    assert.ok(one.equals(again), id);
    if (before !== undefined && before.text !== text) assert.ok(!one.equals(before.one), id);
    before = { one, text };
    for (const node of JSON.parse(text).nodes) kinds.add(Object.keys(node)[0]);
    views++;
  }
  assert.ok(views > 1300, `only ${views}`);
  assert.deepEqual([...kinds].sort(), Object.keys(KINDS).sort());
});

const value = (format, args, context, options) => NSExpression.expressionWithFormat(format, args).expressionValueWithObject({ a: { b: 2 }, l: [1, 2, 3] }, context, options);

test("an expression from a format is what its parts make", () => {
  const e = NSExpression.expressionWithFormat("%K + %@", [keyPath("a.b"), 1]);
  same(e, call("add:to:", [key("a.b"), constant(1)]));
  same(NSExpression.expressionWithFormat("(1)"), constant(1));
  // it goes into a predicate as any other does
  assert.equal(equal(e, constant(3)).evaluateWithObject({ a: { b: 2 } }), true);
});

test("the value of an expression", () => {
  assert.equal(value("a.b + 1"), 3);
  assert.deepEqual(value("a"), { b: 2 });
  assert.equal(value("missing"), null);
  assert.deepEqual(value("{a.b, 'x', $v}", [], { v: 1.5 }), [2, "x", real(1.5)]);
  assert.deepEqual(value("SUBQUERY(l, $x, $x > $least)", [], { least: 1 }), [2, 3]);
  assert.equal(value("9223372036854775807"), 2n ** 63n - 1n);
  assert.equal(value("YES"), true);
  assert.deepEqual(value("4 / 2.0"), real(2));
  const now = new Date(Date.UTC(2026, 11, 20));
  assert.deepEqual(value("now()", [], null, { now }), date(now));
  assert.ok(value("now()").value instanceof Date);
  assert.equal(key("a.b").expressionValueWithObject({ a: { b: 2 } }), 2);
  assert.equal(key("a.b").expressionValueWithObject(), null);
});

test("an expression on a release", () => {
  const e = NSExpression.expressionWithFormat("CAST(1, 'NSString')", [], { release: "10.4" });
  assert.equal(e.expressionValueWithObject(null, null, { release: "10.4" }), "1");
  refused(() => NSExpression.expressionWithFormat("uppercase:('a')", [], { release: "10.4" }), ErrorCode.RELEASE_DOESNT_PARSE);
  assert.throws(() => e.expressionValueWithObject(null, null, { release: "99.x" }), PredicateParseError);
});

test("errors of expressions", () => {
  for (const [format, code, position] of [["", ErrorCode.EXPECTED_VALUE, 0], ["'😀' +", ErrorCode.EXPECTED_VALUE, 6], ["a == 1", ErrorCode.NOT_AN_EXPRESSION, undefined]]) {
    assert.throws(() => NSExpression.expressionWithFormat(format), (e) => e instanceof PredicateParseError && e.code === code && e.position === position, format);
  }
  refused(() => value("$v"), ErrorCode.VARIABLE_NOT_BOUND, PredicateEvaluationError);
  // an expression is checked when it is used
  refused(() => call("no:", []).expressionValueWithObject(null), ErrorCode.VIEW_INVALID);
});

test("filling in variables", () => {
  const p = equal(call("from:subtract:", [constant(0), variable("v")]), key("a")).predicateWithSubstitutionVariables({ v: 5 });
  assert.equal(p.constructor, NSComparisonPredicate);
  same(p.leftExpression.arguments[1], constant(5));
  assert.equal(p.evaluateWithObject({ a: -5 }), true);
  // the variable's place is all that changes
  same(parsed("-$v == a").predicateWithSubstitutionVariables({ v: 5 }).leftExpression, p.leftExpression);
});

test("a built predicate that can't be compiled is the result of the ones that give results", () => {
  const good = parsed("a == 1");
  const bad = equal(key("a"), constant(1), 77);
  const detailed = bad.evaluateDetailed({ a: 1 });
  assert.equal(detailed.error.code, ErrorCode.OPERATOR_TYPE_UNKNOWN);
  assert.equal(detailed.result, undefined);
  assert.deepEqual(detailed.warnings, []);
  const all = NSPredicate.evaluateAll([good, bad, good], { a: 1 });
  assert.deepEqual(all.map((r) => r.result ?? r.error.code), [true, ErrorCode.OPERATOR_TYPE_UNKNOWN, true]);
  // what is wrong with the object is still thrown, and one that only has bad ones reads it too
  assert.throws(() => NSPredicate.evaluateAll([bad], { a: Symbol() }), TypeError);
  // the failure is remembered, so the parts aren't sent again
  let reads = 0;
  const once = new NSCompoundPredicate(NSAndPredicateType, [bad]);
  const first = once.evaluateDetailed({}).error;
  const { stringify } = JSON;
  JSON.stringify = (...args) => (reads++, stringify(...args));
  try {
    assert.deepEqual(once.evaluateDetailed({}).error, first);
  } finally {
    JSON.stringify = stringify;
  }
  assert.equal(reads, 0);
});

test("lists as long as the library takes", () => {
  const items = Array.from({ length: 200_000 }, () => 1);
  const p = parsed(`a IN {${items.join(",")}}`);
  assert.equal(p.evaluateWithObject({ a: 1 }), true);
  const list = p.rightExpression;
  assert.equal(typeof list.hash, "bigint");
  assert.ok(list.equals(list));
  // whatever the library says of them, it is one of its own errors
  for (const use of [() => list.expressionValueWithObject({}), () => NSCompoundPredicate.notPredicateWithSubpredicate(p).evaluateWithObject({ a: 1 }), () => inspect(list)]) {
    try {
      use();
    } catch (e) {
      assert.ok(e instanceof moof.PredicateError, String(e));
    }
  }
});

test("a date that can't be read is the library's own error", () => {
  const view = (value) => ({ nodes: [{ constant_value: { constant_value: value } }], root: 0 });
  for (const date of ["55871-11-09T22:13:20Z", "-1149-02-15T14:13:20Z"]) {
    refused(() => readView(view({ date })), ErrorCode.VIEW_INVALID);
    refused(() => readView(view([{ date }])), ErrorCode.VIEW_INVALID);
  }
  // What the core makes of these can change, but an error is always the library's own and a date is always a date.
  const p = parsed("d < CAST(1700000000000,'NSDate')");
  const d = new Date("2020-01-01T00:00:00Z");
  for (const use of [
    () => p.leftExpression,
    () => p.rightExpression.constantValue,
    () => NSCompoundPredicate.andPredicateWithSubpredicates([p]).evaluateWithObject({ d }),
    () => NSExpression.expressionWithFormat("d - 1e11").expressionValueWithObject({ d }),
    () => NSExpression.expressionWithFormat("d + 1e15").expressionValueWithObject({ d }),
  ]) {
    try {
      const got = use();
      if (got?.value instanceof Date) assert.ok(!Number.isNaN(got.value.getTime()), "an Invalid Date");
    } catch (e) {
      assert.ok(e instanceof moof.PredicateError || (e instanceof TypeError && /has no/.test(e.message)), String(e));
    }
  }
});

test("an expression as a string", () => {
  const view = '{"nodes":[{"key_path":{"key_path":"a"}}],"root":0}';
  assert.equal(String(key("a")), "a");
  assert.equal(`${key("a")}`, "a");
  assert.equal(key("a").toJSON(), view);
  assert.equal(JSON.stringify([key("a")]), JSON.stringify([view]));
});

test("a BETWEEN has no options", () => {
  const between = new NSComparisonPredicate(key("a"), NSExpression.expressionForConstantValue([1, 2]), NSDirectPredicateModifier, 100, 5);
  assert.equal(between.options, 0);
  assert.ok(NSPredicate.fromJSON(between.toJSON()).equals(between));
  assert.equal(between.evaluateWithObject({ a: 2 }), true);
});
