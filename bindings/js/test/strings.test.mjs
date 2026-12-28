// NSRegularExpression, compare:options: and Installer JS's compareVersions.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { inspect } from "node:util";
import * as moof from "../foundation.mjs";
import { compareVersions } from "../installerjs.mjs";
import { testing } from "../module.mjs";
import {
  ErrorCode,
  FoundationError,
  NSNotFound,
  NSRegularExpression,
  NSTextCheckingResult,
  NSMatchingAnchored,
  compare,
} from "../foundation.mjs";

const spec = (name) => readFileSync(new URL(`../../../spec/${name}`, import.meta.url), "utf8");
const range = (location, length) => ({ location, length });
const notFound = range(NSNotFound, 0);
const ranges = (flat) => Array.from({ length: flat.length / 2 }, (_, i) => range(flat[2 * i] < 0 ? NSNotFound : flat[2 * i], flat[2 * i + 1]));
const flat = (result) => Array.from({ length: result.numberOfRanges }, (_, i) => result.rangeAtIndex(i)).flatMap((r) => (r.location === NSNotFound ? [-1, 0] : [r.location, r.length]));
const withCode = (code) => (e) => e instanceof FoundationError && e.code === code;

// The members of the response that the public API has, asked as a program would.
function ask({ op, request }) {
  const { pattern, options, string, matchingOptions, template, limit } = request;
  const within = request.range === undefined ? undefined : range(...request.range);
  if (op === "string_compare") return { result: compare(request.a, request.b, options, within) };
  if (op === "regex_escape") return { string: request.template ? NSRegularExpression.escapedTemplateForString(string) : NSRegularExpression.escapedPatternForString(string) };
  const expression = NSRegularExpression.regularExpressionWithPattern(pattern, options);
  switch (op) {
    case "regex_info":
      return { groups: expression.numberOfCaptureGroups, names: testing.names(expression) };
    case "regex_count":
      return { count: expression.numberOfMatchesInString(string, matchingOptions, within) };
    case "regex_matches": {
      if (limit === undefined) return { matches: expression.matchesInString(string, matchingOptions, within).map(flat) };
      assert.equal(limit, 1, "no method has another limit");
      const first = expression.firstMatchInString(string, matchingOptions, within);
      return { matches: first === null ? [] : [flat(first)] };
    }
    case "regex_replace":
      return { string: expression.stringByReplacingMatchesInString(string, matchingOptions, within, template), count: expression.numberOfMatchesInString(string, matchingOptions, within) };
    case "regex_replacement":
      return { string: expression.replacementStringForResult(testing.result(expression, request.match, string), string, request.offset ?? 0, template) };
    default:
      throw new Error(`no such op ${op}`);
  }
}

for (const [file, count] of [["regular-expressions.ndjson", 633], ["string-comparisons.ndjson", 520]]) {
  // A JS string can hold half of a surrogate pair, so every question can be asked.
  test(`every question of ${file}`, () => {
    let asked = 0;
    const wrong = [];
    for (const line of spec(`foundation/${file}`).split("\n").filter(Boolean)) {
      const question = JSON.parse(line);
      asked++;
      let got;
      try {
        got = ask(question);
      } catch (e) {
        if (!(e instanceof FoundationError)) throw e;
        got = e.code;
      }
      try {
        assert.deepStrictEqual(got, question.error ?? question.response);
      } catch {
        wrong.push({ ...question, got });
      }
    }
    assert.deepEqual([asked, wrong.length, wrong.slice(0, 5)], [count, 0, []]);
  });
}

test("every version of installerjs/versions.json", () => {
  const cases = JSON.parse(spec("installerjs/versions.json"));
  assert.ok(cases.length > 1000, `${cases.length}`);
  const wrong = cases.filter(([a, b, want]) => compareVersions(a, b) !== want);
  assert.deepEqual([wrong.length, wrong.slice(0, 5)], [0, []]);
  assert.throws(() => compareVersions(1, "1"), TypeError);
  assert.throws(() => compareVersions("\ud800", "1"), RangeError);
});

test("the constants have Apple's numbers", () => {
  const numbers = {
    NSRegularExpressionCaseInsensitive: 1,
    NSRegularExpressionAllowCommentsAndWhitespace: 2,
    NSRegularExpressionIgnoreMetacharacters: 4,
    NSRegularExpressionDotMatchesLineSeparators: 8,
    NSRegularExpressionAnchorsMatchLines: 16,
    NSRegularExpressionUseUnixLineSeparators: 32,
    NSRegularExpressionUseUnicodeWordBoundaries: 64,
    NSMatchingAnchored: 4,
    NSMatchingWithTransparentBounds: 8,
    NSMatchingWithoutAnchoringBounds: 16,
    NSCaseInsensitiveSearch: 1,
    NSLiteralSearch: 2,
    NSBackwardsSearch: 4,
    NSAnchoredSearch: 8,
    NSNumericSearch: 64,
    NSDiacriticInsensitiveSearch: 128,
    NSWidthInsensitiveSearch: 256,
    NSForcedOrderingSearch: 512,
    NSRegularExpressionSearch: 1024,
    NSOrderedAscending: -1,
    NSOrderedSame: 0,
    NSOrderedDescending: 1,
  };
  for (const [name, number] of Object.entries(numbers)) assert.equal(moof[name], number, name);
  const groups = [moof.NSRegularExpressionOptions, moof.NSMatchingOptions, moof.NSStringCompareOptions, moof.NSComparisonResult];
  assert.deepEqual(Object.assign({}, ...groups), numbers);
});

test("a result has ranges, names and texts", () => {
  const expression = new NSRegularExpression("(?<year>\\d{4})-(\\d\\d)(x)?");
  assert.deepEqual([expression.pattern, expression.options, expression.numberOfCaptureGroups], ["(?<year>\\d{4})-(\\d\\d)(x)?", 0, 3]);
  const match = expression.firstMatchInString("\u{1f600} 2024-12");
  assert.ok(match instanceof NSTextCheckingResult);
  assert.deepEqual([match.range, match.numberOfRanges, match.rangeAtIndex(2), match.rangeAtIndex(3)], [range(3, 7), 4, range(8, 2), notFound]);
  assert.deepEqual([match.rangeWithName("year"), match.rangeWithName("month"), match.rangeWithName("constructor")], [range(3, 4), notFound, notFound]);
  assert.deepEqual([match.text(), match.text(0), match.text(2), match.text("year")], ["2024-12", "2024-12", "12", "2024"]);
  assert.deepEqual([match.text(3), match.text(4), match.text(-1), match.text("month"), match.text("toString")], [null, null, null, null, null]);
  assert.throws(() => match.rangeAtIndex(4), RangeError);
  assert.throws(() => new NSTextCheckingResult(), TypeError);
  assert.equal(expression.firstMatchInString("none"), null);
  assert.equal(expression.replacementStringForResult(match, "\u{1f600} 2024-12", 0, "$2/$1"), "12/2024");
  assert.equal(expression.replacementStringForResult(match, "> \u{1f600} 2024-12", 2, "$1"), "2024");
  assert.throws(() => expression.replacementStringForResult({}, "a", 0, "x"), TypeError);
});

test("the first range takes the options", () => {
  const expression = new NSRegularExpression("b");
  assert.deepEqual(expression.rangeOfFirstMatchInString("ab"), range(1, 1));
  assert.deepEqual(expression.rangeOfFirstMatchInString("ab", NSMatchingAnchored), notFound);
});

test("a range outside of the string is range-outside-string", () => {
  const expression = new NSRegularExpression("a+");
  const s = "aa \u{1f600} aaa a";
  const calls = {
    matches: (r) => expression.matchesInString(s, 0, r),
    first: (r) => expression.firstMatchInString(s, 0, r),
    range: (r) => expression.rangeOfFirstMatchInString(s, 0, r),
    count: (r) => expression.numberOfMatchesInString(s, 0, r),
    replace: (r) => expression.stringByReplacingMatchesInString(s, 0, r, "x"),
    compare: (r) => compare(s, s, 0, r),
  };
  for (const outside of [range(0, 100), range(100, 0), range(-1, 1), range(1, -1), notFound, range(2 ** 32, 0), range(0, 2 ** 32)]) {
    for (const [name, call] of Object.entries(calls)) assert.throws(() => call(outside), withCode(ErrorCode.RANGE_OUTSIDE_STRING), `${name} ${outside.location} ${outside.length}`);
  }
});

test("half of a surrogate pair goes there and back", () => {
  assert.deepEqual(new NSRegularExpression("\ud83d").matchesInString("a\ud83db").map((m) => m.text()), ["\ud83d"]);
  assert.equal(NSRegularExpression.escapedPatternForString(".\udc00"), "\\.\udc00");
  assert.equal(new NSRegularExpression("a").stringByReplacingMatchesInString("\ud800a", 0, null, "\u{1f600}"), "\ud800\u{1f600}");
  assert.equal(compare("\ud800", "\ud800"), 0);
});

test("what is wrong is an error", () => {
  assert.throws(
    () => new NSRegularExpression("(a"),
    (e) => withCode(ErrorCode.REGEX_INVALID)(e) && e.phase === "parse" && e.values.error === "U_REGEX_MISMATCHED_PAREN" && e.name === "FoundationError",
  );
  assert.throws(() => new NSRegularExpression("a", 1 << 20), withCode(ErrorCode.OPTIONS_UNKNOWN));
  assert.throws(() => compare("a", "a", 1 << 20), withCode(ErrorCode.OPTIONS_UNKNOWN));
  const expression = new NSRegularExpression("a");
  for (const wrong of [
    () => new NSRegularExpression(1),
    () => new NSRegularExpression("a", "i"),
    () => expression.matchesInString(null),
    () => expression.matchesInString("a", 0, [0, 1]),
    () => expression.matchesInString("a", 0, { location: 0.5, length: 1 }),
    () => expression.stringByReplacingMatchesInString("a", 0, null),
    () => compare("a"),
  ]) {
    assert.throws(wrong, TypeError);
  }
  assert.throws(() => moof.NSPredicate.predicateWithFormat("a ==").evaluateWithObject({}), FoundationError);
});

test("printing, toJSON and deepStrictEqual show what a match and an expression are", () => {
  const expression = new NSRegularExpression("(?<major>\\d+)\\.(x)?", 1);
  const match = expression.firstMatchInString("v14.");
  const shown = { ranges: [range(1, 3), range(1, 2), notFound], names: { major: 1 } };
  assert.equal(inspect(match, { breakLength: Infinity }), `NSTextCheckingResult ${inspect(shown, { breakLength: Infinity })}`);
  assert.deepStrictEqual(JSON.parse(JSON.stringify(match)), shown);
  const unnamed = new NSRegularExpression("a").firstMatchInString("a");
  assert.deepStrictEqual(JSON.parse(JSON.stringify(unnamed)), { ranges: [range(0, 1)] });
  assert.equal(inspect(unnamed, { breakLength: Infinity }), "NSTextCheckingResult { ranges: [ { location: 0, length: 1 } ] }");

  assert.equal(inspect(expression), "NSRegularExpression { pattern: '(?<major>\\\\d+)\\\\.(x)?', options: 1 }");
  assert.equal(JSON.stringify(expression), JSON.stringify({ pattern: expression.pattern, options: 1 }));

  assert.deepStrictEqual(match, expression.firstMatchInString("v15."));
  assert.notDeepStrictEqual(match, expression.firstMatchInString("v1."));
  assert.notDeepStrictEqual(match, new NSRegularExpression("(?<minor>\\d+)\\.(x)?", 1).firstMatchInString("v14."));
  assert.deepStrictEqual(expression, new NSRegularExpression(expression.pattern, 1));
  assert.notDeepStrictEqual(expression, new NSRegularExpression(expression.pattern));
  assert.notDeepStrictEqual(expression, new NSRegularExpression("a", 1));
});

test("options of -1 are options-unknown", () => {
  const expression = new NSRegularExpression("a");
  const calls = [
    () => new NSRegularExpression("a", -1),
    () => compare("a", "b", -1),
    () => expression.matchesInString("a", -1),
    () => expression.firstMatchInString("a", -1),
    () => expression.rangeOfFirstMatchInString("a", -1),
    () => expression.numberOfMatchesInString("a", -1),
    () => expression.stringByReplacingMatchesInString("a", -1, null, "b"),
  ];
  for (const call of calls) assert.throws(call, withCode(ErrorCode.OPTIONS_UNKNOWN), `${call}`);
});

test("NSNotFound is the largest integer that a number holds exactly", () => {
  assert.equal(NSNotFound, 9007199254740991);
});

test("an expression's options are used for a result, and shown", () => {
  const expression = new NSRegularExpression("(", 4);
  assert.equal(expression.options, 4);
  const match = expression.firstMatchInString("a(b");
  assert.equal(expression.replacementStringForResult(match, "a(b", 0, "$0!"), "(!");
});

test("the first match stops the search", () => {
  // the search after the match at "x" never ends by itself
  const expression = new NSRegularExpression(String.raw`x|(a+)+\1b`);
  const s = "x" + "a".repeat(40);
  assert.throws(() => expression.matchesInString(s), withCode(ErrorCode.REGEX_TOO_SLOW));
  assert.deepEqual(expression.firstMatchInString(s).range, range(0, 1));
  assert.deepEqual(expression.rangeOfFirstMatchInString(s), range(0, 1));
});
