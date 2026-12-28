package net.keeley.moof.foundation;

import java.util.List;
import java.util.Objects;

/**
Apple's NSCompoundPredicate: AND, OR or NOT of other predicates, whether it is made from a format or from parts.

<pre>{@code
NSPredicate either = NSCompoundPredicate.orPredicateWithSubpredicates(List.of(
    NSPredicate.predicateWithFormat("age < 13"), NSPredicate.predicateWithFormat("age >= 65")));
}</pre>

One made from parts is compiled by the first method that needs that, as an {@link NSComparisonPredicate} is.
*/
public final class NSCompoundPredicate extends NSPredicate {
  NSCompoundPredicate(State state, String builtFor) {
    super(state, builtFor);
  }

  NSCompoundPredicate(Object[] fields, String release) {
    super(fields, release);
  }

  /** {@code initWithType:subpredicates:} for the default release. The list is copied. */
  public NSCompoundPredicate(NSCompoundPredicateType type, List<? extends NSPredicate> subpredicates) {
    this(type, subpredicates, null);
  }

  /** The same for a macOS release, by name, build or version; null or empty means the default. */
  public NSCompoundPredicate(NSCompoundPredicateType type, List<? extends NSPredicate> subpredicates, String release) {
    super(new Object[] {Objects.requireNonNull(type, "type"), List.<NSPredicate>copyOf(Objects.requireNonNull(subpredicates, "subpredicates"))}, release);
  }

  /** {@code andPredicateWithSubpredicates:}. */
  public static NSCompoundPredicate andPredicateWithSubpredicates(List<? extends NSPredicate> subpredicates) {
    return andPredicateWithSubpredicates(subpredicates, null);
  }

  /** {@code andPredicateWithSubpredicates:} for a macOS release. */
  public static NSCompoundPredicate andPredicateWithSubpredicates(List<? extends NSPredicate> subpredicates, String release) {
    return new NSCompoundPredicate(NSCompoundPredicateType.NSAndPredicateType, subpredicates, release);
  }

  /** {@code orPredicateWithSubpredicates:}. */
  public static NSCompoundPredicate orPredicateWithSubpredicates(List<? extends NSPredicate> subpredicates) {
    return orPredicateWithSubpredicates(subpredicates, null);
  }

  /** {@code orPredicateWithSubpredicates:} for a macOS release. */
  public static NSCompoundPredicate orPredicateWithSubpredicates(List<? extends NSPredicate> subpredicates, String release) {
    return new NSCompoundPredicate(NSCompoundPredicateType.NSOrPredicateType, subpredicates, release);
  }

  /** {@code notPredicateWithSubpredicate:}. */
  public static NSCompoundPredicate notPredicateWithSubpredicate(NSPredicate predicate) {
    return notPredicateWithSubpredicate(predicate, null);
  }

  /** {@code notPredicateWithSubpredicate:} for a macOS release. */
  public static NSCompoundPredicate notPredicateWithSubpredicate(NSPredicate predicate, String release) {
    return new NSCompoundPredicate(NSCompoundPredicateType.NSNotPredicateType, List.of(Objects.requireNonNull(predicate, "predicate")), release);
  }

  /** {@code compoundPredicateType}. */
  public NSCompoundPredicateType compoundPredicateType() {
    return (NSCompoundPredicateType) field("compound_predicate_type");
  }

  /** {@code subpredicates}. */
  @SuppressWarnings("unchecked")
  public List<NSPredicate> subpredicates() {
    return (List<NSPredicate>) field("subpredicates");
  }

  @Override
  ViewKinds kind() {
    return ViewKinds.COMPOUND;
  }
}
