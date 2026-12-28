package net.keeley.moof.foundation;

import java.util.List;

/** The outcome of {@link Foundation#evaluatePredicate}. {@code error} is set when the predicate couldn't be parsed or evaluated, and then {@code value} is false, so look at {@code error} first. */
public record PredicateResult(boolean value, PredicateError error, List<Warning> warnings, String release) {}
