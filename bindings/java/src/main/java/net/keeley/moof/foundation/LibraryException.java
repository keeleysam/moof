package net.keeley.moof.foundation;

/** A failure of the library itself (a bug in it, or a response that can't be read), as opposed to a predicate that is wrong, which comes back as {@link PredicateResult#error()} or as a {@link PredicateErrorException}. */
public final class LibraryException extends FoundationException {
  private static final long serialVersionUID = 1L;

  /** A failure that the message describes. */
  public LibraryException(String message) {
    this(message, null);
  }

  /** A failure that has another behind it. */
  public LibraryException(String message, Throwable cause) {
    super(message, cause);
  }
}
