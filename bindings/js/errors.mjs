// The exceptions of the library. A value that can't be encoded or isn't of the right type is a TypeError or RangeError instead.

/** An error the library reports, such as for a pattern that isn't a regular expression or a range outside of a string. */
export class FoundationError extends Error {
  constructor(code, message, { phase, values = {} } = {}) {
    super(message);
    this.code = code;
    this.phase = phase;
    this.values = values;
  }
}

/** An error the library reports for a predicate. */
export class PredicateError extends FoundationError {
  constructor(code, message, { phase, position, warnings = [], values } = {}) {
    super(code, message, { phase, values });
    this.position = position;
    this.warnings = warnings;
  }
}

/** A predicate that couldn't be made or read. */
export class PredicateParseError extends PredicateError {}

/** A predicate that couldn't answer. */
export class PredicateEvaluationError extends PredicateError {}

FoundationError.prototype.name = "FoundationError";
PredicateError.prototype.name = "PredicateError";
PredicateParseError.prototype.name = "PredicateParseError";
PredicateEvaluationError.prototype.name = "PredicateEvaluationError";
