package net.keeley.moof.foundation;

/** The bits of Apple's NSRegularExpressionOptions, how a pattern is read, to be joined with {@code |}. */
public final class NSRegularExpressionOptions {
  /** 1 */
  public static final long NSRegularExpressionCaseInsensitive = 1L;
  /** 2 */
  public static final long NSRegularExpressionAllowCommentsAndWhitespace = 2L;
  /** 4 */
  public static final long NSRegularExpressionIgnoreMetacharacters = 4L;
  /** 8 */
  public static final long NSRegularExpressionDotMatchesLineSeparators = 8L;
  /** 16 */
  public static final long NSRegularExpressionAnchorsMatchLines = 16L;
  /** 32 */
  public static final long NSRegularExpressionUseUnixLineSeparators = 32L;
  /** 64 */
  public static final long NSRegularExpressionUseUnicodeWordBoundaries = 64L;

  private NSRegularExpressionOptions() {}
}
