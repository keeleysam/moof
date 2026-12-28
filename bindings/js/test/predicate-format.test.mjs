// predicateFormat and description: NSPredicate's own text of a predicate.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { inspect } from "node:util";
import { readExact } from "../compiled.mjs";
import { readView } from "../nodes.mjs";
import {
  NSComparisonPredicate,
  NSCompoundPredicate,
  NSDirectPredicateModifier,
  NSEqualToPredicateOperatorType,
  NSExpression,
  NSPredicate,
  PredicateParseError,
  keyPath,
} from "../foundation.mjs";

const parsed = (format, args, options) => NSPredicate.predicateWithFormat(format, args, options);
const key = (path) => NSExpression.expressionForKeyPath(path);
const constant = (value) => NSExpression.expressionForConstantValue(value);
const equal = (left, right) => NSComparisonPredicate.predicateWithLeftExpression(left, right, NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0);
const codes = (warnings) => warnings.map((w) => w.code);

test("quotes, backslashes and characters past the BMP", () => {
  const p = parsed("a == %@", ["q\"uo'te\\ \u{1F600}"]);
  assert.equal(p.predicateFormat, 'a == "q\\"uo\'te\\\\ \u{1F600}"');
  assert.deepEqual(p.predicateFormatWarnings, []);
  assert.ok(parsed(p.predicateFormat).isEqual(p));
});

test("a reserved word as a key", () => {
  assert.equal(parsed("%K == 1 AND %K.%K == 2", [keyPath("in"), keyPath("a"), keyPath("not")]).predicateFormat, "#in == 1 AND a.#not == 2");
});

test("half a surrogate pair", () => {
  // an argument with one is refused before there is a predicate, and an escape in a format leaves it out
  assert.throws(() => parsed("a == %@", ["\uD83D"]), RangeError);
  assert.equal(parsed('a == "x\\ud83d"').predicateFormat, 'a == "x"');
});

test("a function on 10.5 is over several lines", () => {
  const p = parsed("sum:({1, 2}) == 3", [], { release: "10.5.8" });
  assert.equal(p.predicateFormat, "sum:(\n    {1, 2}\n) == 3");
  assert.equal(p.withRelease().predicateFormat, "sum:({1, 2}) == 3");
  assert.equal(String(p.leftExpression), "sum:(\n    {1, 2}\n)");
});

test("warnings, also on the parts", () => {
  const p = parsed("a == %@ AND b == 1", [null]);
  assert.equal(p.predicateFormat, "a == nil AND b == 1");
  assert.deepEqual(codes(p.predicateFormatWarnings), ["text-differs"]);
  assert.ok(Object.isFrozen(p.predicateFormatWarnings));
  // the view doesn't say which part it is about, so each has it
  for (const part of p.subpredicates) assert.deepEqual(codes(part.predicateFormatWarnings), ["text-differs"]);
  assert.equal(p.subpredicates[0].predicateFormat, "a == nil");
  assert.deepEqual(parsed("a == 1 AND b == 2").subpredicates[0].predicateFormatWarnings, []);
});

test("a key path, and one by its selector", () => {
  const item = parsed("a.b[0] == 1");
  const called = equal(NSExpression.expressionForFunction(key("a"), "valueForKeyPath:", [constant("b")]), constant(1));
  const same = parsed("a.'b' == 1");
  const both = NSCompoundPredicate.andPredicateWithSubpredicates([item, called, same]);
  for (const p of [both, NSPredicate.fromJSON(JSON.parse(JSON.stringify(both)))]) {
    assert.equal(p.predicateFormat, 'a.b[0] == 1 AND FUNCTION(a, "valueForKeyPath:" , "b") == 1 AND a."b" == 1');
    assert.deepEqual(p.predicateFormatWarnings, []);
  }
  assert.equal(item.predicateFormat, "a.b[0] == 1");
  assert.deepEqual(item.predicateFormatWarnings, []);
  // NSPredicate finds the two equal
  assert.ok(called.leftExpression.equals(same.leftExpression) && called.isEqual(same));
  assert.equal(called.leftExpression.hash, same.leftExpression.hash);
  assert.deepEqual([called.leftExpression.className, same.leftExpression.className], ["NSFunctionExpression", null]);
  assert.ok(!inspect(same.leftExpression).includes("className"));
});

test("built and substituted", () => {
  const built = equal(key("a"), constant("x"));
  assert.equal(built.predicateFormat, 'a == "x"');
  assert.equal(NSCompoundPredicate.andPredicateWithSubpredicates([built, built]).predicateFormat, 'a == "x" AND a == "x"');
  assert.equal(parsed("a == $v").predicateWithSubstitutionVariables({ v: [1, "x"] }).predicateFormat, 'a == {1, "x"}');
  assert.equal(String(NSExpression.expressionForFunction("add:to:", [key("a"), constant(1)])), "a + 1");
  assert.equal(`${NSExpression.expressionWithFormat("a.b + 1")}`, "a.b + 1");
  assert.equal(String(constant("x")), '"x"');
});

test("one that can't be compiled still has a text", () => {
  const named = equal(NSExpression.expressionForVariable("é b"), constant(1));
  assert.throws(() => named.evaluateWithObject({}), PredicateParseError);
  assert.equal(named.predicateFormat, "$é b == 1");
  assert.deepEqual(named.predicateFormatWarnings, []);
});

test("every text of the fixtures", () => {
  let count = 0;
  for (const name of ["compiled", "view"]) {
    for (const text of readFileSync(new URL(`../../../spec/foundation/nspredicate/fixtures/${name}.ndjson`, import.meta.url), "utf8").split("\n")) {
      if (text === "") continue;
      const line = JSON.parse(text);
      if (line.format === undefined) continue;
      const request = JSON.parse(JSON.parse(line.request).request, undefined);
      const response = JSON.parse(line.response);
      const compiled = response.compiled ?? (typeof request.compiled === "string" ? request.compiled : undefined);
      let node;
      if (compiled !== undefined) node = NSPredicate.fromJSON(compiled);
      else {
        const holder = response.view !== undefined ? line.response : JSON.parse(line.request).request;
        node = readView(readExact(holder).view, (response.view !== undefined ? response : request).release ?? undefined);
      }
      if (node instanceof NSPredicate) {
        assert.equal(node.predicateFormat, line.format, line.id);
        assert.deepEqual(codes(node.predicateFormatWarnings), line.format_warnings ?? [], line.id);
      } else assert.equal(String(node), line.format, line.id);
      count++;
    }
  }
  assert.ok(count > 3000, `only ${count}`);
});

const compared = (left, right, release) => NSComparisonPredicate.predicateWithLeftExpression(left, right, NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0, release === undefined ? undefined : { release });

test("a predicate made from others keeps their text-differs", () => {
  const warned = parsed("a == %@", [null]);
  const other = parsed("b == 1");
  const both = NSCompoundPredicate.andPredicateWithSubpredicates([warned, other]);
  const part = parsed("a == %@ AND b == 1", [null]).subpredicates[0];
  const filled = NSCompoundPredicate.andPredicateWithSubpredicates([warned, parsed("c == $v")]).predicateWithSubstitutionVariables({ v: 1 });
  const made = {
    and: both,
    "not of one": NSCompoundPredicate.notPredicateWithSubpredicate(warned),
    "or of an and": NSCompoundPredicate.orPredicateWithSubpredicates([other, both]),
    "of its sides": compared(warned.leftExpression, warned.rightExpression),
    "of a part": NSCompoundPredicate.notPredicateWithSubpredicate(part),
    "in a function": compared(NSExpression.expressionForFunction("count:", [NSExpression.expressionForAggregate([warned.rightExpression])]), constant(1)),
    "in a subquery": compared(NSExpression.expressionForSubquery(key("l"), "x", warned), constant(1)),
    "from an expression's format": compared(key("a"), NSExpression.expressionWithFormat("%@", [null])),
    "with another release": both.withRelease("14.0"),
    "a part with another release": both.subpredicates[0].withRelease("14.0"),
    "a parsed part with another release": part.withRelease("14.0"),
    "with variables": filled,
    "a part of one with variables": filled.subpredicates[0],
  };
  for (const [name, p] of Object.entries(made)) assert.deepEqual(codes(p.predicateFormatWarnings), ["text-differs"], name);
  assert.deepEqual(codes(NSCompoundPredicate.andPredicateWithSubpredicates([other, other]).predicateFormatWarnings), []);
});

test("an expression has the release of the predicate that hands it out", () => {
  const data = Uint8Array.of(1, 2);
  const old = parsed("a == %@", [data], { release: "10.14.6" });
  for (const release of ["27.3", undefined]) {
    const newer = compared(old.leftExpression, old.rightExpression, release);
    assert.equal(String(newer.rightExpression), "{length = 2, bytes = 0x0102}");
    assert.ok(newer.rightExpression.equals(old.rightExpression));
  }
  assert.equal(String(compared(key("a"), constant(data), "10.14.6").rightExpression), "<0102>");
  const nested = compared(key("a"), NSExpression.expressionForFunction("abs:", [constant(data)]), "10.14.6");
  assert.equal(String(nested.rightExpression.arguments[0]), "<0102>");
  const inNewer = compared(key("a"), NSExpression.expressionForFunction("abs:", [old.rightExpression]));
  assert.equal(String(inNewer.rightExpression.arguments[0]), "{length = 2, bytes = 0x0102}");
});

test("the warnings of an expression", () => {
  const codes = (e) => e.predicateFormatWarnings.map((w) => w.code);
  const nil = NSExpression.expressionWithFormat("%@", [null]);
  assert.deepEqual([String(nil), codes(nil)], ["nil", ["text-differs"]]);
  assert.deepEqual(codes(NSExpression.expressionWithFormat("a.b + 1")), []);
  assert.deepEqual(codes(NSExpression.expressionForConstantValue({ a: 1, b: 2 })), ["text-unconfirmed"]);
  const part = parsed("a == %@", [null]).rightExpression;
  assert.deepEqual(codes(part), ["text-differs"]);
  assert.deepEqual(codes(NSExpression.expressionForAggregate([part])), ["text-differs"]);
  const subquery = NSExpression.expressionForSubquery(NSExpression.expressionForKeyPath("a"), "x", parsed("$x == %@", [null]));
  assert.deepEqual(codes(subquery), ["text-differs"]);
});
