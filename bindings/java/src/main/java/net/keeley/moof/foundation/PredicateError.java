package net.keeley.moof.foundation;

import java.io.Serializable;

/**
An error the library reports for a predicate. {@code phase} and {@code position} are null when the library gives none.

{@code position} is an offset into the format in Unicode code points, not in Java chars: {@code format.offsetByCodePoints(0, position)} is the index of the char.
*/
public record PredicateError(String code, String message, String phase, Integer position) implements Serializable {
  @Override
  public String toString() {
    return code + ": " + message;
  }
}
