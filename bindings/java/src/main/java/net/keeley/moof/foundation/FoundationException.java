package net.keeley.moof.foundation;

/**
What the library throws. A {@link PredicateErrorException} is a predicate that is wrong, a {@link StringException} is a regular expression or a comparison of strings that has no answer, and an {@link LibraryException} is a failure of the library itself.

Mistakes in the caller's own values, such as an object of a type that can't be encoded, are {@link IllegalArgumentException}. That isn't one of these.
*/
public abstract class FoundationException extends RuntimeException {
  private static final long serialVersionUID = 1L;

  FoundationException(String message, Throwable cause) {
    super(message, cause);
  }
}
