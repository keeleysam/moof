package net.keeley.moof.foundation;

import java.util.Map;
import java.util.Objects;

/** One match of a regular expression. */
public final class NSTextCheckingResult {
  // a location and a length for the match and then for each group, with -1 as the location of a group that took no part
  final int[] ranges;
  private final Map<String, Integer> names;
  private final String string;

  NSTextCheckingResult(int[] ranges, Map<String, Integer> names, String string) {
    this.ranges = ranges;
    this.names = names;
    this.string = string;
  }

  private static final NSRange NOT_FOUND = new NSRange(NSRange.NSNotFound, 0);

  /** {@code range}, that of the whole match. */
  public NSRange range() {
    return rangeAtIndex(0);
  }

  /** {@code numberOfRanges}: one for the whole match and one for each group. */
  public int numberOfRanges() {
    return ranges.length / 2;
  }

  /**
  {@code rangeAtIndex:}, the range of a group, and of the whole match for 0. The location is {@link NSRange#NSNotFound} for a group that took no part.

  @throws IndexOutOfBoundsException for an index that there is no range for, where Apple's raises an exception
  */
  public NSRange rangeAtIndex(int index) {
    Objects.checkIndex(index, numberOfRanges());
    return ranges[2 * index] < 0 ? NOT_FOUND : new NSRange(ranges[2 * index], ranges[2 * index + 1]);
  }

  /** {@code rangeWithName:}, the range of the group with that name. The location is {@link NSRange#NSNotFound} if there is no such group, or if it took no part. */
  public NSRange rangeWithName(String name) {
    Integer index = names.get(Objects.requireNonNull(name, "name"));
    return index == null ? NOT_FOUND : rangeAtIndex(index);
  }

  /** The text of the whole match. It is an extra, which Apple's doesn't have, as are the other two. */
  public String text() {
    return text(0);
  }

  /** The text of a group, or null for one that took no part and for one that the pattern doesn't have. */
  public String text(int group) {
    if (group < 0 || group >= numberOfRanges() || ranges[2 * group] < 0) {
      return null;
    }
    return string.substring(ranges[2 * group], ranges[2 * group] + ranges[2 * group + 1]);
  }

  /** The text of the group with that name, or null where {@link #text(int)} is, and for a name that no group has. */
  public String text(String name) {
    Integer index = names.get(Objects.requireNonNull(name, "name"));
    return index == null ? null : text(index);
  }

  @Override
  public String toString() {
    StringBuilder b = new StringBuilder("NSTextCheckingResult[");
    for (int i = 0; i < numberOfRanges(); i++) {
      b.append(i == 0 ? "" : ", ").append('{').append(rangeAtIndex(i).location()).append(", ").append(rangeAtIndex(i).length()).append('}');
    }
    return b.append(']').toString();
  }
}
