package net.keeley.moof.foundation;

import java.time.Instant;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Objects;

/** The inputs of an evaluation of an {@link NSPredicate} beyond the object. It can't be changed, so one can be kept and shared between threads. */
public final class EvalOptions {
  static final EvalOptions NONE = builder().build();

  final Map<String, ?> variables;
  final Instant now;
  final Long random;

  private EvalOptions(Builder b) {
    this.variables = b.variables;
    this.now = b.now;
    this.random = b.random;
  }

  /** Starts with no variables, {@code now()} as the time of the call and new random numbers for each call. */
  public static Builder builder() {
    return new Builder();
  }

  /** Builds {@link EvalOptions}. Every setter returns this. */
  public static final class Builder {
    private Map<String, ?> variables;
    private Instant now;
    private Long random;

    private Builder() {}

    /** The values of $name, as {@code substitutionVariables:} of {@code evaluateWithObject:substitutionVariables:}. The map is copied, and the values in it aren't. */
    public Builder variables(Map<String, ?> variables) {
      this.variables = Collections.unmodifiableMap(new LinkedHashMap<String, Object>(Objects.requireNonNull(variables, "variables")));
      return this;
    }

    /** What {@code now()} returns. Without it each call reads the clock once, so a batch has one time. */
    public Builder now(Instant now) {
      this.now = Objects.requireNonNull(now, "now");
      return this;
    }

    /** The seed of {@code random()} and {@code randomn:}, with which they give the same numbers each time. It is unsigned, so every long is a seed and -1 is 2^64 - 1. Without it each call makes a new one. In a batch each object or predicate has numbers of its own. */
    public Builder random(long random) {
      this.random = random;
      return this;
    }

    /** The options as they are set now. */
    public EvalOptions build() {
      return new EvalOptions(this);
    }
  }
}
