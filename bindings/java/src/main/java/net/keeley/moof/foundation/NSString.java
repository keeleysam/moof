package net.keeley.moof.foundation;

/** What is here of Apple's NSString: the comparison of two strings. */
public final class NSString {
  private NSString() {}

  /** {@code compare:options:} with no options. */
  public static NSComparisonResult compare(String a, String b) {
    return compare(a, b, 0, null);
  }

  /** {@code compare:options:}, with the bits of {@link NSStringCompareOptions}. */
  public static NSComparisonResult compare(String a, String b, long options) {
    return compare(a, b, options, null);
  }

  /**
  {@code compare:options:range:}: the order of the part of {@code a} that the range names and all of {@code b}. A null range is all of {@code a}.

  @throws StringException for options that don't exist and for a range outside of {@code a}, where NSString raises an exception
  */
  public static NSComparisonResult compare(String a, String b, long options, NSRange range) {
    return StringCalls.compare(a, b, options, range);
  }
}
