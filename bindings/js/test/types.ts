// A test of foundation.d.mts, checked by tsc and never run: see tsconfig.json beside it. A line under @ts-expect-error must not compile.
import { NSPredicate, PredicateError, PredicateParseError, PredicateEvaluationError, ErrorCode, keyPath, real, parsePredicate, evaluatePredicate, type CanonicalFormat, type PredicateResult, type Code } from "../foundation.mjs";
import {
  NSAggregateExpressionType,
  NSAndPredicateType,
  NSCaseInsensitivePredicateOption,
  NSComparisonPredicate,
  NSCompoundPredicate,
  NSDiacriticInsensitivePredicateOption,
  NSDirectPredicateModifier,
  NSEqualToPredicateOperatorType,
  NSExpression,
  NSExpressionType,
  NSKeyPathExpressionType,
  NSPredicateOperatorType,
  type DecodedValue,
  type KeyPathExpression,
} from "../foundation.mjs";
import type { NSPredicate as Packaged } from "@keeleysam/moof/foundation";
import { ErrorCode as DirectCode } from "../codes.mjs";
import * as moof from "@keeleysam/moof/foundation";
import { compareVersions } from "@keeleysam/moof/installerjs";

interface Device {
  name: string;
  tags: string[];
  seen?: Date;
}
class Phone {
  name = "iPhone";
}
interface Vars {
  wanted: string;
}
declare const device: Device;
declare const devices: Device[];
declare const vars: Vars;

const p = NSPredicate.predicateWithFormat("name BEGINSWITH[c] %@", ["mac"]);
export const filtered: Device[] = devices.filter(p.evaluateWithObject);
export const some: boolean = devices.some(p.evaluateWithObject);
export const found: Device | undefined = devices.find(p.evaluateWithObject);
export const yes: boolean = p.evaluateWithObject(device, vars, { now: new Date() });
export const literal: boolean = p.evaluateWithObject({ device, others: [new Phone()] }, { device, n: 1 });
p.evaluateWithObject(new Phone());
p.evaluateWithObject(1);
p.evaluateWithObject();
export const detailed: PredicateResult = p.evaluateDetailed(device, vars);
export const many: PredicateResult[] = p.evaluateMany(devices, vars);
p.evaluateMany(new Set([1, 2]));
export const all: PredicateResult[] = NSPredicate.evaluateAll([p], device, vars);

// the one-shot functions take the same
evaluatePredicate("name == %@", { object: device, variables: vars, arguments: [device, keyPath("name")] });
parsePredicate("a == %@", { arguments: [device] });

// codes.mjs has types of its own
export const direct: "subscript-of-nil" = DirectCode.SUBSCRIPT_OF_NIL;
export const same: typeof ErrorCode = DirectCode;

const c: CanonicalFormat = p.canonicalFormat;
const q: NSPredicate = NSPredicate.fromCanonical(c.format, c.arguments, { release: "27.3" });
NSPredicate.predicateWithFormat("a == %@ AND b == %@", [device, vars]);
export const hash: bigint = q.hash;
export const equal: boolean = q.equals(p) && q.isEqual(p) && q.sameTree(p);

class Mine extends NSPredicate {
  extra(): number {
    return 1;
  }
}
// what a format or an encoding makes can be of another class than the one that was asked, so it is an NSPredicate
export const made: NSPredicate[] = [
  Mine.predicateWithFormat("a == %K", [keyPath("b")]).withRelease("15.5").predicateWithSubstitutionVariables({ v: real(1) }),
  NSComparisonPredicate.predicateWithFormat("a == 1 AND b == 2"),
  NSComparisonPredicate.predicateWithValue(true),
  NSCompoundPredicate.fromCanonical(c.format, c.arguments),
  NSCompoundPredicate.fromJSON(q.toJSON()),
];

// comparing expressionType narrows an expression to the fields of its type
export function path(e: NSExpression): string | undefined {
  return e.expressionType === NSKeyPathExpressionType ? e.keyPath : undefined;
}
export function describe(e: NSExpression): string {
  switch (e.expressionType) {
    case NSExpressionType.NSConstantValueExpressionType: {
      const value: DecodedValue = e.constantValue;
      return String(value);
    }
    case NSExpressionType.NSEvaluatedObjectExpressionType:
    case NSExpressionType.NSAnyKeyExpressionType:
      return "";
    case NSExpressionType.NSVariableExpressionType:
      return e.variable;
    case NSExpressionType.NSKeyPathExpressionType: {
      const narrowed: KeyPathExpression = e;
      return narrowed.keyPath;
    }
    case NSExpressionType.NSFunctionExpressionType:
      return `${e.operand && describe(e.operand)} ${e.function} ${e.arguments.map(describe)}`;
    case NSExpressionType.NSUnionSetExpressionType:
    case NSExpressionType.NSIntersectSetExpressionType:
    case NSExpressionType.NSMinusSetExpressionType:
      return describe(e.leftExpression) + describe(e.rightExpression);
    case NSExpressionType.NSSubqueryExpressionType:
      return `${describe(e.collection)} ${e.variable} ${e.predicate.release}`;
    case NSAggregateExpressionType:
      return e.collection.map(describe).join();
    case NSExpressionType.NSConditionalExpressionType:
      return `${e.predicate} ${describe(e.trueExpression)} ${describe(e.falseExpression)}`;
    case 10:
    case 11:
    case 12:
      return `${e.className} ${e.text}`;
    default: {
      // there is no other
      const none: never = e;
      return none;
    }
  }
}

const left = NSExpression.expressionForKeyPath("name");
export const leftPath: string = left.keyPath;
const built = new NSComparisonPredicate(left, NSExpression.expressionForConstantValue(device), NSDirectPredicateModifier, NSEqualToPredicateOperatorType, NSCaseInsensitivePredicateOption | NSDiacriticInsensitivePredicateOption, { release: "27.3" });
export const builtFiltered: Device[] = devices.filter(built.evaluateWithObject);
const compound: NSCompoundPredicate = NSCompoundPredicate.andPredicateWithSubpredicates([built, p]);
new NSCompoundPredicate(NSAndPredicateType, new Set([compound]));
NSComparisonPredicate.predicateWithLeftExpression(left, left, 0, 77);
export function parts(q: NSPredicate): string | undefined {
  if (q instanceof NSCompoundPredicate) return q.subpredicates.map(parts).join();
  if (q instanceof NSComparisonPredicate && q.predicateOperatorType === NSPredicateOperatorType.NSEqualToPredicateOperatorType) return path(q.leftExpression);
  return undefined;
}
export function fromUnknown(x: unknown): number | undefined {
  return x instanceof NSExpression ? x.expressionType : undefined;
}
class Compared extends NSComparisonPredicate {
  extra = 1;
}
export const n3: number = Compared.predicateWithLeftExpression(left, left, 0, 4).extra;
export const text: string = String(left) + left.toJSON();
// @ts-expect-error not always a comparison, whatever class is asked
NSComparisonPredicate.predicateWithFormat("a == 1 AND b == 2").leftExpression;
// @ts-expect-error nor when it is loaded
NSComparisonPredicate.fromJSON(q.toJSON()).predicateOperatorType;
// @ts-expect-error nor from a canonical format
NSCompoundPredicate.fromCanonical(c.format).subpredicates;
// @ts-expect-error nor for a value
NSCompoundPredicate.predicateWithValue(true).subpredicates;
// @ts-expect-error a BETWEEN is two comparisons on Mac OS X 10.4
built.withRelease("10.4.11").leftExpression;
// @ts-expect-error a subclass of the caller's too
Compared.predicateWithFormat("a == 1").extra;
const sum = NSExpression.expressionWithFormat("%K + 1", [keyPath("a")]);
export const total: DecodedValue = sum.expressionValueWithObject(device, vars, { now: new Date(), release: "27.3" });
export const sameSum: boolean = sum.equals(left) || sum.hash === left.hash;
NSExpression.expressionForFunction("sum:", [sum]);
NSExpression.expressionForFunction(sum, "valueForKeyPath:", [left]);
NSExpression.expressionForSubquery(sum, "x", p);
export const combined: NSExpression[] = [NSExpression.expressionForUnionSet(sum, left), NSExpression.expressionForIntersectSet(sum, left), NSExpression.expressionForMinusSet(sum, left), NSExpression.expressionForAnyKey()];
export const chosen: NSPredicate = NSExpression.expressionForConditional(p, sum, left).predicate;
// @ts-expect-error a conditional takes a predicate
NSExpression.expressionForConditional(sum, sum, left);
export const approximate: string[] = compound.canonicalWarnings.map((w) => w.code);
export const appleText: [string, readonly string[], string] = [compound.predicateFormat, compound.predicateFormatWarnings.map((w) => w.code), String(NSExpression.expressionForKeyPath("a"))];

try {
  NSPredicate.predicateWithValue(true);
} catch (e) {
  if (e instanceof PredicateParseError || e instanceof PredicateEvaluationError) {
    const position: number | undefined = e.position;
    const code: Code | (string & {}) = e.code;
    void [position, code === ErrorCode.SUBSCRIPT_OF_NIL];
  }
  if (e instanceof PredicateError) e.warnings.map((w) => w.message);
}

// @ts-expect-error no public constructor
new NSPredicate();
// @ts-expect-error the arguments are an array
NSPredicate.predicateWithFormat("a == %@", "mac");
// @ts-expect-error a release is named in an object
NSPredicate.predicateWithFormat("a == %@", ["mac"], "14.8.7");
// @ts-expect-error read-only
p.release = "x";
// @ts-expect-error a warning is read-only
p.warnings[0]!.code = "x";
// @ts-expect-error in a result too
detailed.warnings[0]!.message = "x";
// @ts-expect-error a symbol can't be encoded
p.evaluateWithObject(Symbol());
// @ts-expect-error not a list of objects
p.evaluateMany(5);
// @ts-expect-error variables are named
p.evaluateWithObject(device, 5);
// @ts-expect-error one predicate isn't a list of them
NSPredicate.evaluateAll(p, device);
// @ts-expect-error one-shot variables are named too
evaluatePredicate("a == 1", { variables: "v" });
declare const anyExpression: NSExpression;
// @ts-expect-error not every expression has a key path
anyExpression.keyPath;
// @ts-expect-error a key path has no constant
left.constantValue;
// @ts-expect-error read-only
left.keyPath = "x";
// @ts-expect-error a list of nodes is read-only
compound.subpredicates.push(p);
// @ts-expect-error made by its methods
new NSExpression();
// @ts-expect-error an expression, not its key path
new NSComparisonPredicate("name", left, 0, 4);
// @ts-expect-error a subpredicate is a predicate
NSCompoundPredicate.andPredicateWithSubpredicates([left]);
// @ts-expect-error a predicate alone has no parts
p.leftExpression;

// the package has the types where its exports say
export const packaged: Packaged = p;
// @ts-expect-error nothing is at its root
export type Root = typeof import("@keeleysam/moof");

export function strings(): string | null {
  const range: moof.NSRange = { location: 0, length: 4 };
  const expression = moof.NSRegularExpression.regularExpressionWithPattern("(?<a>x)", moof.NSRegularExpressionCaseInsensitive);
  const match = expression.firstMatchInString("xxxx", moof.NSMatchingAnchored, range);
  const order: moof.NSComparisonResult = moof.compare("a", "b", moof.NSNumericSearch | moof.NSLiteralSearch, range);
  const version: -1 | 0 | 1 = compareVersions("1.0", "1");
  expression.stringByReplacingMatchesInString("x", 0, null, "y");
  // @ts-expect-error a result comes from an expression
  new moof.NSTextCheckingResult();
  return match && version === order ? match.text("a") : null;
}
