import { test } from "node:test";
import assert from "node:assert/strict";
import { inspect } from "node:util";
import { ErrorCode, NSPredicate, NSComparisonPredicate, NSExpression, PredicateError, PredicateParseError, PredicateEvaluationError, parsePredicate, evaluatePredicate, callJson, releases, real, date, keyPath, _setModuleBytesForTesting } from "../foundation.mjs";
import { wasmBytes, withMemoryMaximum } from "./memory.mjs";

const NOW = "2026-12-20T00:00:00Z";
const objects = [{ name: "MacBook" }, { name: "iPad" }, { name: "mac mini" }];
const macs = [objects[0], objects[2]];
const startsWithMac = () => NSPredicate.predicateWithFormat("name BEGINSWITH[c] %@", ["mac"]);
const idOf = (p) => JSON.parse(p.toJSON()).derived.id;
const cached = (p) => !callJson("evaluate", `{"compiled":{"id":"${idOf(p)}"},"now":"${NOW}"}`).includes('"code":"compiled-not-cached"');

// The library remembers 1,024 predicates, so compiling this many more forgets every earlier one.
function forget(...predicates) {
  for (let i = 0; i < 1100; i++) NSPredicate.predicateWithFormat(`filler == ${i}`);
  for (const p of predicates) assert.equal(cached(p), false);
}

function withSmallMemory(pages, run) {
  _setModuleBytesForTesting(withMemoryMaximum(wasmBytes, pages));
  try {
    return run();
  } finally {
    _setModuleBytesForTesting(null);
  }
}

function thrown(run) {
  try {
    run();
  } catch (e) {
    return e;
  }
  assert.fail("nothing was thrown");
}

test("compile once, evaluate many times, and pass evaluateWithObject to array methods", () => {
  const p = startsWithMac();
  assert.equal(p.evaluateWithObject(objects[0]), true);
  assert.equal(p.evaluateWithObject(objects[1]), false);
  assert.deepEqual(objects.filter(p.evaluateWithObject), macs);
  assert.equal(objects.some(p.evaluateWithObject), true);
  assert.equal(objects.find(p.evaluateWithObject), objects[0]);
  assert.equal(NSPredicate.predicateWithFormat("name == 'iPad'").evaluateWithObject({ name: "iPad" }), true);
});

test("variables, now, key paths and arguments", () => {
  const p = NSPredicate.predicateWithFormat("%K == $v", [keyPath("a")]);
  assert.equal(p.evaluateWithObject({ a: 1 }, { v: 1 }), true);
  const at = new Date(Date.UTC(2001, 0, 1));
  const q = NSPredicate.predicateWithFormat("now() == %@", [at]);
  assert.equal(q.evaluateWithObject(null, undefined, { now: at }), true);
  assert.equal(q.evaluateWithObject(null, undefined, { now: "2001-01-01T00:00:00Z" }), true);
  assert.equal(q.evaluateWithObject(null), false);
  assert.equal(NSPredicate.predicateWithFormat("now() > CAST(0, 'NSDate')").evaluateWithObject(), true);
  assert.throws(() => p.evaluateWithObject({ a: 1 }, new Map([["v", 1]])), TypeError);
  for (const variables of ["v", ["v"], true]) assert.throws(() => p.evaluateWithObject({ a: 1 }, variables), { name: "TypeError", message: /substitutionVariables must be an object/ });
  assert.throws(() => p.evaluateWithObject({ a: 1 }, undefined, { now: 5 }), TypeError);
});

test("evaluateDetailed matches the one-shot evaluate", () => {
  for (const [format, object, options] of [["a == 1", { a: 1 }, {}], ["a.b == 1", { a: 1 }, {}], ["1 == 1", undefined, { release: "15.5" }]]) {
    const p = NSPredicate.predicateWithFormat(format, [], options);
    assert.deepEqual(p.evaluateDetailed(object), evaluatePredicate(format, { object, ...options }));
  }
});

test("release and warnings", () => {
  assert.equal(startsWithMac().release, releases().find((r) => r.default).name);
  for (const release of ["", null, undefined]) assert.equal(NSPredicate.predicateWithFormat("a == 1", [], { release }).release, startsWithMac().release);
  const p = NSPredicate.predicateWithFormat("1 == 1", [], { release: "15.5" });
  assert.deepEqual(p.warnings.map((w) => w.code), [ErrorCode.RELEASE_NOT_RECORDED]);
  assert.ok(Object.isFrozen(p.warnings) && Object.isFrozen(p.warnings[0]));
  assert.equal(p.evaluateWithObject(), true);
  assert.throws(() => NSPredicate.predicateWithFormat("a == 1", [], { release: 27 }), TypeError);
});

test("options that aren't an object throw, rather than being ignored", () => {
  const p = startsWithMac();
  const wrong = { name: "TypeError", message: /options must be an object/ };
  for (const options of ["14.8.7", "", 27, true, ["14.8.7"], () => 1, 1n]) {
    for (const run of [
      () => NSPredicate.predicateWithFormat("a == 1", [], options),
      () => NSPredicate.predicateWithValue(true, options),
      () => NSPredicate.fromCanonical("a == 1", [], options),
      () => p.evaluateWithObject(objects[0], undefined, options),
      () => p.evaluateDetailed(objects[0], undefined, options),
      () => p.evaluateMany(objects, undefined, options),
      () => p.evaluateMany([], undefined, options),
      () => NSPredicate.evaluateAll([p], objects[0], undefined, options),
      () => NSPredicate.evaluateAll([], objects[0], undefined, options),
    ]) {
      assert.throws(run, wrong, `${run} with ${String(options)}`);
    }
    // these take the index that an array method passes, and nothing else
    for (const run of [() => parsePredicate("1 == 1", options).ok, () => evaluatePredicate("1 == 1", options).result]) {
      if (typeof options === "number") assert.equal(run(), true);
      else assert.throws(run, wrong, `${run} with ${String(options)}`);
    }
  }
  for (const options of [undefined, null]) {
    assert.equal(NSPredicate.predicateWithFormat("a == 1", [], options).evaluateWithObject({ a: 1 }, options, options), true);
    assert.equal(parsePredicate("a == 1", options).ok, true);
    assert.equal(evaluatePredicate("1 == 1", options).result, true);
  }
});

test("predicateWithValue answers its value", () => {
  assert.equal(NSPredicate.predicateWithValue(true).evaluateWithObject(1), true);
  assert.equal(NSPredicate.predicateWithValue(false, { release: "15.5" }).evaluateWithObject(1), false);
  assert.throws(() => NSPredicate.predicateWithValue(1), TypeError);
});

test("an NSPredicate is immutable, has no public constructor, and can be subclassed", () => {
  assert.throws(() => new NSPredicate(), { name: "TypeError", message: /predicateWithFormat/ });
  const p = startsWithMac();
  assert.ok(Object.isFrozen(p));
  assert.deepEqual(Object.keys(p), ["strictIdentity"]);
  assert.throws(() => {
    p.evaluate = () => true;
  }, TypeError);
  assert.throws(() => {
    p.release = "x";
  }, TypeError);
  class Mine extends NSPredicate {
    flag = true;
  }
  const m = Mine.predicateWithFormat("a == 1");
  assert.ok(m instanceof Mine && m instanceof NSPredicate && m.flag && Object.isFrozen(m));
  assert.ok(m.withRelease("15.5") instanceof Mine);
  assert.ok(m.predicateWithSubstitutionVariables({}) instanceof Mine);
  assert.ok(Mine.fromJSON(m.toJSON()) instanceof Mine);
  assert.throws(() => new Mine(), TypeError);
});

test("parse and release errors are PredicateParseError", () => {
  const e = thrown(() => NSPredicate.predicateWithFormat("a =="));
  assert.ok(e instanceof PredicateParseError && e instanceof PredicateError && e instanceof Error && !(e instanceof PredicateEvaluationError));
  assert.equal(e.name, "PredicateParseError");
  assert.equal(e.code, ErrorCode.EXPECTED_VALUE);
  assert.equal(e.phase, "parse");
  assert.equal(e.position, 4);
  assert.deepEqual(e.warnings, []);
  assert.ok(e.message.length > 0);
  const r = thrown(() => NSPredicate.predicateWithFormat("a == 1", [], { release: "nope" }));
  assert.ok(r instanceof PredicateParseError);
  assert.equal(r.phase, "release");
  assert.equal(r.position, undefined);
});

test("evaluation errors are PredicateEvaluationError", () => {
  const e = thrown(() => NSPredicate.predicateWithFormat("a.b == 1").evaluateWithObject({ a: 1 }));
  assert.ok(e instanceof PredicateEvaluationError && e instanceof PredicateError && !(e instanceof PredicateParseError));
  assert.equal(e.name, "PredicateEvaluationError");
  assert.equal(e.code, ErrorCode.KEY_OF_VALUE);
  assert.equal(e.phase, "evaluate");
});

test("a position counts UTF-16 code units, where parsePredicate() counts code points", () => {
  for (const [format, args] of [['"😀" == 1 +', []], ['%K == "😀" AND %@ ==', [keyPath("a"), 1]]]) {
    const old = parsePredicate(format, { arguments: args }).error.position;
    assert.equal(old, Array.from(format).length);
    for (const make of [NSPredicate.predicateWithFormat, NSPredicate.fromCanonical]) {
      const e = thrown(() => make.call(NSPredicate, format, args));
      assert.equal(e.position, format.length);
      assert.equal(e.position, old + 1);
    }
  }
});

test("values that can't be encoded are not predicate errors", () => {
  const p = startsWithMac();
  for (const bad of [() => 1, Symbol("x"), new Map()]) {
    assert.throws(() => p.evaluateWithObject({ name: bad }), TypeError);
    assert.throws(() => NSPredicate.predicateWithFormat("a == %@", [bad]), TypeError);
  }
  assert.throws(() => p.evaluateWithObject({ name: 2n ** 63n }), RangeError);
  assert.throws(() => NSPredicate.predicateWithFormat(1), TypeError);
  assert.throws(() => NSPredicate.predicateWithFormat("a == %@", 1), TypeError);
  // a hole in the arguments is nil
  assert.equal(NSPredicate.predicateWithFormat("%@ == nil AND %@ == 1", [, 1]).evaluateWithObject(), true);
});

test("strict equality, hash, isEqual and sameTree", () => {
  const a = NSPredicate.predicateWithFormat("a == 1");
  const b = NSPredicate.predicateWithFormat("a == 1");
  const r = NSPredicate.predicateWithFormat("a == 1.0");
  const spaced = NSPredicate.predicateWithFormat("a  ==  1");
  assert.equal(a.equals(b), true);
  assert.equal(a.equals(r), false);
  assert.equal(a.equals(spaced), false);
  assert.equal(a.equals("a == 1"), false);
  assert.equal(a.isEqual(r), true);
  assert.equal(a.isEqual(NSPredicate.predicateWithFormat("a == 2")), false);
  // as on a Mac, a real past 2^53 is equal to both of two integers that aren't equal to each other
  const [one, two, both] = ["a == 9007199254740992", "a == 9007199254740993", "a == 9007199254740992.0"].map((format) => NSPredicate.predicateWithFormat(format));
  assert.deepEqual([one.isEqual(both), both.isEqual(two), two.isEqual(two), one.isEqual(two)], [true, true, true, false]);
  assert.equal(a.sameTree(spaced), true);
  assert.equal(a.sameTree(r), false);
  assert.equal(typeof a.hash, "bigint");
  assert.equal(a.hash, b.hash);
  assert.notEqual(a.hash, r.hash);
  assert.equal(a.hash, BigInt(`0x${JSON.parse(a.toJSON()).derived.key.slice(0, 16)}`));
  for (const [method, other] of [["isEqual", {}], ["isEqual", undefined], ["sameTree", {}], ["sameTree", null]]) {
    assert.throws(() => a[method](other), { name: "TypeError", message: `moof: ${method}() takes an NSPredicate` });
  }
});

test("inspecting shows the format and release", () => {
  const p = NSPredicate.predicateWithFormat("a == 1");
  assert.equal(inspect(p), `NSComparisonPredicate { format: 'a == 1', release: '${p.release}' }`);
  class Mine extends NSPredicate {}
  assert.match(inspect([Mine.predicateWithFormat("a == 1")]), /Mine \{ format: 'a == 1'/);
});

test("deepStrictEqual tells predicates apart, and structuredClone refuses one", () => {
  const a = NSPredicate.predicateWithFormat("a == 1");
  assert.deepStrictEqual(a, NSPredicate.predicateWithFormat("a == 1"));
  for (const other of ["a == 2", "a == 1.0"]) assert.throws(() => assert.deepStrictEqual(a, NSPredicate.predicateWithFormat(other)), assert.AssertionError);
  assert.throws(() => structuredClone(a), { name: "DataCloneError" });
  assert.throws(() => structuredClone({ list: [a] }), { name: "DataCloneError" });
});

test("a subclass that keeps its constructor's arguments can't make another", () => {
  let seen;
  class Keeper extends NSPredicate {
    constructor(...args) {
      super(...args);
      seen = args;
    }
  }
  const made = Keeper.predicateWithFormat("a == 1");
  assert.ok(made instanceof Keeper);
  assert.throws(() => new Keeper(...seen), TypeError);
  // one made while another is being constructed leaves both whole
  class Nested extends NSPredicate {
    constructor() {
      const inner = NSPredicate.predicateWithFormat("b == 2");
      super();
      this.constructor.inner = inner;
    }
  }
  assert.equal(String(Nested.predicateWithFormat("a == 1")), "a == 1");
  assert.equal(String(Nested.inner), "b == 2");
});

test("evaluateMany names the object that is too deep or contains itself", () => {
  const p = startsWithMac();
  const cycle = { name: "mac" };
  cycle.self = cycle;
  let deep = 1;
  for (let i = 0; i < 100000; i++) deep = [deep];
  for (const bad of [cycle, deep]) {
    assert.throws(() => p.evaluateMany([objects[0], bad]), { name: "RangeError", message: "moof: object 1: the value is too deep or contains itself" });
  }
});

test("isEqual takes a NaN for a NaN only", () => {
  const nan = NSPredicate.predicateWithFormat("a == %@", [NaN]);
  const one = NSPredicate.predicateWithFormat("a == 1");
  assert.deepEqual([nan.isEqual(one), one.isEqual(nan), nan.isEqual(nan)], [false, false, true]);
  assert.equal(nan.equals(NSPredicate.predicateWithFormat("a == %@", [NaN])), true);
});

test("toJSON and fromJSON round trip, integers beyond 2^53 included", () => {
  const p = NSPredicate.predicateWithFormat("a == %@", [9007199254740993n]);
  const text = p.toJSON();
  assert.equal(typeof text, "string");
  for (const q of [NSPredicate.fromJSON(text), NSPredicate.fromJSON(JSON.parse(JSON.stringify(p)))]) {
    assert.ok(q.equals(p));
    assert.equal(q.evaluateWithObject({ a: 9007199254740993n }), true);
    assert.equal(q.evaluateWithObject({ a: 9007199254740992n }), false);
  }
  assert.throws(() => NSPredicate.fromJSON(JSON.parse(text)), TypeError);
  assert.throws(() => NSPredicate.fromJSON(undefined), TypeError);
  const e = thrown(() => NSPredicate.fromJSON("nope"));
  assert.ok(e instanceof PredicateParseError);
  assert.equal(e.code, ErrorCode.COMPILED_INVALID);
  for (const [newer, named] of [['{"version":2,"tree":[]}', "2"], [text.replace("27.2.1-26B131", "99.1-45A123"), "99.1-45A123"]]) {
    const e = thrown(() => NSPredicate.fromJSON(newer));
    assert.equal(e.code, ErrorCode.COMPILED_TOO_NEW);
    assert.ok(e.message.includes(named), e.message);
  }
  const changed = text.replace('"format":"a == %@"', '"format":"b == %@"');
  assert.equal(thrown(() => NSPredicate.fromJSON(changed)).code, ErrorCode.COMPILED_SOURCE_MISMATCH);
  const broken = text.replace('"format":"a == %@"', '"format":"\\"😀\\" == 1 +"');
  assert.equal(thrown(() => NSPredicate.fromJSON(broken)).position, '"😀" == 1 +'.length);
});

test("printing a predicate gives its predicateFormat", () => {
  const p = NSPredicate.predicateWithFormat("size == 10 AND d == %@", [new Date(Date.UTC(2001, 0, 1))]);
  assert.equal(String(p), 'SIZE == 10 AND d == CAST(0.000000, "NSDate")');
  assert.equal(p.toString(), p.predicateFormat);
  assert.equal(`${p}`, p.predicateFormat);
  assert.equal(inspect(NSPredicate.predicateWithFormat("size == 10")).includes("format: 'SIZE == 10'"), true);
});

test("printing a predicate without a text says why, and never throws", () => {
  const odd = NSComparisonPredicate.predicateWithLeftExpression(NSExpression.expressionForKeyPath("a"), NSExpression.expressionForConstantValue(1), 0, 77);
  assert.throws(() => odd.predicateFormat, PredicateParseError);
  assert.match(`${odd}`, /^<NSComparisonPredicate with no predicateFormat: .+>$/);
  assert.match(inspect(odd), /^NSComparisonPredicate \{[^]*77/);
});

test("canonicalFormat gives what fromCanonical takes", () => {
  const values = [
    9223372036854775807n, -9223372036854775808n, 9007199254740993n, 9007199254740991, 1234567890123456, 5, real(5), real(-0), NaN, Infinity, -Infinity,
    new Date(Date.UTC(2001, 0, 1, 0, 0, 0, 5)), new Uint8Array([0, 1, 255]), "a\0b", "9007199254740993 \" \\", null, true,
    [1, real(1), "x", [2n ** 62n]], { b: 1, "1234567890123456789": "\\\"12345678901234567890", int: { real: 2 ** 70 }, ["__proto__"]: 1 },
  ];
  for (const value of values) {
    const p = NSPredicate.predicateWithFormat("%K == %@", [keyPath("a b"), value]);
    const { format, arguments: args } = p.canonicalFormat;
    const q = NSPredicate.fromCanonical(format, args);
    assert.ok(q.sameTree(p), `${format} ${String(value)}`);
  }
  const big = NSPredicate.predicateWithFormat("a IN %@", [[9223372036854775807n, 9007199254740991, real(2), new Date(1), new Uint8Array([7])]]).canonicalFormat.arguments;
  assert.deepEqual(big, [[9223372036854775807n, 9007199254740991, real(2), date(new Date(1)), new Uint8Array([7])]]);
  const [key, value] = NSPredicate.predicateWithFormat("%K == %@", [keyPath("a b"), { x: 9007199254740992n }]).canonicalFormat.arguments;
  assert.deepEqual(key, keyPath("a b"));
  assert.deepEqual(value, { x: 9007199254740992n });
});

test("withRelease and predicateWithSubstitutionVariables", () => {
  const p = NSPredicate.predicateWithFormat("a == $v AND b == $w");
  const q = p.predicateWithSubstitutionVariables({ v: 1 });
  assert.equal(q.evaluateWithObject({ a: 1, b: 2 }, { w: 2 }), true);
  assert.deepEqual(q.warnings, []);
  const old = (format) => NSPredicate.predicateWithFormat(format, [], { release: "10.4.11" });
  assert.deepEqual(old("a == $v").predicateWithSubstitutionVariables({ v: null }).warnings.map((w) => w.code), [ErrorCode.SUBSTITUTION_UNCONFIRMED]);
  const moved = q.withRelease("15.5");
  assert.notEqual(moved.release, q.release);
  assert.equal(moved.evaluateWithObject({ a: 1, b: 2 }, { w: 2 }), true);
  assert.equal(moved.withRelease("").release, p.release);
  assert.throws(() => p.predicateWithSubstitutionVariables(), TypeError);
  const e = thrown(() => old("-$v == 1").predicateWithSubstitutionVariables({ v: null }));
  assert.ok(e instanceof PredicateParseError);
  assert.equal(e.code, ErrorCode.SUBSTITUTION_CHANGES_ANSWER);
});

test("an id the library has forgotten is retried with the encoding", () => {
  const p = startsWithMac();
  forget(p);
  assert.equal(p.evaluateWithObject(objects[0]), true);
  assert.equal(cached(p), true);
  forget(p);
  assert.deepEqual(p.evaluateMany(objects).map((r) => r.result), [true, false, true]);
  assert.equal(cached(p), true);
});

test("evaluateAll retries only the predicates the library has forgotten", () => {
  const forgotten = [startsWithMac(), NSPredicate.predicateWithFormat("name ENDSWITH 'i'")];
  forget(...forgotten);
  const known = [NSPredicate.predicateWithFormat("name == 'mac mini'"), NSPredicate.predicateWithFormat("name.x == 1")];
  const results = NSPredicate.evaluateAll([forgotten[0], known[0], forgotten[1], known[1]], objects[2]);
  assert.deepEqual(results.map((r) => r.result), [true, true, true, undefined]);
  assert.equal(results[3].error.code, ErrorCode.KEY_OF_VALUE);
});

test("a predicate too long to be remembered is sent as it is", () => {
  const long = "x".repeat(1 << 20);
  const p = NSPredicate.predicateWithFormat("a == %@", [long]);
  assert.equal(cached(p), false);
  assert.equal(p.evaluateWithObject({ a: long }), true);
  assert.deepEqual(p.evaluateMany([{ a: long }, { a: 1 }]).map((r) => r.result), [true, false]);
  assert.deepEqual(NSPredicate.evaluateAll([p, p, startsWithMac()], { a: long, name: "mac" }).map((r) => r.result), [true, true, true]);
});

test("evaluateMany takes iterables, in chunks and in order", () => {
  const p = NSPredicate.predicateWithFormat("a == $v");
  let read = 0;
  function* many() {
    for (let i = 0; i < 9000; i++, read++) yield { a: i % 3 };
  }
  const results = p.evaluateMany(many(), { v: 0 });
  assert.equal(read, 9000);
  assert.equal(results.length, 9000);
  assert.ok(results.every((r, i) => r.result === (i % 3 === 0)));
  const big = p.evaluateMany(new Set([{ a: 1, pad: "y".repeat(600000) }, { a: 2, pad: "y".repeat(600000) }, { a: 1, pad: "y".repeat(2 << 20) }]), { v: 1 });
  assert.deepEqual(big.map((r) => r.result), [true, false, true]);
  assert.deepEqual(p.evaluateMany([]), []);
});

test("an item's error is its own, and a shared one fails the batch", () => {
  const p = NSPredicate.predicateWithFormat("a.b == 1");
  const [good, bad] = p.evaluateMany([{ a: { b: 1 } }, { a: 1 }]);
  assert.equal(good.result, true);
  assert.equal(good.error, null);
  assert.equal(bad.result, undefined);
  assert.equal(bad.error.code, ErrorCode.KEY_OF_VALUE);
  assert.throws(() => p.evaluateMany([1], undefined, { now: "yesterday" }), PredicateParseError);
  assert.throws(() => NSPredicate.evaluateAll([p], 1, undefined, { now: "yesterday" }), PredicateParseError);
});

test("an empty batch has what its items would share checked", () => {
  const p = NSPredicate.predicateWithFormat("a == 1");
  forget(p);
  // it can be written, and nests deeper than the library reads
  let deep = [];
  for (let i = 0; i < 200; i++) deep = [deep];
  for (const run of [
    () => p.evaluateMany([], undefined, { now: "yesterday" }),
    () => p.evaluateMany([], { v: deep }),
    () => NSPredicate.evaluateAll([], 1, undefined, { now: "yesterday" }),
    () => NSPredicate.evaluateAll([], deep),
  ]) {
    const e = thrown(run);
    assert.ok(e instanceof PredicateParseError);
    assert.equal(e.code, ErrorCode.REQUEST_INVALID);
  }
  const [results, counts] = counting(() => {
    _setModuleBytesForTesting(null);
    return [p.evaluateMany([]), NSPredicate.evaluateAll([], 1)];
  });
  assert.deepEqual(results, [[], []]);
  // a new instance doesn't know the predicate, so it is sent too
  assert.equal(counts.calls, 3);
});

test("evaluateMany names the object it can't encode, and lets the caller's own exception through", () => {
  const p = startsWithMac();
  assert.throws(() => p.evaluateMany([{}, {}, { name: () => 1 }]), { name: "TypeError", message: /object 2\["name"\]: / });
  assert.throws(() => p.evaluateMany([{}, { name: 2n ** 63n }]), { name: "RangeError", message: /object 1\["name"\]: / });
  assert.throws(() => p.evaluateMany([{ name: new Date(NaN) }]), { name: "RangeError", message: /object 0\["name"\]: / });
  const own = new TypeError("mine");
  const getter = {
    get name() {
      throw own;
    },
  };
  assert.equal(thrown(() => p.evaluateMany([getter])), own);
  assert.equal(own.message, "mine");
});

test("evaluateMany refuses what isn't a sync iterable", () => {
  const p = startsWithMac();
  async function* later() {
    yield 1;
  }
  assert.throws(() => p.evaluateMany(later()), { name: "TypeError", message: /async/ });
  assert.throws(() => p.evaluateMany({ length: 1 }), TypeError);
  assert.throws(() => p.evaluateMany(), TypeError);
});

test("evaluateAll takes predicates only", () => {
  assert.throws(() => NSPredicate.evaluateAll([startsWithMac(), {}], 1), { name: "TypeError", message: /predicate 1/ });
  assert.deepEqual(NSPredicate.evaluateAll([], 1), []);
});

test("an object that traps the instance inside evaluateMany gets internal-error, and the others their results", () => {
  const p = startsWithMac();
  withSmallMemory(40, () => {
    // larger than the memory, so it has a chunk to itself
    const alone = p.evaluateMany([objects[0], { name: "m".repeat(4 << 20) }, objects[1]]);
    // smaller than a chunk, so it shares one with its neighbors
    const shared = p.evaluateMany([objects[0], { name: "m".repeat(900000) }, objects[1], objects[2]]);
    for (const results of [alone, shared]) {
      assert.equal(results[1].error.code, ErrorCode.INTERNAL_ERROR);
      assert.equal(results[1].error.phase, "internal");
      assert.equal(results[1].result, undefined);
    }
    assert.deepEqual(alone.map((r) => r.result), [true, undefined, false]);
    assert.deepEqual(shared.map((r) => r.result), [true, undefined, false, true]);
    assert.equal(p.evaluateWithObject(objects[0]), true);
  });
});

test("outside a batch a trap is thrown, and evaluateAll gives it to each predicate", () => {
  const p = startsWithMac();
  const huge = { name: "m".repeat(4 << 20) };
  withSmallMemory(40, () => {
    assert.throws(() => p.evaluateWithObject(huge), (e) => !(e instanceof PredicateError) && /trapped/.test(e.message) && e.cause instanceof WebAssembly.RuntimeError);
    const results = NSPredicate.evaluateAll([p, p], huge);
    assert.deepEqual(results.map((r) => r.error.code), [ErrorCode.INTERNAL_ERROR, ErrorCode.INTERNAL_ERROR]);
    assert.equal(p.evaluateWithObject(objects[0]), true);
  });
});

test("an instance that has grown past 256 MiB is replaced", () => {
  const p = startsWithMac();
  assert.equal(p.evaluateWithObject({ name: "m".repeat(1 << 20) }), false);
  assert.equal(cached(p), true);
  assert.equal(p.evaluateWithObject({ name: "mac", other: "m".repeat(140 << 20) }), true);
  assert.equal(cached(p), false);
  assert.equal(p.evaluateWithObject(objects[0]), true);
});

test("evaluateAll refuses what isn't a sync iterable, rather than evaluating nothing", () => {
  const p = startsWithMac();
  async function* later() {
    yield p;
  }
  assert.throws(() => NSPredicate.evaluateAll(later(), objects[0]), { name: "TypeError", message: /async/ });
  for (const wrong of [p, { a: p }, { length: 1, 0: p }, undefined, null, 5]) {
    assert.throws(() => NSPredicate.evaluateAll(wrong, objects[0]), { name: "TypeError", message: /iterable/ });
  }
  assert.equal(NSPredicate.evaluateAll(new Set([p]), objects[0])[0].result, true);
  for (const make of [NSPredicate.predicateWithFormat, NSPredicate.fromCanonical]) {
    for (const wrong of [{ a: 1 }, new Set([1]), 1, null]) assert.throws(() => make.call(NSPredicate, "a == %@", wrong), TypeError);
  }
});

// fromWireDate loads a predicate whose date constants may be finer than a Date holds, as another binding can make them.
function fromWireDate(format, ...dates) {
  const request = JSON.stringify({ format, arguments: dates.map((date) => ({ value: { date } })) });
  return NSPredicate.fromJSON(JSON.parse(callJson("compile", request)).compiled);
}

test("a date finer than a millisecond survives canonicalFormat and fromCanonical", () => {
  for (const text of ["2001-01-01T00:00:00.001500Z", "2001-01-01T00:00:00.123456789Z", "1969-12-31T23:59:59.9999999Z"]) {
    const p = fromWireDate("a == %@ AND b IN %@", text, text);
    const { format, arguments: args } = p.canonicalFormat;
    assert.ok(NSPredicate.fromCanonical(format, args).sameTree(p), text);
    assert.ok(args[0].value instanceof Date);
    assert.equal(args[0].value.toISOString(), `${text.slice(0, 23)}Z`);
  }
  const nested = JSON.parse(callJson("compile", '{"format":"a == %@","arguments":[{"value":[{"dictionary":{"d":{"date":"2001-01-01T00:00:00.000000001Z"}}}]}]}'));
  const p = NSPredicate.fromJSON(nested.compiled);
  assert.ok(NSPredicate.fromCanonical(p.canonicalFormat.format, p.canonicalFormat.arguments).sameTree(p));
});

test("a date that was changed isn't written with the text it came with", () => {
  const p = fromWireDate("a == %@", "2001-01-01T00:00:00.001500Z");
  const written = (value) => NSPredicate.fromCanonical("a == %@", [value]);
  const later = new Date(Date.UTC(2002, 0, 1));
  const changed = p.canonicalFormat.arguments[0];
  changed.value.setTime(later.getTime());
  assert.ok(written(changed).sameTree(written(later)));
  // each call gives its own copy, so the predicate's date is as it was
  assert.ok(written(p.canonicalFormat.arguments[0]).sameTree(p));
});

// counting runs with instances that count: how many were started, and how many calls of the compiled predicates they got.
function counting(run) {
  const { Instance } = WebAssembly;
  const counts = { instances: 0, calls: 0 };
  WebAssembly.Instance = function (module, imports) {
    const { exports } = new Instance(module, imports);
    counts.instances++;
    return {
      exports: {
        ...exports,
        callJson: (...args) => {
          counts.calls++;
          return exports.callJson(...args);
        },
      },
    };
  };
  try {
    return [run(), counts];
  } finally {
    WebAssembly.Instance = Instance;
  }
}

test("what every chunk repeats doesn't count against its size", () => {
  const large = "v".repeat(2 << 20);
  const p = NSPredicate.predicateWithFormat("a == 1 OR $v == 'x'");
  const [many, ofMany] = counting(() => {
    _setModuleBytesForTesting(null);
    return p.evaluateMany(Array.from({ length: 200 }, () => ({ a: 1 })), { v: large });
  });
  assert.equal(many.filter((r) => r.result).length, 200);
  // one call by id, which a new instance has forgotten, and one with the encoding
  assert.equal(ofMany.calls, 2);
  const predicates = Array.from({ length: 100 }, (_, i) => NSPredicate.predicateWithFormat(`a == ${i}`));
  const [all, ofAll] = counting(() => {
    _setModuleBytesForTesting(null);
    return NSPredicate.evaluateAll(predicates, { a: 1, large });
  });
  assert.equal(all.filter((r) => r.result).length, 1);
  assert.equal(ofAll.calls, 2);
});

test("when what a chunk shares is what traps, its items aren't run one at a time", () => {
  const p = NSPredicate.predicateWithFormat("name == $v");
  const large = "m".repeat(4 << 20);
  const many = Array.from({ length: 2000 }, () => ({ name: "x" }));
  const predicates = many.map(() => p);
  for (const run of [() => p.evaluateMany(many, { v: large }), () => NSPredicate.evaluateAll(predicates, { name: large }, { v: "x" })]) {
    const [results, counts] = counting(() => withSmallMemory(40, run));
    assert.equal(results.length, 2000);
    assert.ok(results.every((r) => r.error.code === ErrorCode.INTERNAL_ERROR && r.error.phase === "internal"));
    // the chunk, then the same call with no items: each traps and takes its instance with it
    assert.ok(counts.instances <= 3, `${counts.instances} instances`);
  }
});

test("parse has the warnings of the predicate", () => {
  assert.deepEqual(parsePredicate("size == 10").warnings, NSPredicate.predicateWithFormat("size == 10").warnings);
  assert.deepEqual(parsePredicate("size == 10").warnings.map((w) => w.code), ["bare-word"]);
  assert.deepEqual(parsePredicate("a == 1").warnings, []);
  assert.deepEqual(parsePredicate("a ==").warnings, []);
});

test("half of a surrogate pair is a RangeError that says so", () => {
  const half = "x\ud83d";
  const p = NSPredicate.predicateWithFormat("a == $v");
  for (const [name, use] of [
    ["format", () => NSPredicate.predicateWithFormat(half)],
    ["parse", () => parsePredicate(half)],
    ["argument", () => NSPredicate.predicateWithFormat("a == %@", [half])],
    ["key path", () => NSPredicate.predicateWithFormat("%K == 1", [keyPath(half)])],
    ["object", () => p.evaluateWithObject({ a: half })],
    ["key", () => p.evaluateWithObject({ [half]: 1 })],
    ["variable", () => p.evaluateWithObject({}, { v: half })],
    ["variable name", () => p.evaluateWithObject({}, { [half]: 1 })],
    ["release", () => p.withRelease(half)],
    ["expression", () => NSPredicate.predicateWithValue(true) && NSExpression.expressionForKeyPath(half).expressionValueWithObject({})],
  ]) {
    assert.throws(use, (e) => e instanceof RangeError && /surrogate/.test(e.message), name);
  }
  assert.equal(NSPredicate.predicateWithFormat("a == %@", ["\u{1f600}"]).evaluateWithObject({ a: "\u{1f600}" }), true);
  // a backslash and "ud83d" written out are only text
  assert.equal(NSPredicate.predicateWithFormat("a == %@", ["\\ud83d"]).evaluateWithObject({ a: "\\ud83d" }), true);
});

test("the error of a value that can't be encoded says where it is", () => {
  const p = NSPredicate.predicateWithValue(true);
  const bad = { a: [1, { "b c": new Map() }] };
  const message = "cannot encode an instance of Map";
  for (const [use, where] of [
    [() => p.evaluateWithObject(bad), 'object["a"][1]["b c"]'],
    [() => evaluatePredicate("a == 1", { object: bad }), 'object["a"][1]["b c"]'],
    [() => p.evaluateMany([{}, bad]), 'moof: object 1["a"][1]["b c"]'],
    [() => NSPredicate.evaluateAll([p], bad), 'object["a"][1]["b c"]'],
    [() => p.evaluateWithObject({}, { x: [new Map()] }), 'variables["x"][0]'],
    [() => evaluatePredicate("a == 1", { variables: { x: new Map() } }), 'variables["x"]'],
    [() => NSPredicate.predicateWithFormat("a == %@", [{ k: new Map() }]), 'arguments[0]["k"]'],
  ]) {
    assert.throws(use, { name: "TypeError", message: `${where}: ${message}` });
  }
  assert.throws(() => p.evaluateWithObject(new Map()), { name: "TypeError", message });
});

test("a constant says where its bad value is, and a long path is cut", () => {
  assert.throws(() => NSExpression.expressionForConstantValue({ y: new Map() }), { name: "TypeError", message: 'constantValue["y"]: cannot encode an instance of Map' });
  let deep = new Map();
  for (let i = 0; i < 900; i++) deep = [deep];
  const p = NSPredicate.predicateWithValue(true);
  assert.throws(() => p.evaluateWithObject({ ["k".repeat(1000)]: deep }), { message: `object["${"k".repeat(200)}..."]${"[0]".repeat(6)}...: cannot encode an instance of Map` });
});
