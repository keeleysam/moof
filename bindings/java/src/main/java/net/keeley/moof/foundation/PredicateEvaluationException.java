package net.keeley.moof.foundation;

import java.util.List;

/** A predicate that can't answer, where {@code evaluateWithObject:} raises an exception, or {@code isEqual:} has no recorded answer. The error's phase is {@code evaluate}. */
public final class PredicateEvaluationException extends PredicateErrorException {
  private static final long serialVersionUID = 1L;

  PredicateEvaluationException(PredicateError error, List<Warning> warnings) {
    super(error, warnings);
  }
}
