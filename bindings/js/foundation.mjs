import { ErrorCode } from "./codes.mjs";
import { connect, notAnIndex, normalDate, optionsOf, randomMember, seeder, unseeded, variablesMember } from "./compiled.mjs";
import { PredicateParseError } from "./errors.mjs";
import { call, glue } from "./module.mjs";

export { ErrorCode } from "./codes.mjs";
export { FoundationError, PredicateError, PredicateParseError, PredicateEvaluationError } from "./errors.mjs";
export { _setModuleBytesForTesting } from "./module.mjs";
export { NSPredicate } from "./compiled.mjs";
export { NSComparisonPredicate, NSCompoundPredicate, NSExpression } from "./nodes.mjs";
export * from "./view.mjs";
export * from "./strings.mjs";

/** parsePredicateJson takes a request as spec/foundation/wire.md describes it and returns the response text. The request is passed through untouched. */
export function parsePredicateJson(request) {
  return call("parse", glue.parseJson, request);
}

/** evaluatePredicateJson is parsePredicateJson for evaluation. The module has no clock and no source of random numbers, so a request that calls now() needs `now`, and one that calls random() or randomn: needs `random`. */
export function evaluatePredicateJson(request) {
  return call("evaluate", glue.evaluateJson, request);
}

/** callJson is the raw layer of compiled predicates: it makes the call op names with its request's text and returns the response text (spec/foundation/wire.md, "Calls on compiled predicates"). */
export function callJson(op, request) {
  return call("call", glue.callJson, op, request);
}

/** releasesJson returns the releases response text. */
export function releasesJson() {
  return call("releases", glue.releasesJson);
}

const I64_MIN = -(2n ** 63n);
const I64_MAX = 2n ** 63n - 1n;

export class Real {
  constructor(value) {
    this.value = value;
  }
}

export class DateValue {
  constructor(value) {
    this.value = value;
  }
}

export class KeyPath {
  constructor(path) {
    this.path = path;
  }
}

// A date the library gave can be finer than a Date holds. Its text is kept, to be written as it came for as long as the Date isn't changed.
const exactDates = new WeakMap();

function wireDate(text) {
  const time = new Date(normalDate(text).replace(/(\.\d{3})\d+Z$/, "$1Z"));
  // Date reads some years of other than four digits and not others, and none of them can be written back
  if (!/^\d{4}-/.test(text) || Number.isNaN(time.getTime())) {
    throw new PredicateParseError(ErrorCode.VIEW_INVALID, `a date can't be read, as the years of one are 0000 to 9999: ${text.slice(0, 64)}`, { phase: "request" });
  }
  const wrapped = new DateValue(time);
  // one that dateText wouldn't write the same, as one with an offset or finer than a Date holds, keeps its text
  if (time.toISOString().replace(/\.000Z$/, "Z").replace(/(\.\d*?)0+Z$/, "$1Z") !== text) exactDates.set(wrapped, { time: time.getTime(), text });
  return wrapped;
}

export function real(n) {
  if (typeof n !== "number") throw new TypeError("real() takes a number");
  return new Real(n);
}

export function date(d) {
  if (!(d instanceof Date)) throw new TypeError("date() takes a Date");
  return new DateValue(d);
}

export function keyPath(path) {
  if (typeof path !== "string") throw new TypeError("keyPath() takes a string");
  return new KeyPath(path);
}

// The errors the encoder itself has raised, which evaluateMany tells from an exception thrown by the caller's own code.
const refusals = new WeakSet();

function refusal(Kind, message) {
  const error = new Kind(message);
  refusals.add(error);
  return error;
}

// The text of a string. JSON.stringify writes half of a surrogate pair as an escape, which the library can't read, so it is refused here, where it can be named.
function quote(s) {
  const text = JSON.stringify(s);
  if (text.includes("\\ud") && /\p{Surrogate}/u.test(s)) throw refusal(RangeError, "a string holds half of a surrogate pair, which isn't valid Unicode");
  return text;
}

// The text of a real as spec/foundation/wire.md writes it: JS's shortest round-trip decimal matches Go's, bar the names for NaN and infinity and the sign of zero.
function realText(n) {
  if (Number.isNaN(n)) return "NaN";
  if (n === Infinity) return "+Inf";
  if (n === -Infinity) return "-Inf";
  if (Object.is(n, -0)) return "-0";
  return String(n);
}

// RFC 3339 in UTC, with only as many fractional digits as are needed. A Date holds whole milliseconds.
function dateText(d) {
  if (Number.isNaN(d.getTime())) throw refusal(RangeError, "invalid Date");
  const year = d.getUTCFullYear();
  if (year < 0 || year > 9999) throw refusal(RangeError, "Date year outside 0000-9999");
  return d.toISOString().replace(/\.000Z$/, "Z").replace(/(\.\d*?)0+Z$/, "$1Z");
}

// encode is the JSON text of a value. It writes the text as it goes: integers beyond 2^53 can't pass through JSON.stringify, and building a tree to write afterward costs more than the rest of a compiled evaluate. With sorted, the keys of dictionaries are in the order the library writes them, so that equal values have the same text.
function encode(v, sorted = false) {
  if (v === null || v === undefined) return "null";
  switch (typeof v) {
    case "boolean":
      return String(v);
    case "string":
      return quote(v);
    case "number":
      // a safe integer prints as itself; a larger one needs BigInt for all of its digits
      if (Number.isSafeInteger(v)) return String(v);
      if (Number.isInteger(v) && v >= -(2 ** 63) && v < 2 ** 63) return String(BigInt(v));
      return `{"real":"${realText(v)}"}`;
    case "bigint":
      if (v < I64_MIN || v > I64_MAX) throw refusal(RangeError, "bigint outside the signed 64-bit range");
      return String(v);
    case "object":
      break;
    default:
      throw refusal(TypeError, `cannot encode a value of type ${typeof v}`);
  }
  if (v instanceof Real) return `{"real":"${realText(v.value)}"}`;
  if (v instanceof DateValue) {
    const exact = exactDates.get(v);
    return `{"date":"${exact?.time === v.value.getTime() ? exact.text : dateText(v.value)}"}`;
  }
  if (v instanceof Date) return `{"date":"${dateText(v)}"}`;
  if (v instanceof Uint8Array) return `{"data":"${Buffer.from(v.buffer, v.byteOffset, v.byteLength).toString("base64")}"}`;
  if (Array.isArray(v)) return `[${Array.from(v, (item) => encode(item, sorted)).join(",")}]`;
  if (v instanceof Set) return `{"set":[${Array.from(v, (item) => encode(item, sorted)).join(",")}]}`;
  const proto = Object.getPrototypeOf(v);
  if (proto === Object.prototype || proto === null) return `{"dictionary":${encodeMembers(v, sorted)}}`;
  throw refusal(TypeError, `cannot encode an instance of ${v.constructor?.name ?? "an unknown class"}`);
}

// encodeAt is encode, with an error of the encoder's own saying where in the value it is, after the name of the value. Without `always` the name is only there for something inside of the value.
function encodeAt(v, name, always = false, sorted = false) {
  try {
    return encode(v, sorted);
  } catch (e) {
    if (!refusals.has(e)) throw e;
    const path = pathToBad(v);
    if (path === "" && !always) throw e;
    const placed = refusal(e.constructor, `${name}${path}: ${e.message}`);
    placed.cause = e;
    throw placed;
  }
}

// How much of a path an error shows, as in Go: a value can be very deep, and a key of any length.
const MAX_STEPS = 7;
const MAX_TEXT = 200;

// s, or its beginning if it is longer than MAX_TEXT bytes of UTF-8.
function cut(s) {
  if (Buffer.byteLength(s) <= MAX_TEXT) return s;
  let bytes = 0;
  let end = 0;
  for (const c of s) {
    bytes += Buffer.byteLength(c);
    if (bytes > MAX_TEXT) break;
    end += c.length;
  }
  return `${s.slice(0, end)}...`;
}

// The keys and indexes that lead to the first value that can't be encoded, such as ["a"][0]. It is only worked out once encoding has failed.
function pathToBad(value) {
  const refused = (v) => {
    try {
      encode(v);
      return false;
    } catch (e) {
      return refusals.has(e);
    }
  };
  let path = "";
  for (let step = 0; ; step++) {
    const isArray = Array.isArray(value);
    const proto = typeof value === "object" && value !== null ? Object.getPrototypeOf(value) : undefined;
    if (!isArray && proto !== Object.prototype && proto !== null) return path;
    if (step === MAX_STEPS) return `${path}...`;
    const key = (isArray ? Array.from(value.keys()) : Object.keys(value)).find((k) => refused(value[k]));
    if (key === undefined) return path;
    path += `[${JSON.stringify(isArray ? key : cut(key))}]`;
    value = value[key];
  }
}

// byCodePoint orders strings by their code points, which is also the order of their UTF-8 bytes. JS orders them by UTF-16 units, which has those past U+FFFF before U+E000.
function byCodePoint(a, b) {
  const length = Math.min(a.length, b.length);
  for (let i = 0; i < length; i++) {
    const [x, y] = [a.charCodeAt(i), b.charCodeAt(i)];
    if (x === y) continue;
    const surrogate = (unit) => unit >= 0xd800 && unit <= 0xdfff;
    return surrogate(x) === surrogate(y) ? x - y : surrogate(x) ? 1 : -1;
  }
  return a.length - b.length;
}

// The JSON object of an object's own keys, each with its value encoded.
function encodeMembers(object, sorted) {
  let members = "";
  const keys = Object.keys(object);
  if (sorted) keys.sort(byCodePoint);
  for (const key of keys) members += `${members === "" ? "" : ","}${quote(key)}:${encode(object[key], sorted)}`;
  return `{${members}}`;
}

function encodeArguments(args) {
  if (!Array.isArray(args)) throw new TypeError("the arguments of a format must be an array");
  return `[${args.map((a, i) => (a instanceof KeyPath ? `{"keypath":${quote(a.path)}}` : `{"value":${encodeAt(a, `arguments[${i}]`, true)}}`)).join(",")}]`;
}

function request(format, options, extra) {
  if (typeof format !== "string") throw new TypeError("format must be a string");
  const fields = [`"format":${quote(format)}`];
  if (options.arguments !== undefined) fields.push(`"arguments":${encodeArguments(options.arguments)}`);
  return `{${fields.concat(extra).join(",")}}`;
}

export function parsePredicate(format, options) {
  const response = JSON.parse(parsePredicateJson(request(format, optionsOf(notAnIndex(options)), [])));
  return { ok: response.error === undefined, error: response.error ?? null, warnings: response.warnings ?? [] };
}

export function evaluatePredicate(format, given) {
  const options = optionsOf(notAnIndex(given));
  const extra = [];
  if (options.object !== undefined) extra.push(`"object":${encodeAt(options.object, "object")}`);
  if (options.variables !== undefined && options.variables !== null) {
    // the encoder would refuse a Map as a value, which says less than that variables are an object
    if (options.variables instanceof Map) throw new TypeError("variables must be an object of name to value");
    extra.push(variablesMember(options.variables, "variables").slice(1));
  }
  // An empty or null release is the default, as in the other bindings; the raw JSON functions still reject "".
  if (options.release !== undefined && options.release !== null && options.release !== "") extra.push(`"release":${quote(options.release)}`);
  // wasm32-unknown-unknown has no clock, so now is always supplied.
  const now = options.now ?? new Date();
  extra.push(`"now":${quote(now instanceof Date ? dateText(now) : now)}`);
  const evaluate = (seed) => JSON.parse(evaluatePredicateJson(request(format, options, seed === undefined ? extra : [...extra, randomMember(seed).slice(1)])));
  // A format that says random is sent a seed at once, which does no harm if it turns out not to need one.
  const response = seeder(options)(evaluate, unseeded, /random/i.test(format));
  return {
    result: response.result,
    error: response.error ?? null,
    warnings: response.warnings ?? [],
    release: response.release,
  };
}

export function releases() {
  return JSON.parse(releasesJson());
}

connect({ callJson, request, quote, dateText, wireDate, real, keyPath, encodeText: encode, encodeAt, pathToBad, byCodePoint, isRefusal: (e) => refusals.has(e) });
