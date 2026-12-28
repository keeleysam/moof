package net.keeley.moof.foundation;

import java.util.Objects;

/**
Apple's NSComparisonPredicate. A predicate that compares two expressions is one, whether it is made from a format or from parts.

<pre>{@code
NSComparisonPredicate adult = NSComparisonPredicate.predicateWithLeftExpression(
    NSExpression.expressionForKeyPath("age"), NSExpression.expressionForConstantValue(18),
    NSComparisonPredicateModifier.NSDirectPredicateModifier, NSPredicateOperatorType.NSGreaterThanOrEqualToPredicateOperatorType, 0);
boolean ok = adult.evaluateWithObject(Map.of("age", 30));
}</pre>

One made from parts is compiled by the first method that needs that, so one that the library can't compile can still be looked at and compared, and it is using it that throws {@link PredicateFormatException}.
*/
public final class NSComparisonPredicate extends NSPredicate {
  NSComparisonPredicate(State state, String builtFor) {
    super(state, builtFor);
  }

  NSComparisonPredicate(Object[] fields, String release) {
    super(fields, release);
  }

  /** {@code predicateWithLeftExpression:rightExpression:modifier:type:options:} for the default release. */
  public NSComparisonPredicate(NSExpression leftExpression, NSExpression rightExpression, NSComparisonPredicateModifier modifier, NSPredicateOperatorType type, long options) {
    this(leftExpression, rightExpression, modifier, type, options, null);
  }

  /**
  The same for a macOS release.

  @param options the bits of {@link NSComparisonPredicateOptions}
  @param release the macOS release to behave as, by name, build or version; null or empty means the default
  @throws IllegalArgumentException if the options are negative
  */
  public NSComparisonPredicate(NSExpression leftExpression, NSExpression rightExpression, NSComparisonPredicateModifier modifier, NSPredicateOperatorType type, long options, String release) {
    super(parts(leftExpression, rightExpression, modifier, type, options), release);
  }

  private static Object[] parts(NSExpression leftExpression, NSExpression rightExpression, NSComparisonPredicateModifier modifier, NSPredicateOperatorType type, long options) {
    if (options < 0) {
      throw new IllegalArgumentException("moof: options can't be " + options);
    }
    return new Object[] {
      Objects.requireNonNull(leftExpression, "leftExpression"), Objects.requireNonNull(rightExpression, "rightExpression"),
      Objects.requireNonNull(modifier, "modifier"), Objects.requireNonNull(type, "type"),
      // Apple drops them for a BETWEEN
      type.equals(NSPredicateOperatorType.NSBetweenPredicateOperatorType) ? 0L : options};
  }

  /** {@code predicateWithLeftExpression:rightExpression:modifier:type:options:}. */
  public static NSComparisonPredicate predicateWithLeftExpression(NSExpression leftExpression, NSExpression rightExpression, NSComparisonPredicateModifier modifier, NSPredicateOperatorType type, long options) {
    return new NSComparisonPredicate(leftExpression, rightExpression, modifier, type, options);
  }

  /** The same for a macOS release, by name, build or version; null or empty means the default. */
  public static NSComparisonPredicate predicateWithLeftExpression(NSExpression leftExpression, NSExpression rightExpression, NSComparisonPredicateModifier modifier, NSPredicateOperatorType type, long options,
      String release) {
    return new NSComparisonPredicate(leftExpression, rightExpression, modifier, type, options, release);
  }

  /** {@code leftExpression}. */
  public NSExpression leftExpression() {
    return side("left_expression");
  }

  /** {@code rightExpression}. */
  public NSExpression rightExpression() {
    return side("right_expression");
  }

  /** One of the expressions, for the release of this predicate, so that it prints as it does in here. */
  private NSExpression side(String name) {
    return ((NSExpression) field(name)).at(releaseOfParts());
  }

  /** {@code comparisonPredicateModifier}. */
  public NSComparisonPredicateModifier comparisonPredicateModifier() {
    return (NSComparisonPredicateModifier) field("comparison_predicate_modifier");
  }

  /** {@code predicateOperatorType}. */
  public NSPredicateOperatorType predicateOperatorType() {
    return (NSPredicateOperatorType) field("predicate_operator_type");
  }

  /** {@code options}: the bits of {@link NSComparisonPredicateOptions}. */
  public long options() {
    return (Long) field("options");
  }

  @Override
  ViewKinds kind() {
    return ViewKinds.COMPARISON;
  }
}
