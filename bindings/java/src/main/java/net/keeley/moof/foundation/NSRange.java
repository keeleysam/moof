package net.keeley.moof.foundation;

/**
A part of a string: where it starts and how long it is, both in UTF-16 code units, which is how a Java String counts. So {@code s.substring(r.location(), r.location() + r.length())} is its text, for a range that is found.

A range outside of the string that it is used on is refused there, not here.
*/
public record NSRange(int location, int length) {
  /** The location of a range that isn't there. */
  public static final int NSNotFound = Integer.MAX_VALUE;
}
