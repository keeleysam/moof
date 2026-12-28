// Compiled predicates: the NSPredicate class, over the calls of spec/foundation/wire.md, "Calls on compiled predicates".

import { ErrorCode } from "./codes.mjs";
import { PredicateEvaluationError, PredicateParseError, PredicateError } from "./errors.mjs";

// What foundation.mjs shares with this module: the calls into WebAssembly and its way of writing values. Handed over rather than imported, so that none of it is exported from the package.
export let core;

export function connect(internals) {
  core = internals;
}

// The class of each kind of predicate, and what goes through the nodes of one. nodes.mjs builds on this module, so it adds the two classes that have parts and hands over the rest.
export const CLASSES = {};

let nodes;

export function connectNodes(functions) {
  nodes = functions;
}

/*
Node is what a predicate or an expression is made of: its kind and its fields, by the names of view.mjs. A constant is the text of its value, so that nobody can change it, and lists are frozen.

The fields of a predicate that is compiled are undefined until they are asked for, and so is every hash. release is the one that a predicate without a format was asked for, or null for none, and of an expression the one that it was read or handed out for. textWarnings is what the library said of the text of what the node was read from, or the text-differs of what it was made from.
*/
export class Node {
  hash;

  constructor(kind, fields, release, textWarnings = []) {
    this.textWarnings = textWarnings;
    this.kind = kind;
    this.fields = fields;
    this.release = release;
  }
}

// The release of a node whose predicate is from a format, which is compared by its key and not by this.
const FROM_FORMAT = Symbol("from a format");

// A batch goes to the library in chunks that end at this many bytes of request or this many items.
const CHUNK_BYTES = 1 << 20;
const CHUNK_ITEMS = 4096;
// The library never remembers a longer encoding, so it is sent as it is rather than asked for by id first.
const REMEMBERED_BYTES = 1 << 20;

const utf8 = new TextEncoder();
const byteLength = (text) => utf8.encode(text).length;

// Its place in a predicate is what makes structuredClone throw: a function can't be cloned, and the error shows this one's name.
function useToJSONAndFromJSON() {}

/*
send makes one call of the library and reads the response.

A failure of the library itself is thrown as a plain Error: a trap by foundation.mjs, with the trap as its cause, and an internal-error here. Inside a batch an internal-error is left as that item's result.
*/
export function send(op, request, read = JSON.parse) {
  const response = read(core.callJson(op, request));
  if (response.error?.code === ErrorCode.INTERNAL_ERROR) throw new Error(`moof: ${response.error.message}`);
  return response;
}

// readExact is JSON.parse for a response whose integers may be beyond 2^53: one of 16 digits or more becomes {"int": "digits"}, which no value is written as.
export function readExact(text) {
  const token = /"|-?\d{16,}/g;
  let out = "";
  let done = 0;
  for (let match; (match = token.exec(text)) !== null; ) {
    if (match[0] === '"') {
      // skip the string: it ends at the first quote with an even number of backslashes before it
      let end = match.index;
      let slashes;
      do {
        end = text.indexOf('"', end + 1);
        for (slashes = 0; text[end - 1 - slashes] === "\\"; slashes++);
      } while (slashes % 2 === 1);
      token.lastIndex = end + 1;
    } else {
      out += `${text.slice(done, match.index)}{"int":"${match[0]}"}`;
      done = token.lastIndex;
    }
  }
  return JSON.parse(out + text.slice(done));
}

// normalDate is a date as the library writes it: in UTC, with a Z, and without zeros at the end of the fraction (spec/foundation/wire.md, "Values"). Text that isn't a date comes back as it is.
export function normalDate(text) {
  const match = /^(\d{4})-(\d\d)-(\d\d)[Tt](\d\d):(\d\d):(\d\d)(?:\.(\d{1,9}))?(?:[Zz]|([+-])(\d\d):(\d\d))$/.exec(text);
  if (match === null) return text;
  const [year, month, day, hour, minute, second] = match.slice(1, 7).map(Number);
  const [fraction = "", sign, hours, minutes] = match.slice(7);
  if (month < 1 || month > 12 || day < 1 || day > 31 || hour > 23 || minute > 59 || second > 60) return text;
  const offset = sign === undefined ? 0 : (Number(hours) * 3600 + Number(minutes) * 60) * (sign === "-" ? -1 : 1);
  const time = new Date(0);
  time.setUTCFullYear(year, month - 1, day);
  time.setUTCHours(hour, minute, second - offset, 0);
  if (time.getUTCFullYear() < 0 || time.getUTCFullYear() > 9999) return text;
  // the fraction as it is written, which can be finer than a Date holds
  const digits = fraction.replace(/0+$/, "");
  return `${time.toISOString().slice(0, 19)}${digits && `.${digits}`}Z`;
}

// fromWire is the JS value of spec/foundation/wire.md's encoding of a value, such that encoding it again gives the same.
export function fromWire(wire) {
  if (Array.isArray(wire)) return wire.map(fromWire);
  if (wire === null || typeof wire !== "object") return wire;
  const [[tag, content]] = Object.entries(wire);
  switch (tag) {
    case "int": {
      const n = BigInt(content);
      return Number.isSafeInteger(Number(n)) ? Number(n) : n;
    }
    case "real":
      return core.real(content === "+Inf" ? Infinity : content === "-Inf" ? -Infinity : Number(content));
    case "date":
      return core.wireDate(content);
    case "data":
      return Uint8Array.from(atob(content), (c) => c.charCodeAt(0));
    case "set":
      return new Set(content.map(fromWire));
    case "dictionary":
      return Object.fromEntries(Object.entries(content).map(([key, value]) => [key, fromWire(value)]));
  }
  throw new TypeError(`moof: ${JSON.stringify(tag)} is not a kind of value`);
}

// The UTF-16 index of the code point at offset, which is how the library counts.
function utf16(text, offset) {
  let index = 0;
  for (; offset > 0; offset--) index += text.codePointAt(index) > 0xffff ? 2 : 1;
  return index;
}

// raise throws the exception for a response that has an error. format gives the format that a position is an offset into.
export function raise(response, format) {
  const { code, message, phase, position } = response.error;
  const Kind = phase === "evaluate" ? PredicateEvaluationError : PredicateParseError;
  throw new Kind(code, message, { phase, position: position === undefined ? undefined : utf16(format(), position), warnings: response.warnings ?? [], values: response.error.values });
}

// a response of a batch is null for an item that was sent as null
const missed = (response) => response?.error?.code === ErrorCode.COMPILED_NOT_CACHED;

const request = (compiled, rest, remember = false) => `{"compiled":${compiled}${rest}${remember ? ',"remember":true}' : "}"}`;

// null keeps the place of a predicate that can't be compiled, since the random numbers of an item depend on its place
const reference = (state) => (state === null ? "null" : state.direct ? state.encoding : `{"id":"${state.id}"}`);

// byReference makes a call by the predicate's id, and makes it again with the encoding if the library has forgotten the id.
function byReference(op, state, rest, read) {
  if (!state.direct) {
    const response = send(op, request(reference(state), rest), read);
    if (!missed(response)) return response;
  }
  return send(op, request(state.encoding, rest, !state.direct), read);
}

// The results of a batch call, which has none when what its items share is wrong.
function resultsOf(response) {
  if (response.results === undefined) raise(response);
  return response.results;
}

// A batch takes a sync iterable. Anything else is refused here, since Array.from, for one, reads most of it as empty.
function requireIterable(items, method) {
  if (typeof items?.[Symbol.iterator] === "function") return;
  const async = typeof items?.[Symbol.asyncIterator] === "function";
  throw new TypeError(`${method}() takes ${async ? "a sync iterable, not an async one: collect its items first" : "an array or another iterable"}`);
}

/*
chunks splits items into the batches to send, reading no further than the chunk being filled. An item too large for a chunk goes alone.

Only the items count toward a chunk's size, not what every chunk repeats, or a large object or variable would leave room for one item at a time.
*/
function* chunks(items, textOf) {
  let chunk = [];
  let size = 0;
  for (const item of items) {
    const length = byteLength(textOf(item)) + 1;
    if (chunk.length > 0 && size + length > CHUNK_BYTES) {
      yield chunk;
      chunk = [];
      size = 0;
    }
    chunk.push(item);
    size += length;
    if (chunk.length === CHUNK_ITEMS || size >= CHUNK_BYTES) {
      yield chunk;
      chunk = [];
      size = 0;
    }
  }
  if (chunk.length > 0) yield chunk;
}

/*
surviving runs one chunk of a batch, and if that traps the instance, runs its items again one at a time so that only the guilty one gets internal-error.

First it makes the call with no items. If that traps too, what the items share is at fault, so they all get the error without each being tried.

One at a time rather than by halves: the guilty item then traps twice instead of once per halving, and the calls for the others are cheap.
*/
function surviving(chunk, run, before) {
  try {
    return run(chunk, before);
  } catch (e) {
    if (e.cause === undefined) throw e;
    const failed = () => ({ error: { code: ErrorCode.INTERNAL_ERROR, message: e.message, phase: "internal" }, warnings: [] });
    if (chunk.length === 1) return [failed()];
    try {
      run([], before);
    } catch (shared) {
      if (shared.cause === undefined) throw shared;
      return chunk.map(failed);
    }
    return chunk.flatMap((item, i) => surviving([item], run, before + i));
  }
}

// One evaluate_all for a chunk, then again for just the predicates whose ids the library had forgotten. The others are null in the second, so that each keeps its place, which its random numbers depend on.
function evaluateChunk(states, rest, seed, before) {
  const results = resultsOf(send("evaluate_all", request(`[${states.map(reference)}]`, rest + randomMember(seed, before))));
  if (!results.some(missed)) return results;
  const again = states.map((state, i) => (missed(results[i]) ? state.encoding : "null"));
  let start = 0;
  for (const chunk of chunks(again, (text) => text)) {
    const answers = resultsOf(send("evaluate_all", request(`[${chunk}]`, rest + randomMember(seed, before + start), true)));
    chunk.forEach((text, n) => {
      if (text !== "null") results[start + n] = answers[n];
    });
    start += chunk.length;
  }
  return results;
}

// The objects as JSON text. An error of the encoder's own, and the stack running out as it follows a value down, are given the index of the object; anything else the object's code throws goes on as it is.
function* encodeObjects(objects) {
  let i = 0;
  for (const object of objects) {
    try {
      yield core.encodeText(object);
    } catch (e) {
      if (e instanceof RangeError && e.message === "Maximum call stack size exceeded") {
        throw new RangeError(`moof: object ${i}: the value is too deep or contains itself`, { cause: e });
      }
      if (!core.isRefusal(e)) throw e;
      throw new e.constructor(`moof: object ${i}${core.pathToBad(object)}: ${e.message}`, { cause: e });
    }
    i++;
  }
}

export const objectMember = (object) => (object === undefined ? "" : `,"object":${core.encodeAt(object, "object")}`);

export function variablesMember(variables, name = "substitutionVariables") {
  const text = core.encodeAt(variables, "variables", true);
  if (!text.startsWith('{"dictionary":')) throw new TypeError(`${name} must be an object of name to value`);
  return `,"variables":${text.slice('{"dictionary":'.length, -1)}`;
}

// inputs is the members a call takes after its predicate and object. The clock is read here, once for all the requests of one call.
export function inputs(variables, options, name) {
  const time = optionsOf(options).now ?? new Date();
  if (typeof time !== "string" && !(time instanceof Date)) throw new TypeError("now must be a Date or a string");
  return `${variables === undefined || variables === null ? "" : variablesMember(variables, name)},"now":${core.quote(time instanceof Date ? core.dateText(time) : time)}`;
}

// The seed that the options give, as a bigint, or undefined.
function givenSeed(options) {
  const given = optionsOf(options).random;
  if (given === undefined || given === null) return undefined;
  if (typeof given !== "bigint" && typeof given !== "number") throw new TypeError("random must be a bigint or an integer");
  if (typeof given === "number" ? !Number.isSafeInteger(given) || given < 0 : given < 0n || given >= 1n << 64n) throw new RangeError("random must be a whole number from 0 to 2^64 - 1, and a bigint above 2^53 - 1");
  return BigInt(given);
}

// The member with the seed, if there is one. In a batch each item's is the call's plus its place, so a part of one is sent that of its first item.
export function randomMember(seed, before = 0) {
  if (seed === undefined) return "";
  return `,"random":"${typeof seed === "number" ? seed + before : BigInt.asUintN(64, seed + BigInt(before))}"`;
}

// Whether the library had no seed for random() or randomn:.
export const unseeded = (response) => response?.error?.code === ErrorCode.RANDOM_NOT_SUPPLIED;

/*
seeder is for one call of the API. What it gives back makes a request, run, with the seed of random() and randomn: to send, or undefined.

The module has no source of random numbers, so it needs a seed from here. Making and sending one for each evaluation would cost a tenth of a short one, so without a seed from the caller none is sent until it is wanted: where `wanted` says that the predicate has asked before, or `asked` finds that the answer asks. The request is then made again. A new seed is a number small enough that a batch can add the place of an item to it.
*/
export function seeder(options) {
  let seed = givenSeed(options);
  return (run, asked, wanted) => {
    if (seed === undefined && !wanted) {
      const answer = run(undefined);
      if (!asked(answer)) return answer;
    }
    return run((seed ??= Math.floor(Math.random() * 2 ** 52)));
  };
}

// An empty release is the default, as in evaluatePredicate().
export function releaseMember(release) {
  if (release === undefined || release === null || release === "") return "";
  if (typeof release !== "string") throw new TypeError("release must be a string");
  return `,"release":${core.quote(release)}`;
}

// optionsOf is a caller's options, which are none if they are undefined or null. Anything else that isn't an object, such as a release without its name, is a mistake that would otherwise go unnoticed.
export function optionsOf(options) {
  if (options === undefined || options === null) return {};
  if (typeof options !== "object" || Array.isArray(options)) throw new TypeError('options must be an object, such as { release: "14.8.7" }');
  return options;
}

// notAnIndex is for the functions that array methods can take as they are: those pass an index where the options are.
export const notAnIndex = (options) => (typeof options === "number" ? undefined : options);

// formatRequest is a request with a format, its arguments and the release of the options.
export function formatRequest(format, args, options) {
  if (!Array.isArray(args)) throw new TypeError("the arguments of a format must be an array");
  const member = releaseMember(optionsOf(options).release);
  // Array.from turns holes into undefined, which is nil
  return core.request(format, { arguments: Array.from(args) }, member === "" ? [] : [member.slice(1)]);
}

const frozenWarnings = (warnings) => Object.freeze(warnings.map((w) => Object.freeze(w)));

// compiledState is what a predicate keeps of the response that made it.
const compiledState = ({ compiled, derived, release, warnings }) => ({
  encoding: compiled,
  id: derived.id,
  direct: byteLength(compiled) > REMEMBERED_BYTES,
  derived,
  release,
  warnings: frozenWarnings(warnings),
  // set once an evaluation has asked for a seed, so that the next ones are sent one at once
  random: false,
});

/*
releaseAskedFor is the release that a compiled predicate was asked for, or null for none, and FROM_FORMAT where it has a format.

It reads only what is before the nodes. Within a string the quotes are escaped, so that is where this is.
*/
function releaseAskedFor(encoding) {
  const head = encoding.slice(0, encoding.indexOf(',"nodes":'));
  return head.endsWith(',"source":null') ? JSON.parse(`${head}}`).requested : FROM_FORMAT;
}

const detailed = (response) => ({ result: response.result, error: response.error ?? null, warnings: response.warnings ?? [], release: response.release });

// What nodes.mjs needs of a predicate: whether something is one, its node with the fields, and whether a constructor's first argument is a node rather than the caller's, or the library has made what is to be constructed.
export let isPredicate;
export let nodeOfPredicate;
export let isMade;
// the release that the expressions of a predicate are handed out for, or "" for the default one
export let releaseOfParts;
// the text-differs of what an expression was made from
export let differencesOf;

export class NSPredicate {
  // what the library has compiled it to, which one made from its parts has once that is needed
  #compiled;
  // why one made from its parts couldn't be compiled, which is remembered as the compiled form is
  #failure;
  #node;
  // what #differences found, once it has been asked
  #others;

  // The response the constructor is to take, and for which class. It is handed over here rather than as an argument, which a subclass could keep and pass again with a response of its own.
  static #pending;

  constructor(node) {
    const pending = NSPredicate.#pending;
    if (pending?.Class === new.target) {
      NSPredicate.#pending = undefined;
      this.#compiled = compiledState(pending.response);
      this.#node = new Node(pending.response.derived.kind);
    } else if (node instanceof Node) {
      this.#node = node;
    } else {
      throw new TypeError("moof: make a predicate with NSPredicate.predicateWithFormat, not new NSPredicate()");
    }
    // bound, so that objects.filter(p.evaluateWithObject) works
    Object.defineProperty(this, "evaluateWithObject", { value: this.evaluateWithObject.bind(this) });
    // Without an own property deepStrictEqual would find any two predicates equal, and structuredClone would make an empty object of one.
    Object.defineProperty(this, "strictIdentity", { get: NSPredicate.#identity, enumerable: true });
  }

  static {
    isPredicate = (value) => typeof value === "object" && value !== null && #node in value;
    nodeOfPredicate = (p) => {
      const node = p.#node;
      if (node.fields === undefined) {
        const { view, text_warnings: textWarnings } = p.#view();
        node.fields = nodeOfPredicate(nodes.readView(view, p.release, [...(textWarnings ?? []), ...node.textWarnings])).fields;
      }
      return node;
    };
    isMade = (Class, argument) => argument instanceof Node || NSPredicate.#pending?.Class === Class;
    releaseOfParts = (p) => (p.#asked === FROM_FORMAT ? p.release : (p.#asked ?? ""));
    differencesOf = (root) => NSPredicate.#differencesOf(root);
  }

  /*
  The text-differs of what a predicate that isn't from a format was made from. A view doesn't show what differs, so the library can't say it of the whole.

  Each node keeps what was said of what it was read from, and a predicate from a format is asked for what is said of it.
  */
  #differences() {
    if (this.#asked === FROM_FORMAT) return [];
    // A predicate never changes, and one that variables are filled in again and again is gone through once.
    this.#others ??= this.#findDifferences();
    return this.#others;
  }

  #findDifferences() {
    return NSPredicate.#differencesOf(this);
  }

  // The same for an expression, which is what differencesOf is for.
  static #differencesOf(root) {
    const found = new Map();
    const seen = new Set();
    const left = [root];
    while (left.length > 0) {
      const next = left.pop();
      if (next === null || typeof next !== "object" || seen.has(next)) continue;
      seen.add(next);
      let warnings = [];
      if (Array.isArray(next)) {
        for (const item of next) left.push(item);
      } else if (isPredicate(next)) {
        warnings = next.#node.textWarnings;
        if (next !== root && next.#asked === FROM_FORMAT) warnings = next.#appleText().warnings;
        else for (const value of Object.values(nodeOfPredicate(next).fields)) left.push(value);
      } else if (nodes.isExpression(next)) {
        const node = nodes.nodeOfExpression(next);
        warnings = node.textWarnings;
        for (const value of Object.values(node.fields)) left.push(value);
      }
      for (const w of warnings) if (w.code === "text-differs") found.set(w.message, w);
    }
    return [...found.values()];
  }

  // A predicate that was made from this one has the text-differs that the library can't say of it.
  #keepDifferences(made) {
    const differences = this.#differences();
    if (differences.length > 0) made.#node.textWarnings = differences;
    return made;
  }

  // The class to make: the one that was asked for if it is the caller's own, unless it is for the other kind, and otherwise the one of the kind.
  static #classFor(Class, kind) {
    const ofKind = CLASSES[kind];
    let own = Class;
    while (!Object.values(CLASSES).includes(own)) own = Object.getPrototypeOf(own);
    return Class !== own && (ofKind === own || ofKind.prototype instanceof own) ? Class : ofKind;
  }

  // Makes one of the calls that answer with a predicate. Frozen here rather than in the constructor, so that a subclass can have fields.
  static #make(asked, op, body, format) {
    const response = send(op, body, readExact);
    if (response.error !== undefined) raise(response, format);
    const Class = NSPredicate.#classFor(asked, response.derived.kind);
    // the previous one is put back for a subclass constructor that makes a predicate before it calls super()
    const previous = NSPredicate.#pending;
    NSPredicate.#pending = { Class, response };
    try {
      return Object.freeze(new Class());
    } finally {
      NSPredicate.#pending = previous;
    }
  }

  // The compiled form, which one made from its parts gets here. That fails if it can't be one.
  get #state() {
    if (this.#compiled === undefined) {
      // a new error each time, with its own stack
      const failed = this.#failure;
      if (failed !== undefined) throw new failed.constructor(failed.code, failed.message, failed);
      try {
        const response = send("compile_view", `{"view":${nodes.viewText(this)}${releaseMember(this.#node.release)}}`, readExact);
        if (response.error !== undefined) raise(response);
        this.#compiled = compiledState(response);
      } catch (e) {
        if (e instanceof PredicateError) this.#failure = e;
        throw e;
      }
    }
    return this.#compiled;
  }

  // The result of one that can't be compiled, as evaluateDetailed gives it, or undefined for one that can.
  #refusal() {
    try {
      this.#state;
      return undefined;
    } catch (e) {
      if (!(e instanceof PredicateError)) throw e;
      const { code, message, phase, position, warnings } = e;
      return detailed({ error: { code, message, phase, ...(position !== undefined && { position }) }, warnings: [...warnings] });
    }
  }

  #view() {
    const response = byReference("view", this.#state, "", readExact);
    if (response.error !== undefined) raise(response);
    return response;
  }

  // The response of predicate_format: for the compiled predicate, or for the view of one made from parts that can't be compiled.
  #appleText() {
    const response = this.#refusal() === undefined ? byReference("predicate_format", this.#state, "") : send("predicate_format", `{"view":${nodes.viewText(this)}${releaseMember(this.#node.release)}}`);
    if (response.error !== undefined) raise(response);
    return response;
  }

  // The release that one without a format was asked for, or null, and FROM_FORMAT for one with a format.
  get #asked() {
    // one that was read from a view without a release isn't compiled, and none was asked for
    if (this.#node.release === undefined) this.#node.release = this.#compiled === undefined ? null : releaseAskedFor(this.#compiled.encoding);
    return this.#node.release;
  }

  static #identity() {
    const release = this.#asked;
    const key = release === FROM_FORMAT ? this.#state.derived.key : JSON.stringify({ release, view: nodes.viewText(this) });
    return Object.freeze({ key, unclonable: useToJSONAndFromJSON });
  }

  static #stateOf(other, method) {
    if (!isPredicate(other)) throw new TypeError(`moof: ${method}() takes an NSPredicate`);
    return other.#state;
  }

  static #compile(Class, op, format, args, options) {
    return NSPredicate.#make(Class, op, formatRequest(format, args, options), () => format);
  }

  // Loading and moving a predicate can report a position in the format it was made from, which its encoding holds.
  static #reread(Class, op, body, encoding) {
    return NSPredicate.#make(Class, op, body, () => JSON.parse(encoding).source.format);
  }

  static predicateWithFormat(format, argumentArray = [], options) {
    return NSPredicate.#compile(this, "compile", format, argumentArray, options);
  }

  static predicateWithValue(value, options) {
    if (typeof value !== "boolean") throw new TypeError("predicateWithValue() takes a boolean");
    return NSPredicate.#compile(this, "compile", value ? "TRUEPREDICATE" : "FALSEPREDICATE", [], options);
  }

  static fromCanonical(format, args = [], options) {
    return NSPredicate.#compile(this, "compile_canonical", format, args, options);
  }

  static fromJSON(text) {
    if (typeof text !== "string") throw new TypeError("fromJSON() takes the string that toJSON() returned");
    return NSPredicate.#reread(this, "decode", request(JSON.stringify(text), ""), text);
  }

  static evaluateAll(predicates, object, substitutionVariables, options) {
    requireIterable(predicates, "evaluateAll");
    const states = [];
    // what each predicate's result is, which is filled in below for those that compile
    const results = Array.from(predicates, (p, i) => {
      if (!isPredicate(p)) throw new TypeError(`moof: predicate ${i} is not an NSPredicate`);
      const refused = p.#refusal();
      states.push(refused === undefined ? p.#state : null);
      return refused;
    });
    const rest = objectMember(object) + inputs(substitutionVariables, options);
    const seeded = seeder(options);
    const run = (part, before) => {
      const asked = (results) => {
        results.forEach((result, i) => unseeded(result) && (part[i].random = true));
        return results.some(unseeded);
      };
      return seeded((seed) => evaluateChunk(part, rest, seed, before), asked, part.some((state) => state?.random));
    };
    const answers = [];
    for (const chunk of chunks(states, reference)) answers.push(...surviving(chunk, run, answers.length));
    // without items, one call still has the library read what they would share
    if (states.length === 0) run([], 0);
    return results.map((refused, i) => refused ?? detailed(answers[i]));
  }

  get release() {
    return this.#state.release;
  }

  get warnings() {
    return this.#state.warnings;
  }

  get canonicalFormat() {
    const { format, arguments: args } = this.#state.derived.canonical;
    return { format, arguments: args.map((a) => ("keypath" in a ? core.keyPath(a.keypath) : fromWire(a.value))) };
  }

  get canonicalWarnings() {
    return frozenWarnings(this.#state.derived.canonical.warnings ?? []);
  }

  get predicateFormat() {
    return this.#appleText().format;
  }

  get predicateFormatWarnings() {
    const own = this.#appleText().warnings;
    const inherited = this.#differences().filter((w) => !own.some((o) => o.code === w.code && o.message === w.message));
    return frozenWarnings([...own, ...inherited]);
  }

  get hash() {
    if (this.#asked !== FROM_FORMAT) return nodes.hashOf(this);
    return BigInt(`0x${this.#state.derived.key.slice(0, 16)}`);
  }

  #evaluate(object, substitutionVariables, options) {
    const state = this.#state;
    const rest = objectMember(object) + inputs(substitutionVariables, options);
    const asked = (response) => unseeded(response) && (state.random = true);
    return seeder(options)((seed) => byReference("evaluate", state, rest + randomMember(seed)), asked, state.random);
  }

  evaluateWithObject(object, substitutionVariables, options) {
    // An array method passes an index and the array after the object.
    const response = typeof substitutionVariables === "number" ? this.#evaluate(object) : this.#evaluate(object, substitutionVariables, options);
    if (response.error !== undefined) raise(response);
    return response.result;
  }

  evaluateDetailed(object, substitutionVariables, options) {
    return this.#refusal() ?? detailed(this.#evaluate(object, substitutionVariables, options));
  }

  evaluateMany(objects, substitutionVariables, options) {
    requireIterable(objects, "evaluateMany");
    const state = this.#state;
    const rest = inputs(substitutionVariables, options);
    const seeded = seeder(options);
    const asked = (results) => results.some(unseeded) && (state.random = true);
    const run = (part, before) => seeded((seed) => resultsOf(byReference("evaluate_many", state, `,"objects":[${part}]${rest}${randomMember(seed, before)}`)), asked, state.random);
    const results = [];
    for (const chunk of chunks(encodeObjects(objects), (text) => text)) results.push(...surviving(chunk, run, results.length));
    if (results.length === 0) run([], 0);
    return results.map(detailed);
  }

  withRelease(release) {
    const { encoding } = this.#state;
    return this.#keepDifferences(NSPredicate.#reread(this.constructor, "with_release", request(encoding, releaseMember(release)), encoding));
  }

  predicateWithSubstitutionVariables(substitutionVariables) {
    const { encoding } = this.#state;
    return this.#keepDifferences(NSPredicate.#reread(this.constructor, "with_substitution_variables", request(encoding, variablesMember(substitutionVariables)), encoding));
  }

  equals(other) {
    if (!isPredicate(other) || this.#asked !== other.#asked) return false;
    return this.#asked === FROM_FORMAT ? this.#state.derived.key === other.#state.derived.key : nodes.sameNodes(this, other);
  }

  isEqual(other) {
    const [a, b] = [this.#state.derived, NSPredicate.#stateOf(other, "isEqual").derived];
    if (a.apple_key !== b.apple_key) return false;
    // a real past 2^53 is equal to several integers that aren't equal to each other
    const others = b.apple_numbers ?? [];
    return (a.apple_numbers ?? []).every((n, i) => n === null || (others[i] ?? n) === n);
  }

  sameTree(other) {
    return this.#state.derived.tree_key === NSPredicate.#stateOf(other, "sameTree").derived.tree_key;
  }

  toJSON() {
    return this.#state.encoding;
  }

  // description, which is predicateFormat. One that has none says why, so that printing never throws.
  toString() {
    try {
      return this.predicateFormat;
    } catch (e) {
      return `<${this.constructor?.name ?? "NSPredicate"} with no predicateFormat: ${e?.message ?? e}>`;
    }
  }

  [Symbol.for("nodejs.util.inspect.custom")](depth, options, inspect) {
    let shown;
    try {
      shown = { format: this.predicateFormat, release: this.release };
    } catch (e) {
      if (!(e instanceof PredicateParseError || e instanceof RangeError)) throw e;
      return nodes.inspectParts(this, depth, options, inspect);
    }
    return `${this.constructor.name} ${inspect(shown, options)}`;
  }
}

CLASSES.constant = NSPredicate;
