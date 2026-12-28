package net.keeley.moof.foundation;

import java.time.Instant;
import java.util.List;
import java.util.Map;

/** The inputs of {@link Foundation#evaluatePredicate} and {@link Foundation#parsePredicate} beyond the format. Every setter returns this. */
public final class PredicateOptions {
  List<?> arguments;
  Object object;
  Map<String, ?> variables;
  String release;
  Instant now;
  Long random;

  /** Fills %K (use {@link KeyPath}) and %@ and the other placeholders, in order. */
  public PredicateOptions arguments(List<?> arguments) {
    this.arguments = arguments;
    return this;
  }

  /** What key paths are read from. */
  public PredicateOptions object(Object object) {
    this.object = object;
    return this;
  }

  /** The values of $name. */
  public PredicateOptions variables(Map<String, ?> variables) {
    this.variables = variables;
    return this;
  }

  /** The macOS release to behave as, by name, build or version. Null or empty means the default. */
  public PredicateOptions release(String release) {
    this.release = release;
    return this;
  }

  /** What now() returns. Null means {@link Instant#now()}. */
  public PredicateOptions now(Instant now) {
    this.now = now;
    return this;
  }

  /** The seed of {@code random()} and {@code randomn:}, with which they give the same numbers each time. It is unsigned, so every long is a seed and -1 is 2^64 - 1. Without it each call makes a new one. */
  public PredicateOptions random(long random) {
    this.random = random;
    return this;
  }
}
