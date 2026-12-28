package net.keeley.moof.foundation;

/** Apple's NSComparisonResult, the order of two things. */
public enum NSComparisonResult implements Numbered {
  NSOrderedAscending(-1),
  NSOrderedSame(0),
  NSOrderedDescending(1);

  private final long rawValue;

  NSComparisonResult(long rawValue) {
    this.rawValue = rawValue;
  }

  /** Apple's number: -1, 0 or 1. */
  @Override
  public long rawValue() {
    return rawValue;
  }
}
