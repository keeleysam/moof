// NSRegularExpression and NSString's compare:options:, over the calls of spec/foundation/wire.md, "Regular expressions and strings". A JS string is indexed in UTF-16 units as an NSString is, so the ranges here are its own positions.
import { ErrorCode } from "./codes.mjs";
import { FoundationError } from "./errors.mjs";
import { call, glue, testing } from "./module.mjs";

export const NSNotFound = Number.MAX_SAFE_INTEGER;

export const NSRegularExpressionCaseInsensitive = 1;
export const NSRegularExpressionAllowCommentsAndWhitespace = 2;
export const NSRegularExpressionIgnoreMetacharacters = 4;
export const NSRegularExpressionDotMatchesLineSeparators = 8;
export const NSRegularExpressionAnchorsMatchLines = 16;
export const NSRegularExpressionUseUnixLineSeparators = 32;
export const NSRegularExpressionUseUnicodeWordBoundaries = 64;
export const NSRegularExpressionOptions = Object.freeze({
  NSRegularExpressionCaseInsensitive,
  NSRegularExpressionAllowCommentsAndWhitespace,
  NSRegularExpressionIgnoreMetacharacters,
  NSRegularExpressionDotMatchesLineSeparators,
  NSRegularExpressionAnchorsMatchLines,
  NSRegularExpressionUseUnixLineSeparators,
  NSRegularExpressionUseUnicodeWordBoundaries,
});

// The two that are about reporting progress to a block aren't here.
export const NSMatchingAnchored = 4;
export const NSMatchingWithTransparentBounds = 8;
export const NSMatchingWithoutAnchoringBounds = 16;
export const NSMatchingOptions = Object.freeze({
  NSMatchingAnchored,
  NSMatchingWithTransparentBounds,
  NSMatchingWithoutAnchoringBounds,
});

export const NSCaseInsensitiveSearch = 1;
export const NSLiteralSearch = 2;
export const NSBackwardsSearch = 4;
export const NSAnchoredSearch = 8;
export const NSNumericSearch = 64;
export const NSDiacriticInsensitiveSearch = 128;
export const NSWidthInsensitiveSearch = 256;
export const NSForcedOrderingSearch = 512;
export const NSRegularExpressionSearch = 1024;
export const NSStringCompareOptions = Object.freeze({
  NSCaseInsensitiveSearch,
  NSLiteralSearch,
  NSBackwardsSearch,
  NSAnchoredSearch,
  NSNumericSearch,
  NSDiacriticInsensitiveSearch,
  NSWidthInsensitiveSearch,
  NSForcedOrderingSearch,
  NSRegularExpressionSearch,
});

export const NSOrderedAscending = -1;
export const NSOrderedSame = 0;
export const NSOrderedDescending = 1;
export const NSComparisonResult = Object.freeze({
  NSOrderedAscending,
  NSOrderedSame,
  NSOrderedDescending,
});

function string(name, value) {
  if (typeof value !== "string") throw new TypeError(`${name} must be a string`);
  return value;
}

function integer(name, value) {
  if (!Number.isSafeInteger(value)) throw new TypeError(`${name} must be an integer`);
  return value;
}

// Options are an NSUInteger, so a negative number is the bits of its two's complement, and the library says which of them it doesn't know.
function optionBits(name, value) {
  integer(name, value);
  return value < 0 ? BigInt.asUintN(64, BigInt(value)) : value;
}

// The member for a range, which there is none for where it is the whole string.
function wireRange(range) {
  if (range === undefined || range === null) return undefined;
  if (typeof range !== "object") throw new TypeError("a range must be an object, such as { location: 0, length: 4 }");
  return [integer("range.location", range.location), integer("range.length", range.length)];
}

// JSON.stringify writes half of a surrogate pair as an escape, which these calls read. It can't write a BigInt, so the members are put together here.
function requestText(request) {
  const members = Object.entries(request).filter(([, value]) => value !== undefined);
  return `{${members.map(([name, value]) => `"${name}":${typeof value === "bigint" ? value : JSON.stringify(value)}`).join(",")}}`;
}

function send(op, request) {
  const response = JSON.parse(call("call", glue.callJson, op, requestText(request)));
  const error = response.error;
  if (error === undefined) return response;
  if (error.code === ErrorCode.INTERNAL_ERROR) throw new Error(`moof: ${error.message}`);
  throw new FoundationError(error.code, error.message, error);
}

/** compare:options:, or compare:options:range: with a range, which is the part of `a` that is compared with all of `b`. */
export function compare(a, b, options = 0, range) {
  return send("string_compare", { a: string("a", a), b: string("b", b), options: optionBits("options", options), range: wireRange(range) }).result;
}

const notFound = Object.freeze({ location: NSNotFound, length: 0 });

// What only this module can make a result with.
const made = Symbol("made");

const inspectSymbol = Symbol.for("nodejs.util.inspect.custom");

// Prints an object as its class and what toJSON() gives. That is only a few levels deep, so all of it is shown.
function inspectJSON(object, depth, options, inspect) {
  const name = object.constructor.name;
  return depth < 0 ? `[${name}]` : `${name} ${inspect(object.toJSON(), { ...options, depth: null })}`;
}

// Without an own property deepStrictEqual would find any two of a class equal, since all that they have is private.
function withIdentity(object, identity) {
  Object.defineProperty(object, "strictIdentity", { get: identity, enumerable: true });
}

// reads the flat list of a result, for replacementStringForResult
let rangesOf;

export class NSTextCheckingResult {
  // a location and a length for the match and then for each group, with -1 as the location of a group that took no part
  #ranges;
  #names;
  #string;

  constructor(token, ranges, names, matched) {
    if (token !== made) throw new TypeError("an NSTextCheckingResult comes from an NSRegularExpression");
    this.#ranges = ranges;
    this.#names = names;
    this.#string = matched;
    withIdentity(this, NSTextCheckingResult.#identity);
  }

  static #identity() {
    return JSON.stringify(this.toJSON());
  }

  // the ranges, and the number of the group of each name if the expression has names
  toJSON() {
    const ranges = Array.from({ length: this.numberOfRanges }, (_, i) => this.rangeAtIndex(i));
    return Object.keys(this.#names).length === 0 ? { ranges } : { ranges, names: { ...this.#names } };
  }

  [inspectSymbol](depth, options, inspect) {
    return inspectJSON(this, depth, options, inspect);
  }

  get range() {
    return this.rangeAtIndex(0);
  }

  get numberOfRanges() {
    return this.#ranges.length / 2;
  }

  rangeAtIndex(index) {
    if (!Number.isInteger(index) || index < 0 || index >= this.numberOfRanges) throw new RangeError(`rangeAtIndex(${index}) of a result with ${this.numberOfRanges} ranges`);
    const location = this.#ranges[2 * index];
    return location < 0 ? notFound : Object.freeze({ location, length: this.#ranges[2 * index + 1] });
  }

  rangeWithName(name) {
    return Object.hasOwn(this.#names, string("name", name)) ? this.rangeAtIndex(this.#names[name]) : notFound;
  }

  text(group = 0) {
    const index = typeof group === "string" ? (Object.hasOwn(this.#names, group) ? this.#names[group] : -1) : integer("group", group);
    if (index < 0 || index >= this.numberOfRanges || this.#ranges[2 * index] < 0) return null;
    const location = this.#ranges[2 * index];
    return this.#string.slice(location, location + this.#ranges[2 * index + 1]);
  }

  static {
    rangesOf = (result) => {
      if (!(result instanceof NSTextCheckingResult)) throw new TypeError("result must be an NSTextCheckingResult");
      return result.#ranges;
    };
  }
}

export class NSRegularExpression {
  #pattern;
  #options;
  #groups;
  #names;

  constructor(pattern, options = 0) {
    const info = send("regex_info", { pattern: string("pattern", pattern), options: optionBits("options", options) });
    this.#pattern = pattern;
    this.#options = options;
    this.#groups = info.groups;
    this.#names = info.names;
    withIdentity(this, NSRegularExpression.#identity);
  }

  static #identity() {
    return JSON.stringify(this.toJSON());
  }

  toJSON() {
    return { pattern: this.#pattern, options: this.#options };
  }

  [inspectSymbol](depth, options, inspect) {
    return inspectJSON(this, depth, options, inspect);
  }

  static regularExpressionWithPattern(pattern, options) {
    return new NSRegularExpression(pattern, options);
  }

  static escapedPatternForString(s) {
    return send("regex_escape", { string: string("string", s) }).string;
  }

  static escapedTemplateForString(s) {
    return send("regex_escape", { string: string("string", s), template: true }).string;
  }

  get pattern() {
    return this.#pattern;
  }

  get options() {
    return this.#options;
  }

  get numberOfCaptureGroups() {
    return this.#groups;
  }

  static {
    // a result with these ranges, as if this expression had matched the string
    testing.result = (expression, ranges, s) => new NSTextCheckingResult(made, ranges, expression.#names, s);
    testing.names = (expression) => expression.#names;
  }

  #request(s, options, range) {
    return { pattern: this.#pattern, options: this.#options, string: string("string", s), matchingOptions: optionBits("options", options), range: wireRange(range) };
  }

  #matches(s, options, range, limit) {
    const { matches } = send("regex_matches", { ...this.#request(s, options, range), limit });
    return matches.map((ranges) => new NSTextCheckingResult(made, ranges, this.#names, s));
  }

  matchesInString(s, options = 0, range) {
    return this.#matches(s, options, range);
  }

  firstMatchInString(s, options = 0, range) {
    return this.#matches(s, options, range, 1)[0] ?? null;
  }

  rangeOfFirstMatchInString(s, options = 0, range) {
    return this.firstMatchInString(s, options, range)?.range ?? notFound;
  }

  numberOfMatchesInString(s, options = 0, range) {
    return send("regex_count", this.#request(s, options, range)).count;
  }

  stringByReplacingMatchesInString(s, options, range, template) {
    return send("regex_replace", { ...this.#request(s, options ?? 0, range), template: string("template", template) }).string;
  }

  replacementStringForResult(result, s, offset, template) {
    const match = rangesOf(result);
    return send("regex_replacement", { pattern: this.#pattern, options: this.#options, string: string("string", s), match, offset: integer("offset", offset), template: string("template", template) }).string;
  }
}
