package net.keeley.moof.foundation;

/** Marks an argument as the key path of a %K placeholder rather than a value. */
public record KeyPath(String path) {
  public KeyPath {
    if (path == null) {
      throw new IllegalArgumentException("moof: a key path is null");
    }
  }
}
