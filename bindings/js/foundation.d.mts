import type { ErrorCode } from "./codes.mjs";
import type {
  AggregateExpression,
  AnyKeyExpression,
  ConditionalExpression,
  ConstantValueExpression,
  EvaluatedObjectExpression,
  FunctionExpression,
  IntersectSetExpression,
  KeyPathExpression,
  MinusSetExpression,
  NSComparisonPredicateModifier,
  NSComparisonPredicateOptions,
  NSCompoundPredicateType,
  NSExpression as AnyExpression,
  NSPredicateOperatorType,
  SubqueryExpression,
  UnionSetExpression,
  VariableExpression,
} from "./view.mjs";

export { ErrorCode } from "./codes.mjs";
export * from "./view.mjs";

/** One of the codes of `ErrorCode`. */
export type Code = (typeof ErrorCode)[keyof typeof ErrorCode];

export interface Warning {
  readonly code: string;
  readonly message: string;
}

export interface PredicateErrorInfo {
  code: string;
  message: string;
  phase?: "request" | "release" | "parse" | "evaluate" | "internal";
  position?: number;
}

export interface ReleaseInfo {
  name: string;
  macos: string;
  build: string;
  channel: "stable" | "rc" | "beta";
  sdk: string;
  deployment_target: string;
  arch: string;
  default: boolean;
}

/** A value forced to encode as a real, so `real(4)` is never read as the integer 4. */
export class Real {
  readonly value: number;
}

/**
A date; a plain `Date` encodes the same way.

One from `canonicalFormat` can stand for a time finer than a millisecond: `value` is then that time cut to the millisecond, and the whole time is what's encoded for as long as `value` isn't changed.
*/
export class DateValue {
  readonly value: Date;
}

/** A key path argument, for `%K`. */
export class KeyPath {
  readonly path: string;
}

/** Integers beyond the signed 64-bit range need a bigint (which must still fit) or real(); an invalid Date or one outside years 0000-9999 throws RangeError. */
export type Value =
  | null
  | undefined
  | boolean
  | number
  | bigint
  | string
  | Date
  | Uint8Array
  | Real
  | Value[]
  | ReadonlySet<Value>
  | { [key: string]: Value };

/** What can be given to be encoded: a `Value`, or an object typed by an interface or a class. One that can't be encoded, such as a class instance or a function, throws TypeError. */
export type Input = Value | object;

export type PredicateArgument = Input | KeyPath;

export interface PredicateParseOptions {
  arguments?: PredicateArgument[];
}

export interface PredicateOptions extends PredicateParseOptions {
  object?: Input;
  /** The values of `$name`, as an object of name to value. */
  variables?: object;
  /** A release name, build or version; the default is the latest stable release, which "" and null also mean. */
  release?: string | null;
  /** What `now()` returns; the default is the current time. */
  now?: Date | string;
  /** The seed of `random()` and `randomn:`, a bigint or a safe integer from 0 to 2^64 - 1, with which they give the same numbers each time; the default is a new one. */
  random?: bigint | number | null;
}

export interface PredicateParseResult {
  ok: boolean;
  error: PredicateErrorInfo | null;
  /** Those that a predicate compiled from the format has, such as bare-word. */
  warnings: Warning[];
}

export interface PredicateResult {
  /** Present when evaluation succeeded. */
  result?: boolean;
  /** Present when it failed. */
  error: PredicateErrorInfo | null;
  warnings: Warning[];
  release?: string;
}

/**
These throw an Error when the WebAssembly module traps (it ran out of memory, say), with the trap as its `cause`. The trapped instance is discarded and the next call starts a fresh one.

A predicate that is wrong is not a throw: it comes back as `error`. Values that can't be encoded throw TypeError or RangeError before the module is called, and options that aren't an object throw TypeError.
*/
export function parsePredicate(format: string, options?: PredicateParseOptions): PredicateParseResult;
export function evaluatePredicate(format: string, options?: PredicateOptions): PredicateResult;
export function releases(): ReleaseInfo[];
export function real(n: number): Real;
export function date(d: Date): DateValue;
export function keyPath(path: string): KeyPath;
/** The raw JSON functions of spec/foundation/wire.md: the request text is passed through untouched and the response text returned. The module has no clock and no source of random numbers, so an evaluate request that calls now() needs `now`, and one that calls random() or randomn: needs `random`. */
export function parsePredicateJson(request: string): string;
export function evaluatePredicateJson(request: string): string;
export function releasesJson(): string;
/** The raw layer of compiled predicates (spec/foundation/wire.md, "Calls on compiled predicates"): the request text is passed through untouched and the response text returned. The module has no clock and no source of random numbers, so an evaluating call whose predicate calls now() needs `now`, and one that calls random() or randomn: needs `random`. */
export function callJson(op: string, request: string): string;

/** An error the library reports, such as for a pattern that isn't a regular expression or a range outside of a string. A failure of the library itself is a plain Error instead. */
export class FoundationError extends Error {
  constructor(code: Code | (string & {}), message: string, details?: { phase?: PredicateErrorInfo["phase"]; values?: Readonly<Record<string, string>> });
  /** A constant of `ErrorCode`, or another string for a code this version doesn't list. */
  readonly code: Code | (string & {});
  readonly phase: PredicateErrorInfo["phase"];
  /** The parts of the message by name, such as ICU's name for what is wrong with a regular expression, as `values.error`. An error of a predicate never has any. */
  readonly values: Readonly<Record<string, string>>;
}

/** An error the library reports for a predicate. A value that can't be encoded is a TypeError or RangeError instead, and a failure of the library itself a plain Error. */
export class PredicateError extends FoundationError {
  constructor(code: Code | (string & {}), message: string, details?: { phase?: PredicateErrorInfo["phase"]; position?: number; warnings?: readonly Warning[]; values?: Readonly<Record<string, string>> });
  /** Where in the format a parse error is, counted in UTF-16 code units as JS strings are indexed. (`parsePredicate()` counts code points.) */
  readonly position: number | undefined;
  /** The warnings of the call that failed. */
  readonly warnings: readonly Warning[];
}

/** A predicate that couldn't be made or read: the phase is "request", "release" or "parse". */
export class PredicateParseError extends PredicateError {}

/** A predicate that couldn't answer: the phase is "evaluate". */
export class PredicateEvaluationError extends PredicateError {}

export interface ReleaseOptions {
  /** The macOS release to behave as, by name, build or version; the default is the latest stable release, which "" and null also mean. */
  release?: string | null;
}

export interface NowOptions {
  /** What `now()` returns, a Date or an RFC 3339 string; the default is the current time. */
  now?: Date | string | null;
  /** The seed of `random()` and `randomn:`, a bigint or a safe integer from 0 to 2^64 - 1, with which they give the same numbers each time; the default is a new one. In a batch each object or predicate has numbers of its own. */
  random?: bigint | number | null;
}

/** A value as the library gives it back, which it also takes. A set is a `Set`: one that an evaluation gives has the library's order, and a constant of an expression that you made has the items as you gave them. An integer is a number where a number holds it exactly (up to 2^53 - 1 either way) and a bigint beyond, a real is a `Real`, a date a `DateValue` (whose `value` is cut to the millisecond) and data a `Uint8Array`. */
export type DecodedValue =
  | null
  | boolean
  | number
  | bigint
  | string
  | Real
  | DateValue
  | Uint8Array
  | DecodedValue[]
  | Set<DecodedValue>
  | { [key: string]: DecodedValue };

/** An argument as `canonicalFormat` gives it, which `fromCanonical` takes back. That of a `%K` is a `KeyPath`. */
export type CanonicalArgument = DecodedValue | KeyPath;

export interface CanonicalFormat {
  format: string;
  arguments: CanonicalArgument[];
}

/**
A compiled NSPredicate, made by predicateWithFormat, predicateWithValue, fromCanonical or fromJSON. It never changes.

One made from a format is an NSComparisonPredicate or an NSCompoundPredicate, which show what it is made of, or for TRUEPREDICATE and FALSEPREDICATE an NSPredicate alone. `instanceof` tells which, and withRelease can change it: Mac OS X 10.4 has two comparisons for a BETWEEN. So what makes a predicate from a format or an encoding is typed as giving an NSPredicate, whichever class it is called on.

The methods throw PredicateParseError or PredicateEvaluationError for what is wrong with a predicate or its evaluation, TypeError or RangeError for a value that can't be encoded, TypeError for options that aren't an object, and a plain Error when the library itself fails (the WebAssembly module traps, say).
*/
export class NSPredicate {
  protected constructor();

  /** `predicateWithFormat:argumentArray:`. Wrap the argument of a `%K` in `keyPath()`. */
  static predicateWithFormat(format: string, argumentArray?: readonly (PredicateArgument | CanonicalArgument)[], options?: ReleaseOptions): NSPredicate;
  /** `predicateWithValue:`, which answers `value` for every object. */
  static predicateWithValue(value: boolean, options?: ReleaseOptions): NSPredicate;
  /** Makes a predicate from what `canonicalFormat` gave. */
  static fromCanonical(format: string, args?: readonly (PredicateArgument | CanonicalArgument)[], options?: ReleaseOptions): NSPredicate;
  /** Loads the string that `toJSON()` returned, checking it. */
  static fromJSON(text: string): NSPredicate;
  /** Evaluates each predicate for one object, as `evaluateDetailed` does, in fewer calls. A predicate's error is in its own result. */
  static evaluateAll(predicates: Iterable<NSPredicate>, object?: Input, substitutionVariables?: object | null, options?: NowOptions): PredicateResult[];

  /** The full name of the macOS release this behaves as. Where another was asked for, `warnings` says so. */
  readonly release: string;
  /** The warnings from making this predicate. */
  readonly warnings: readonly Warning[];
  /** A format and its arguments that `fromCanonical` turns into the same tree for this release. It isn't the text of `predicateFormat`. */
  readonly canonicalFormat: CanonicalFormat;
  /** predicateFormat, the text that NSPredicate has for this on its release. It can't always be parsed back, which `canonicalFormat` can. Throws PredicateParseError for a predicate built from parts that NSPredicate can't have, such as one with an operator number that isn't Apple's. */
  readonly predicateFormat: string;
  /** The warnings about `predicateFormat`: text-unconfirmed where no recording shows that NSPredicate has that text, and text-differs where it is known to have another one. A part of a predicate has the text-differs of the whole one too, and one made from others has theirs. Throws where `predicateFormat` does. */
  readonly predicateFormatWarnings: readonly Warning[];
  /** The warnings about `canonicalFormat`. There is one, canonical-approximate, for a predicate made with an AND or OR of fewer than two subpredicates, which no format has: `canonicalFormat` is then another predicate that gives the same answers. */
  readonly canonicalWarnings: readonly Warning[];
  /** `hash`, by the rule of `equals`: a 64-bit unsigned integer, which is the same in every process. */
  readonly hash: bigint;

  /**
  `evaluateWithObject:substitutionVariables:`. It is bound to the predicate, so `objects.filter(p.evaluateWithObject)` works: the index and the array that an array method passes are ignored.

  Throws PredicateEvaluationError where NSPredicate would raise an exception. `evaluateDetailed` also gives the warnings.
  */
  evaluateWithObject(object?: Input, substitutionVariables?: object | null, options?: NowOptions): boolean;
  evaluateWithObject(object: Input, index: number, array: readonly unknown[]): boolean;
  /** `evaluateWithObject` with the warnings, and with an error returned rather than thrown. */
  evaluateDetailed(object?: Input, substitutionVariables?: object | null, options?: NowOptions): PredicateResult;
  /** Evaluates for each object, as `evaluateDetailed` does, in fewer calls. An object's error is in its own result. */
  evaluateMany(objects: Iterable<Input>, substitutionVariables?: object | null, options?: NowOptions): PredicateResult[];

  /** The predicate as another macOS release reads it; "", null or nothing is the default release. */
  withRelease(release?: string | null): NSPredicate;
  /** `predicateWithSubstitutionVariables:`. */
  predicateWithSubstitutionVariables(substitutionVariables: object): this;

  /** Strict equality: the release, the format and each constant's type count. A predicate made from its parts has no format, so it is compared by its parts and by the release you gave it, and it isn't equal to one from a format. */
  equals(other: unknown): boolean;
  /** `isEqual:`, by which 1 and 1.0 are the same. */
  isEqual(other: NSPredicate): boolean;
  /** Whether the two have the same tree, whatever their releases and formats. */
  sameTree(other: NSPredicate): boolean;

  /** The predicate as a string for `fromJSON`, so `JSON.stringify` writes it as a quoted string. */
  toJSON(): string;
  /** description, which is predicateFormat. One that has none says why. */
  toString(): string;
}

/**
A predicate that compares two expressions, from a format or made here from its parts.

One made from its parts is checked by the library at its first use, which throws PredicateParseError if it can't be a predicate.
*/
export class NSComparisonPredicate extends NSPredicate {
  /** `initWithLeftExpression:rightExpression:modifier:type:options:`. `more` has the release it is for. */
  constructor(
    leftExpression: NSExpression,
    rightExpression: NSExpression,
    modifier: NSComparisonPredicateModifier | (number & {}),
    type: NSPredicateOperatorType | (number & {}),
    options?: NSComparisonPredicateOptions,
    more?: ReleaseOptions,
  );
  /** `predicateWithLeftExpression:rightExpression:modifier:type:options:`. `more` has the release it is for. */
  static predicateWithLeftExpression<T extends NSComparisonPredicate>(
    this: { prototype: T },
    leftExpression: NSExpression,
    rightExpression: NSExpression,
    modifier: NSComparisonPredicateModifier | (number & {}),
    type: NSPredicateOperatorType | (number & {}),
    options?: NSComparisonPredicateOptions,
    more?: ReleaseOptions,
  ): T;

  readonly leftExpression: NSExpression;
  readonly rightExpression: NSExpression;
  readonly comparisonPredicateModifier: NSComparisonPredicateModifier | (number & {});
  readonly predicateOperatorType: NSPredicateOperatorType | (number & {});
  /** The bits of the options, such as `NSCaseInsensitivePredicateOption`. */
  readonly options: NSComparisonPredicateOptions;
}

/**
An AND, OR or NOT of other predicates, from a format or made here from them.

One made from them is checked by the library at its first use, which throws PredicateParseError if it can't be a predicate. It is for the release in the options, whatever the releases of its subpredicates.
*/
export class NSCompoundPredicate extends NSPredicate {
  /** `initWithType:subpredicates:`. */
  constructor(type: NSCompoundPredicateType | (number & {}), subpredicates: Iterable<NSPredicate>, options?: ReleaseOptions);
  /** `andPredicateWithSubpredicates:`. */
  static andPredicateWithSubpredicates<T extends NSCompoundPredicate>(this: { prototype: T }, subpredicates: Iterable<NSPredicate>, options?: ReleaseOptions): T;
  /** `orPredicateWithSubpredicates:`. */
  static orPredicateWithSubpredicates<T extends NSCompoundPredicate>(this: { prototype: T }, subpredicates: Iterable<NSPredicate>, options?: ReleaseOptions): T;
  /** `notPredicateWithSubpredicate:`. */
  static notPredicateWithSubpredicate<T extends NSCompoundPredicate>(this: { prototype: T }, predicate: NSPredicate, options?: ReleaseOptions): T;

  readonly compoundPredicateType: NSCompoundPredicateType | (number & {});
  readonly subpredicates: readonly NSPredicate[];
}

/** What every expression has, whatever its type. It never changes. */
export interface ExpressionMembers {
  /**
  `expressionValueWithObject:context:`, the value for an object. The context has the values of the variables, by name. `options.release` says which release to behave as, whatever the release that the expression was read for.

  Throws PredicateEvaluationError where NSExpression would raise an exception, and PredicateParseError for an expression that can't be.
  */
  expressionValueWithObject(object?: Input, context?: object | null, options?: NowOptions & ReleaseOptions): DecodedValue;
  /** Strict equality: 1, `real(1)` and true are three constants. */
  equals(other: unknown): boolean;
  /** `hash`, by the rule of `equals`: a 64-bit unsigned integer, which is the same in every process. */
  readonly hash: bigint;
  /** The view of the expression (spec/foundation/wire.md, "Views"), so `JSON.stringify` writes it as a quoted string. Nothing loads it back. */
  toJSON(): string;
  /** The warnings about `toString()`, which is the description: text-unconfirmed where no recording shows that NSExpression has that text, and text-differs where it is known to have another one. Throws PredicateParseError for an expression that NSExpression can't have. */
  readonly predicateFormatWarnings: readonly Warning[];
  /** description, the text that NSExpression has on the release that the expression was read for, or the default one for one made from parts. One that has none says why. */
  toString(): string;
}

export type NSExpression = AnyExpression;

/** The class of the expressions. It has the methods that make one, and is there for `instanceof`. */
export const NSExpression: (abstract new (...args: never) => NSExpression) & {
  readonly prototype: NSExpression;
  /** `expressionWithFormat:argumentArray:`, an expression such as `a.b + 1`. Throws PredicateParseError if it doesn't parse, or if it is a predicate such as `a == 1`. */
  expressionWithFormat(format: string, argumentArray?: readonly (PredicateArgument | CanonicalArgument)[], options?: ReleaseOptions): NSExpression;
  /** `expressionForConstantValue:`. The value is taken as it is now, so changing it later changes nothing here. */
  expressionForConstantValue(value: Input): ConstantValueExpression;
  /** `expressionForEvaluatedObject`, which is SELF in a format. */
  expressionForEvaluatedObject(): EvaluatedObjectExpression;
  /** `expressionForVariable:`, whose name has no $. */
  expressionForVariable(string: string): VariableExpression;
  /** `expressionForKeyPath:`. */
  expressionForKeyPath(keyPath: string): KeyPathExpression;
  /** `expressionForFunction:arguments:`, a function of NSPredicate's own such as `add:to:`. */
  expressionForFunction(name: string, args: Iterable<NSExpression>): FunctionExpression;
  /** `expressionForFunction:selectorName:arguments:`, which calls a method of the target. It can be `valueForKeyPath:`, to read a key path from any expression. */
  expressionForFunction(target: NSExpression, selectorName: string, args: Iterable<NSExpression>): FunctionExpression;
  /** `expressionForAggregate:`, a list such as {a, b, 1}. */
  expressionForAggregate(subexpressions: Iterable<NSExpression>): AggregateExpression;
  /** `expressionForSubquery:usingIteratorVariable:predicate:`. The predicate is for the release of the one that this ends up in, whatever its own. */
  expressionForSubquery(expression: NSExpression, iteratorVariable: string, predicate: NSPredicate): SubqueryExpression;
  /** `expressionForUnionSet:with:`. */
  expressionForUnionSet(left: NSExpression, right: NSExpression): UnionSetExpression;
  /** `expressionForIntersectSet:with:`. */
  expressionForIntersectSet(left: NSExpression, right: NSExpression): IntersectSetExpression;
  /** `expressionForMinusSet:with:`. */
  expressionForMinusSet(left: NSExpression, right: NSExpression): MinusSetExpression;
  /** `expressionForConditional:trueExpression:falseExpression:`. Apple added it in Mac OS X 10.11, and a predicate for an older release than 10.6 raises constructor-unavailable. The predicate is for the release of the one that this ends up in, whatever its own. */
  expressionForConditional(predicate: NSPredicate, trueExpression: NSExpression, falseExpression: NSExpression): ConditionalExpression;
  /** `expressionForAnyKey`. It is for searches with Spotlight, and can't be evaluated. */
  expressionForAnyKey(): AnyKeyExpression;
};

// Regular expressions and strings. A JS string is indexed in UTF-16 code units, as an NSString is, so a range is one of the string's own: `s.slice(range.location, range.location + range.length)` is its text.

/** A part of a string: where it starts and how long it is, both in UTF-16 code units. */
export interface NSRange {
  readonly location: number;
  readonly length: number;
}

/** The location of a range that isn't there. Apple's is larger, but a number here only holds integers exactly up to this. */
export declare const NSNotFound: number;

export declare const NSRegularExpressionCaseInsensitive: 1;
export declare const NSRegularExpressionAllowCommentsAndWhitespace: 2;
export declare const NSRegularExpressionIgnoreMetacharacters: 4;
export declare const NSRegularExpressionDotMatchesLineSeparators: 8;
export declare const NSRegularExpressionAnchorsMatchLines: 16;
export declare const NSRegularExpressionUseUnixLineSeparators: 32;
export declare const NSRegularExpressionUseUnicodeWordBoundaries: 64;
export declare const NSRegularExpressionOptions: {
  readonly NSRegularExpressionCaseInsensitive: 1;
  readonly NSRegularExpressionAllowCommentsAndWhitespace: 2;
  readonly NSRegularExpressionIgnoreMetacharacters: 4;
  readonly NSRegularExpressionDotMatchesLineSeparators: 8;
  readonly NSRegularExpressionAnchorsMatchLines: 16;
  readonly NSRegularExpressionUseUnixLineSeparators: 32;
  readonly NSRegularExpressionUseUnicodeWordBoundaries: 64;
};
/** The bits of the options of a pattern, joined with `|`. */
export type NSRegularExpressionOptions = number;

export declare const NSMatchingAnchored: 4;
/** Lookahead and `\b` can see past the end of the range. Lookbehind sees what is before it either way. */
export declare const NSMatchingWithTransparentBounds: 8;
export declare const NSMatchingWithoutAnchoringBounds: 16;
export declare const NSMatchingOptions: {
  readonly NSMatchingAnchored: 4;
  readonly NSMatchingWithTransparentBounds: 8;
  readonly NSMatchingWithoutAnchoringBounds: 16;
};
/** The bits of the options of one search, joined with `|`. */
export type NSMatchingOptions = number;

export declare const NSCaseInsensitiveSearch: 1;
export declare const NSLiteralSearch: 2;
/** It has no effect in `compare`, as on a Mac. */
export declare const NSBackwardsSearch: 4;
/** It has no effect in `compare`, as on a Mac. */
export declare const NSAnchoredSearch: 8;
export declare const NSNumericSearch: 64;
export declare const NSDiacriticInsensitiveSearch: 128;
export declare const NSWidthInsensitiveSearch: 256;
export declare const NSForcedOrderingSearch: 512;
/** It has no effect in `compare`, as on a Mac. */
export declare const NSRegularExpressionSearch: 1024;
export declare const NSStringCompareOptions: {
  readonly NSCaseInsensitiveSearch: 1;
  readonly NSLiteralSearch: 2;
  readonly NSBackwardsSearch: 4;
  readonly NSAnchoredSearch: 8;
  readonly NSNumericSearch: 64;
  readonly NSDiacriticInsensitiveSearch: 128;
  readonly NSWidthInsensitiveSearch: 256;
  readonly NSForcedOrderingSearch: 512;
  readonly NSRegularExpressionSearch: 1024;
};
/** The bits of the options of a comparison, joined with `|`. */
export type NSStringCompareOptions = number;

export declare const NSOrderedAscending: -1;
export declare const NSOrderedSame: 0;
export declare const NSOrderedDescending: 1;
export declare const NSComparisonResult: {
  readonly NSOrderedAscending: -1;
  readonly NSOrderedSame: 0;
  readonly NSOrderedDescending: 1;
};
export type NSComparisonResult = -1 | 0 | 1;

/**
`compare:options:`, or `compare:options:range:` with a range, which is the part of `a` that is compared with all of `b`.

Throws FoundationError for options that don't exist and for a range outside of `a`, where NSString raises an exception.
*/
export function compare(a: string, b: string, options?: NSStringCompareOptions, range?: NSRange | null): NSComparisonResult;

/** One match of a regular expression. */
export class NSTextCheckingResult {
  private constructor();
  /** `range`, that of the whole match. */
  readonly range: NSRange;
  /** `numberOfRanges`: one for the whole match and one for each group. */
  readonly numberOfRanges: number;
  /** `rangeAtIndex:`, the range of a group, and of the whole match for 0. The location is NSNotFound for a group that took no part. Throws RangeError for an index that there is no range for. */
  rangeAtIndex(index: number): NSRange;
  /** `rangeWithName:`, the range of the group with that name. The location is NSNotFound if there is no such group, or if it took no part. */
  rangeWithName(name: string): NSRange;
  /** The text of a group, by its number or its name, and of the whole match without one. It is null for a group that took no part and for one that the pattern doesn't have. It is an extra, which Apple's doesn't have. */
  text(group?: number | string): string | null;
  /** The ranges, and the number of the group of each name if the pattern has names, which is also what printing a result shows. */
  toJSON(): { ranges: NSRange[]; names?: Record<string, number> };
}

/**
A pattern that has been checked. It never changes. The patterns and templates are those of ICU, as on macOS 27.3.

A method takes the whole string, or the part of it that a range names. It throws FoundationError for a range outside of the string, where Apple's raises an exception, TypeError for an argument of the wrong type, and a plain Error when the library itself fails.
*/
export class NSRegularExpression {
  /** `initWithPattern:options:error:`. A pattern that isn't a regular expression throws FoundationError with the code regex-invalid. */
  constructor(pattern: string, options?: NSRegularExpressionOptions);
  /** `regularExpressionWithPattern:options:error:`. */
  static regularExpressionWithPattern(pattern: string, options?: NSRegularExpressionOptions): NSRegularExpression;
  /** `escapedPatternForString:`, a pattern that matches the string itself. */
  static escapedPatternForString(string: string): string;
  /** `escapedTemplateForString:`, a template that puts in the string itself. */
  static escapedTemplateForString(string: string): string;

  readonly pattern: string;
  readonly options: NSRegularExpressionOptions;
  readonly numberOfCaptureGroups: number;

  /** `matchesInString:options:range:`, every match from the first to the last. */
  matchesInString(string: string, options?: NSMatchingOptions, range?: NSRange | null): NSTextCheckingResult[];
  /** `firstMatchInString:options:range:`. Null if nothing matches. */
  firstMatchInString(string: string, options?: NSMatchingOptions, range?: NSRange | null): NSTextCheckingResult | null;
  /** `rangeOfFirstMatchInString:options:range:`. The location is NSNotFound if nothing matches. */
  rangeOfFirstMatchInString(string: string, options?: NSMatchingOptions, range?: NSRange | null): NSRange;
  /** `numberOfMatchesInString:options:range:`. */
  numberOfMatchesInString(string: string, options?: NSMatchingOptions, range?: NSRange | null): number;
  /** `stringByReplacingMatchesInString:options:range:withTemplate:`. In a template $1 is the text of the first group, and \ takes the next character as it is. */
  stringByReplacingMatchesInString(string: string, options: NSMatchingOptions | undefined, range: NSRange | null | undefined, template: string): string;
  /** `replacementStringForResult:inString:offset:template:`, the template filled in for one match. The offset is added to the positions of the result. */
  replacementStringForResult(result: NSTextCheckingResult, string: string, offset: number, template: string): string;
  /** What printing an expression shows. */
  toJSON(): { pattern: string; options: NSRegularExpressionOptions };
}
