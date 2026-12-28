package net.keeley.moof.foundation;

/** The bits of Apple's NSMatchingOptions, how one search matches, to be joined with {@code |}. The two that are about reporting progress to a block aren't here. */
public final class NSMatchingOptions {
  /** 4 */
  public static final long NSMatchingAnchored = 4L;
  /** 8. Lookahead and {@code \b} can see past the end of the range. Lookbehind sees what is before it either way. */
  public static final long NSMatchingWithTransparentBounds = 8L;
  /** 16 */
  public static final long NSMatchingWithoutAnchoringBounds = 16L;

  private NSMatchingOptions() {}
}
