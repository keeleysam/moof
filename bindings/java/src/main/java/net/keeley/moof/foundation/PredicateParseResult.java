package net.keeley.moof.foundation;

import java.util.List;

/** The outcome of {@link Foundation#parsePredicate}. The warnings are those that a predicate compiled from the format has, such as bare-word. */
public record PredicateParseResult(boolean ok, PredicateError error, List<Warning> warnings) {}
