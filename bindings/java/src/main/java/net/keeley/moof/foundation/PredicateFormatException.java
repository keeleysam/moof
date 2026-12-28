package net.keeley.moof.foundation;

import java.util.List;

/** A predicate that can't be made: the format or the release is wrong, or a stored encoding or a request can't be read. It is what {@code predicateWithFormat:} raises {@code NSInvalidArgumentException} for. The error's phase is {@code request}, {@code release} or {@code parse}. */
public final class PredicateFormatException extends PredicateErrorException {
  private static final long serialVersionUID = 1L;

  PredicateFormatException(PredicateError error, List<Warning> warnings) {
    super(error, warnings);
  }
}
