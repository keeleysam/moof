package net.keeley.moof.foundation;

import java.util.List;

/** A predicate that is wrong, with its {@link #error} and {@link #warnings}: a {@link PredicateFormatException} or a {@link PredicateEvaluationException}. Catch this for either, and not a failure of the library itself. */
public abstract sealed class PredicateErrorException extends FoundationException permits PredicateFormatException, PredicateEvaluationException {
  private static final long serialVersionUID = 1L;

  private final PredicateError error;
  private final List<Warning> warnings;

  PredicateErrorException(PredicateError error, List<Warning> warnings) {
    super("moof: " + error, null);
    this.error = error;
    this.warnings = List.copyOf(warnings);
  }

  /** What is wrong. */
  public PredicateError error() {
    return error;
  }

  /** The warnings of the call that failed. */
  public List<Warning> warnings() {
    return warnings;
  }
}
