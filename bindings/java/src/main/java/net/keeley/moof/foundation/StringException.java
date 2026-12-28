package net.keeley.moof.foundation;

import java.util.Map;

/**
A regular expression or a comparison of strings has no answer: a pattern that isn't a regular expression, a range outside of the string, options that don't exist, or a search that was given up.

A failure of the library itself is an {@link LibraryException} instead.
*/
public final class StringException extends FoundationException {
  private static final long serialVersionUID = 1L;

  private final String code;
  private final String phase;
  private final Map<String, String> values;

  StringException(String code, String message, String phase, Map<String, String> values) {
    super("moof: " + code + ": " + message, null);
    this.code = code;
    this.phase = phase;
    this.values = Map.copyOf(values);
  }

  /** One of the codes of {@link ErrorCode}, or another string for a code this version doesn't list. */
  public String code() {
    return code;
  }

  /** Where it happened: {@code parse}, {@code evaluate} or {@code request}. */
  public String phase() {
    return phase;
  }

  /** The parts of the message by name, such as ICU's name for what is wrong with a regular expression, as {@code error}. */
  public Map<String, String> values() {
    return values;
  }
}
