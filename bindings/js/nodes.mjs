// What a predicate is made of, as Apple's classes show it: NSComparisonPredicate, NSCompoundPredicate and NSExpression, and how a view of them is read and written (spec/foundation/wire.md, "Views").

import { ErrorCode } from "./codes.mjs";
import { PredicateEvaluationError, PredicateParseError, PredicateError } from "./errors.mjs";
import {
  CLASSES,
  NSPredicate,
  Node,
  connectNodes,
  core,
  formatRequest,
  fromWire,
  normalDate,
  inputs,
  isMade,
  isPredicate,
  nodeOfPredicate,
  releaseOfParts,
  differencesOf,
  objectMember,
  optionsOf,
  randomMember,
  seeder,
  unseeded,
  raise,
  readExact,
  releaseMember,
  send,
} from "./compiled.mjs";
import KINDS, { NSAndPredicateType, NSBetweenPredicateOperatorType, NSComparisonPredicateModifier, NSCompoundPredicateType, NSExpressionType, NSNotPredicateType, NSOrPredicateType, NSPredicateOperatorType } from "./view.mjs";

// The library reads no longer a view. A node that is used in many places is written in each, so one can be far longer than what it is made of.
const MAX_BYTES = 16 << 20;

const utf8 = new TextEncoder();
const inspectSymbol = Symbol.for("nodejs.util.inspect.custom");

// As in compiled.mjs, structuredClone shows the name of this when it throws.
function anExpressionCannotBeCloned() {}

let isExpression;
let nodeOfExpression;

export class NSExpression {
  #node;
  // set once an evaluation has asked for a seed, so that the next ones are sent one at once
  #asksSeed = false;

  constructor(node) {
    if (!(node instanceof Node)) throw new TypeError("moof: make an expression with one of the methods such as NSExpression.expressionForKeyPath, not new NSExpression()");
    this.#node = node;
    // for deepStrictEqual and structuredClone, as in NSPredicate
    Object.defineProperty(this, "strictIdentity", { get: NSExpression.#identity, enumerable: true });
    Object.freeze(this);
  }

  static {
    isExpression = (value) => typeof value === "object" && value !== null && #node in value;
    nodeOfExpression = (e) => e.#node;
  }

  static #identity() {
    return Object.freeze({ key: viewText(this), unclonable: anExpressionCannotBeCloned });
  }

  static expressionWithFormat(format, argumentArray = [], options) {
    const response = send("expression", formatRequest(format, argumentArray, options), readExact);
    if (response.error !== undefined) raise(response, () => format);
    // what is said of its text, which a predicate that is made with it keeps
    return readView(response.view, response.release, response.text_warnings);
  }

  static expressionForConstantValue(value) {
    return expression("constant_value", { constantValue: core.encodeAt(value, "constantValue", false, true) });
  }

  static expressionForEvaluatedObject() {
    return expression("evaluated_object", {});
  }

  static expressionForVariable(string) {
    return expression("variable", { variable: textPart("string", string) });
  }

  static expressionForKeyPath(keyPath) {
    return expression("key_path", { keyPath: textPart("keyPath", keyPath) });
  }

  // expressionForFunction(name, arguments), or with a target before the name
  static expressionForFunction(...given) {
    const operand = isExpression(given[0]) ? given.shift() : null;
    const [name, args] = given;
    const called = textPart("the name of a function", name);
    // NSPredicate writes it as a FUNCTION, and the key path of a format, which has none here, as one
    const className = operand !== null && called === "valueForKeyPath:" ? "NSFunctionExpression" : null;
    return expression("function", { function: called, operand, arguments: parts("arguments", args, "NSExpression"), className });
  }

  static expressionForAggregate(subexpressions) {
    return expression("aggregate", { collection: parts("subexpressions", subexpressions, "NSExpression") });
  }

  static expressionForSubquery(collection, iteratorVariable, predicate) {
    return expression("subquery", {
      collection: part("expression", collection, "NSExpression"),
      variable: textPart("iteratorVariable", iteratorVariable),
      predicate: part("predicate", predicate, "NSPredicate"),
    });
  }

  static expressionForUnionSet(left, right) {
    return setExpression("union_set", left, right);
  }

  static expressionForIntersectSet(left, right) {
    return setExpression("intersect_set", left, right);
  }

  static expressionForMinusSet(left, right) {
    return setExpression("minus_set", left, right);
  }

  static expressionForConditional(predicate, trueExpression, falseExpression) {
    return expression("conditional", {
      predicate: part("predicate", predicate, "NSPredicate"),
      trueExpression: part("trueExpression", trueExpression, "NSExpression"),
      falseExpression: part("falseExpression", falseExpression, "NSExpression"),
    });
  }

  static expressionForAnyKey() {
    return expression("any_key", {});
  }

  expressionValueWithObject(object, context, options) {
    const { release } = optionsOf(options);
    const members = `{"view":${viewText(this)}${objectMember(object)}${inputs(context, options, "context")}${releaseMember(release)}`;
    const asked = (answer) => unseeded(answer) && (this.#asksSeed = true);
    const response = seeder(options)((seed) => send("expression_value", `${members}${randomMember(seed)}}`, readExact), asked, this.#asksSeed);
    if (response.error !== undefined) raise(response);
    try {
      return fromWire(response.value);
    } catch (e) {
      // a date that a DateValue can't hold, which here is what is wrong with the evaluation
      if (!(e instanceof PredicateParseError)) throw e;
      throw new PredicateEvaluationError(ErrorCode.REQUEST_INVALID, e.message, { phase: "evaluate" });
    }
  }

  get expressionType() {
    return typeOf(this.#node);
  }

  get constantValue() {
    return fromWire(readExact(field(this.#node, "constantValue")));
  }

  get hash() {
    return hashOf(this);
  }

  equals(other) {
    return isExpression(other) && sameNodes(this, other);
  }

  /** The view of the expression (spec/foundation/wire.md, "Views"). */
  toJSON() {
    return viewText(this);
  }

  // the warnings about toString(), as those of a predicate about its predicateFormat
  get predicateFormatWarnings() {
    const response = send("predicate_format", `{"view":${viewText(this)}${releaseMember(this.#node.release)}}`);
    if (response.error !== undefined) raise(response);
    const own = response.warnings;
    const inherited = differencesOf(this).filter((w) => !own.some((o) => o.code === w.code && o.message === w.message));
    return Object.freeze([...own, ...inherited].map((w) => Object.freeze({ code: w.code, message: w.message })));
  }

  /** description, the text that NSExpression has on the release that it was read for, or why there is none. */
  toString() {
    try {
      const response = send("predicate_format", `{"view":${viewText(this)}${releaseMember(this.#node.release)}}`);
      if (response.error !== undefined) raise(response);
      return response.format;
    } catch (e) {
      // whatever is wrong, printing doesn't throw
      return `[NSExpression: ${e?.message ?? e}]`;
    }
  }

  [inspectSymbol](depth, options, inspect) {
    if (depth < 0) return "[NSExpression]";
    const type = { expressionType: named(this.expressionType, NSExpressionType) };
    return `NSExpression ${inspect({ ...type, ...fieldsShown(this.#node) }, { ...options, depth })}`;
  }
}

export class NSComparisonPredicate extends NSPredicate {
  constructor(leftExpression, rightExpression, modifier, type, options = 0, more) {
    super(
      isMade(new.target, leftExpression)
        ? leftExpression
        : new Node(
            "comparison",
            {
              leftExpression: part("leftExpression", leftExpression, "NSExpression"),
              rightExpression: part("rightExpression", rightExpression, "NSExpression"),
              comparisonPredicateModifier: number("modifier", modifier, "NSComparisonPredicateModifier"),
              predicateOperatorType: number("type", type, "NSPredicateOperatorType"),
              options: optionsFor(type, number("options", options, "NSComparisonPredicateOptions")),
            },
            releaseOf(more),
          ),
    );
    // not one of a subclass, which can have fields to add
    if (new.target === NSComparisonPredicate) Object.freeze(this);
  }

  static predicateWithLeftExpression(...args) {
    return Object.freeze(new this(...args));
  }

  get leftExpression() {
    return at(nodeOfPredicate(this).fields.leftExpression, releaseOfParts(this));
  }

  get rightExpression() {
    return at(nodeOfPredicate(this).fields.rightExpression, releaseOfParts(this));
  }

  get comparisonPredicateModifier() {
    return nodeOfPredicate(this).fields.comparisonPredicateModifier;
  }

  get predicateOperatorType() {
    return nodeOfPredicate(this).fields.predicateOperatorType;
  }

  get options() {
    return nodeOfPredicate(this).fields.options;
  }
}

export class NSCompoundPredicate extends NSPredicate {
  constructor(type, subpredicates, more) {
    super(
      isMade(new.target, type)
        ? type
        : new Node("compound", { compoundPredicateType: number("type", type, "NSCompoundPredicateType"), subpredicates: parts("subpredicates", subpredicates, "NSPredicate") }, releaseOf(more)),
    );
    if (new.target === NSCompoundPredicate) Object.freeze(this);
  }

  static andPredicateWithSubpredicates(subpredicates, options) {
    return Object.freeze(new this(NSAndPredicateType, subpredicates, options));
  }

  static orPredicateWithSubpredicates(subpredicates, options) {
    return Object.freeze(new this(NSOrPredicateType, subpredicates, options));
  }

  static notPredicateWithSubpredicate(predicate, options) {
    return Object.freeze(new this(NSNotPredicateType, [predicate], options));
  }

  get compoundPredicateType() {
    return nodeOfPredicate(this).fields.compoundPredicateType;
  }

  get subpredicates() {
    return nodeOfPredicate(this).fields.subpredicates;
  }
}

CLASSES.comparison = NSComparisonPredicate;
CLASSES.compound = NSCompoundPredicate;

// NSExpression has the fields of every kind of expression, and raises for one that its own kind doesn't have, as Apple's does. The two above are more than a field.
for (const [kind, { fields }] of Object.entries(KINDS)) {
  if (Object.hasOwn(CLASSES, kind)) continue;
  for (const [name] of fields) {
    if (Object.hasOwn(NSExpression.prototype, name)) continue;
    Object.defineProperty(NSExpression.prototype, name, {
      get() {
        const node = nodeOfExpression(this);
        return handedOut(field(node, name), node.release);
      },
      configurable: true,
    });
  }
}

connectNodes({ readView, viewText, sameNodes, hashOf, inspectParts, isExpression: (value) => isExpression(value), nodeOfExpression: (e) => nodeOfExpression(e) });

// The expression as one of a release, which is a new object only where it isn't one already.
function at(e, release) {
  const node = nodeOfExpression(e);
  return node.release === release ? e : new NSExpression(new Node(node.kind, node.fields, release, node.textWarnings));
}

// What an expression is made of is for the release that it has, if it has one. A predicate has its own.
function handedOut(value, release) {
  if (typeof release !== "string") return value;
  if (isExpression(value)) return at(value, release);
  if (!Array.isArray(value)) return value;
  const parts = value.map((item) => handedOut(item, release));
  return parts.every((item, i) => item === value[i]) ? value : Object.freeze(parts);
}

function expression(kind, fields) {
  return new NSExpression(new Node(kind, fields));
}

const typeOf = (node) => KINDS[node.kind].type ?? node.fields.expressionType;

function field(node, name) {
  if (!Object.hasOwn(node.fields, name)) throw new TypeError(`moof: an expression of the type ${nameOf(typeOf(node), NSExpressionType)} has no ${name}`);
  return node.fields[name];
}

const typeName = (value) => (value === null ? "null" : typeof value === "object" ? value.constructor?.name ?? "an object" : typeof value);

function setExpression(kind, left, right) {
  return expression(kind, { leftExpression: part("left", left, "NSExpression"), rightExpression: part("right", right, "NSExpression") });
}

function part(name, value, kind) {
  if (!(kind === "NSExpression" ? isExpression : isPredicate)(value)) throw new TypeError(`moof: ${name} must be an ${kind}, not ${typeName(value)}`);
  return value;
}

function parts(name, values, kind) {
  if (typeof values?.[Symbol.iterator] !== "function") throw new TypeError(`moof: ${name} must be an array or another iterable, not ${typeName(values)}`);
  return Object.freeze(Array.from(values, (value, i) => part(`${name}[${i}]`, value, kind)));
}

function textPart(name, value) {
  if (typeof value !== "string") throw new TypeError(`moof: ${name} must be a string, not ${typeName(value)}`);
  return value;
}

// number is one of an enum of Apple's, which can be one that has no name there.
function number(name, value, kind) {
  if (typeof value !== "number") throw new TypeError(`moof: ${name} must be a number of ${kind}, not ${typeName(value)}`);
  if (!Number.isSafeInteger(value) || value < 0) throw new RangeError(`moof: ${name} ${value} is out of range`);
  return value;
}

// Apple drops the options of a BETWEEN.
function optionsFor(type, options) {
  return Number(type) === NSBetweenPredicateOperatorType ? 0 : options;
}

// The release in the options of a constructor, checked now although it is only needed once the predicate is compiled.
function releaseOf(options) {
  const { release } = optionsOf(options);
  releaseMember(release);
  return release || null;
}

const nodeOf = (n) => (isExpression(n) ? nodeOfExpression(n) : nodeOfPredicate(n));

const isList = (type) => type === "expressions" || type === "predicates";
const isNode = (type) => type === "expression" || type === "expression?" || type === "predicate";

// The nodes of a node, in the order a view has them.
function children(node) {
  const all = [];
  for (const [name, , type] of KINDS[node.kind].fields) {
    const value = node.fields[name];
    // one at a time, as a list can have more nodes than a call can have arguments
    if (isList(type)) for (const n of value) all.push(n);
    else if (isNode(type) && value !== null) all.push(value);
  }
  return all;
}

// viewText is the view of a predicate or an expression as text. It goes through the nodes without recursion, so no nesting is too deep for it.
export function viewText(root) {
  const out = [];
  let size = 0;
  const entered = (n) => {
    const node = nodeOf(n);
    return { node, children: children(node), next: 0, written: [] };
  };
  // the nodes around the present one, each with those of its own nodes, which of them is next, and the indexes of those that are written
  const around = [entered(root)];
  while (around.length > 0) {
    const top = around[around.length - 1];
    if (top.next < top.children.length) {
      around.push(entered(top.children[top.next++]));
      continue;
    }
    around.pop();
    const text = nodeText(top.node, top.written);
    size += text.length + 1;
    if (size > MAX_BYTES) throw new PredicateParseError(ErrorCode.COMPILED_TOO_LARGE, `this predicate is made of more than ${MAX_BYTES} bytes of parts, and the library reads no more`, { phase: "request" });
    if (around.length > 0) around[around.length - 1].written.push(out.length);
    out.push(text);
  }
  return `{"nodes":[${out.join(",")}],"root":${out.length - 1}}`;
}

function nodeText({ kind, fields }, written) {
  let next = 0;
  const members = [];
  for (const [name, wireName, type] of KINDS[kind].fields) {
    const value = fields[name];
    if (type === "text?" && value === null) continue;
    let text;
    if (isList(type)) text = `[${value.map(() => written[next++])}]`;
    else if (isNode(type)) text = value === null ? "null" : String(written[next++]);
    else if (type === "text" || type === "text?") text = core.quote(value);
    // a constant is its text already, and the others are numbers and booleans
    else text = String(value);
    members.push(`"${wireName}":${text}`);
  }
  return `{"${kind}":{${members}}}`;
}

// readView is the root of a view that the library wrote, as readExact has it. The nodes in it are of the release given, and textWarnings are those that came with the view.
export function readView(view, release, textWarnings) {
  const made = [];
  for (const written of view.nodes) {
    const [[kind, values]] = Object.entries(written);
    const fields = {};
    for (const [name, wireName, type] of KINDS[kind].fields) {
      const value = values[wireName];
      if (isList(type)) fields[name] = Object.freeze(value.map((i) => made[i]));
      else if (isNode(type)) fields[name] = value === null ? null : made[value];
      else if (type === "value") fields[name] = core.encodeText(fromWire(value), true);
      else fields[name] = value ?? null;
    }
    const node = new Node(kind, fields, release, textWarnings);
    made.push(Object.hasOwn(CLASSES, kind) ? Object.freeze(new CLASSES[kind](node)) : new NSExpression(node));
  }
  return made[view.root];
}

// Whether a constant of this text can be equal to one of another: the items of a set can be in any order, and a date can be written in several ways. A key of a dictionary can be named like a tag, which only takes longer.
const byBytes = (text) => text.includes('{"set":') || text.includes('{"date":');

// comparedBy is the bytes that a constant is compared by, as a string (spec/foundation/wire.md, "Sets").
function comparedBy(text) {
  const item = new Item();
  item.value(readExact(text));
  return latin1(item.compared);
}

const latin1 = (chunks) => Buffer.concat(chunks).toString("latin1");

// sameNodes says whether two nodes are the same (spec/foundation/wire.md, "Equality and hashes of nodes"). A pair that is in many places is compared once, or two that have each of their nodes twice would take forever.
function sameNodes(a, b) {
  const left = [[a, b]];
  const seen = new Map();
  while (left.length > 0) {
    const [a, b] = left.pop();
    if (a === b || seen.get(a)?.has(b)) continue;
    if (isExpression(a) !== isExpression(b)) return false;
    const [x, y] = [nodeOf(a), nodeOf(b)];
    if (x.kind !== y.kind) return false;
    if (seen.has(a)) seen.get(a).add(b);
    else seen.set(a, new Set([b]));
    for (const [name, , type] of KINDS[x.kind].fields) {
      if (type === "text?") continue;
      const [v, w] = [x.fields[name], y.fields[name]];
      if (isList(type)) {
        if (v.length !== w.length) return false;
        v.forEach((n, i) => left.push([n, w[i]]));
      } else if (isNode(type) && v !== null && w !== null) left.push([v, w]);
      // A constant is the text of its value. Texts that differ can be of the same value all the same, where there is a set or a date in them.
      else if (v !== w && !(type === "value" && byBytes(v) && byBytes(w) && comparedBy(v) === comparedBy(w))) return false;
    }
  }
  return true;
}

// Fnv is a 64-bit FNV-1a hash as far as it has got, in two halves, since a number holds only 53 bits.
class Fnv {
  high = 0xcbf29ce4;
  low = 0x84222325;

  bytes(bytes) {
    let { high, low } = this;
    for (const byte of bytes) {
      // times 2^40 + 0x1b3
      const mixed = (low ^ byte) >>> 0;
      const product = mixed * 0x1b3;
      high = (high * 0x1b3 + Math.floor(product / 2 ** 32) + mixed * 256) >>> 0;
      low = product >>> 0;
    }
    this.high = high;
    this.low = low;
  }

  set(items) {
    const different = differentItems(items);
    this.head(different.size);
    this.sum(different);
  }

  head(count) {
    this.bytes([10]);
    this.number(count);
  }

  // the sum of the hashes of the items, each started afresh
  sum(different) {
    let sum = 0n;
    for (const bytes of different.values()) {
      const h = new Fnv();
      h.bytes(bytes);
      sum += (BigInt(h.high) << 32n) | BigInt(h.low);
    }
    this.eight(Number(BigInt.asUintN(32, sum)), Number(BigInt.asUintN(32, sum >> 32n)));
  }

  // the two halves of a number, the low one first
  eight(low, high) {
    this.bytes([low & 255, (low >>> 8) & 255, (low >>> 16) & 255, low >>> 24, high & 255, (high >>> 8) & 255, (high >>> 16) & 255, high >>> 24]);
  }

  // from 0 to 2^53
  number(n) {
    this.eight(n >>> 0, Math.floor(n / 2 ** 32));
  }

  node(node) {
    this.eight(node.hash.low, node.hash.high);
  }

  data(data) {
    this.number(data.length);
    this.bytes(data);
  }

  text(text) {
    this.data(utf8.encode(text));
  }

  // value takes a constant as readExact has it.
  value(wire) {
    // what is left to add, the next one last: values, and the keys before them as bytes
    const left = [wire];
    while (left.length > 0) {
      const value = left.pop();
      if (value === null) this.bytes([0]);
      else if (typeof value === "boolean") this.bytes([1, value ? 1 : 0]);
      else if (typeof value === "number") this.integer(BigInt(value));
      else if (typeof value === "string") {
        this.bytes([4]);
        this.text(value);
      } else if (value instanceof Uint8Array) this.data(value);
      else if (Array.isArray(value)) {
        this.bytes([7]);
        this.number(value.length);
        for (let i = value.length; i > 0; i--) left.push(value[i - 1]);
      } else this.tagged(value, left);
    }
  }

  integer(n) {
    this.bytes([2]);
    this.eight(Number(BigInt.asUintN(32, n)), Number(BigInt.asUintN(32, n >> 32n)));
  }

  tagged(value, left) {
    const [[tag, content]] = Object.entries(value);
    if (tag === "int") this.integer(BigInt(content));
    else if (tag === "set") this.set(content);
    else if (tag === "real") {
      const view = new DataView(new ArrayBuffer(8));
      view.setFloat64(0, fromWire(value).value);
      this.bytes([3]);
      if (content === "NaN") this.eight(0, 0x7ff80000);
      else this.eight(view.getUint32(4), view.getUint32(0));
    } else if (tag === "date") {
      this.bytes([5]);
      this.text(normalDate(content));
    } else if (tag === "data") {
      this.bytes([6]);
      this.data(fromWire(value));
    } else {
      const keys = Object.keys(content).sort(core.byCodePoint);
      this.bytes([8]);
      this.number(keys.length);
      for (const key of keys.reverse()) left.push(content[key], utf8.encode(key));
    }
  }
}

/*
Item is a value on its own, as an item of a set or a constant that is compared: the bytes it is compared by and the bytes its hash is of.

The two only differ in a set, where the first have the sorted bytes of the different items and the second the sum of their hashes.
*/
class Item extends Fnv {
  compared = [];
  hashed = [];

  bytes(bytes) {
    const chunk = Buffer.from(bytes);
    this.compared.push(chunk);
    this.hashed.push(chunk);
  }

  set(items) {
    const different = differentItems(items);
    this.head(different.size);
    for (const key of [...different.keys()].sort()) this.compared.push(Buffer.from(key, "latin1"));
    const at = this.compared.length;
    this.sum(different);
    this.compared.length = at;
  }
}

// The different items of a set, the bytes that each is hashed as by the bytes that it is compared by.
function differentItems(items) {
  const different = new Map();
  for (const value of items) {
    const item = new Item();
    item.value(value);
    different.set(latin1(item.compared), Buffer.concat(item.hashed));
  }
  return different;
}

// hashOf is the hash of a node (spec/foundation/wire.md, "Equality and hashes of nodes"), which is kept in it. It goes through the nodes without recursion, each once.
function hashOf(root) {
  const left = [nodeOf(root)];
  while (left.length > 0) {
    const node = left[left.length - 1];
    if (node.hash === undefined) {
      const missing = children(node).map(nodeOf).filter((n) => n.hash === undefined);
      if (missing.length > 0) {
        for (const n of missing) left.push(n);
        continue;
      }
      node.hash = hashOfFields(node);
    }
    left.pop();
  }
  const { high, low } = nodeOf(root).hash;
  return (BigInt(high) << 32n) | BigInt(low);
}

function hashOfFields({ kind, fields }) {
  const h = new Fnv();
  h.bytes([KINDS[kind].number]);
  for (const [name, , type] of KINDS[kind].fields) {
    if (type === "text?") continue;
    const value = fields[name];
    if (isList(type)) {
      h.number(value.length);
      for (const n of value) h.node(nodeOf(n));
    } else if (isNode(type)) {
      if (value === null) h.number(0);
      else h.node(nodeOf(value));
    } else if (type === "value") h.value(readExact(value));
    else if (type === "text") h.text(value);
    else if (type === "bool") h.bytes([value ? 1 : 0]);
    else h.number(value);
  }
  return { high: h.high, low: h.low };
}

const nameOf = (n, constants) => Object.keys(constants).find((name) => constants[name] === n) ?? String(n);

// named is a number that is inspected as the name of its constant.
const named = (n, constants) => ({ [inspectSymbol]: () => nameOf(n, constants) });

const ENUMS = { NSComparisonPredicateModifier, NSCompoundPredicateType, NSPredicateOperatorType };

function fieldsShown({ kind, fields }) {
  const all = {};
  for (const [name, , type] of KINDS[kind].fields) {
    if (name === "expressionType" || (type === "text?" && fields[name] === null)) continue;
    if (type === "value") all[name] = fromWire(readExact(fields[name]));
    else all[name] = Object.hasOwn(ENUMS, type) ? named(fields[name], ENUMS[type]) : fields[name];
  }
  return all;
}

// inspectParts is how a predicate that can't be compiled is inspected.
function inspectParts(p, depth, options, inspect) {
  return depth < 0 ? `[${p.constructor.name}]` : `${p.constructor.name} ${inspect(fieldsShown(nodeOfPredicate(p)), { ...options, depth })}`;
}
