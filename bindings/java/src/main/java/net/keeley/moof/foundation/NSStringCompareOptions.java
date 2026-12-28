package net.keeley.moof.foundation;

/** The bits of Apple's NSStringCompareOptions, how two strings are compared, to be joined with {@code |}. */
public final class NSStringCompareOptions {
  /** 1 */
  public static final long NSCaseInsensitiveSearch = 1L;
  /** 2 */
  public static final long NSLiteralSearch = 2L;
  /** 4. It has no effect in a comparison, as on a Mac. */
  public static final long NSBackwardsSearch = 4L;
  /** 8. It has no effect in a comparison, as on a Mac. */
  public static final long NSAnchoredSearch = 8L;
  /** 64 */
  public static final long NSNumericSearch = 64L;
  /** 128 */
  public static final long NSDiacriticInsensitiveSearch = 128L;
  /** 256 */
  public static final long NSWidthInsensitiveSearch = 256L;
  /** 512 */
  public static final long NSForcedOrderingSearch = 512L;
  /** 1024. It has no effect in a comparison, as on a Mac. */
  public static final long NSRegularExpressionSearch = 1024L;

  private NSStringCompareOptions() {}
}
