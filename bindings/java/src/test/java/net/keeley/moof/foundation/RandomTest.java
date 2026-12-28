package net.keeley.moof.foundation;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.function.Supplier;
import java.util.stream.IntStream;
import org.junit.jupiter.api.Test;

/** The seed of random() and randomn:. */
class RandomTest {
  // true for about half of all seeds, so what many of them give tells two seeds apart
  private static NSPredicate coin() {
    return NSPredicate.predicateWithFormat("randomn:(2) == 0");
  }

  private static EvalOptions seeded(long random) {
    return EvalOptions.builder().random(random).build();
  }

  private static List<Boolean> values(List<PredicateResult> results) {
    return results.stream().map(r -> {
      assertEquals(null, r.error());
      return r.value();
    }).toList();
  }

  @Test
  void theSameSeedGivesTheSameNumbers() {
    for (Map.Entry<String, Boolean> c : Map.of("randomn:(1000) == 718", true, "random() == 0.5665615750476718", true, "randomn:(1000) == 719", false).entrySet()) {
      NSPredicate p = NSPredicate.predicateWithFormat(c.getKey());
      List<Boolean> got = List.of(
          p.evaluateWithObject(null, seeded(1)),
          Foundation.evaluatePredicate(c.getKey(), new PredicateOptions().random(1)).value(),
          values(p.evaluateMany(Collections.singletonList(null), seeded(1))).get(0),
          values(NSPredicate.evaluateAll(List.of(p), null, seeded(1))).get(0));
      assertEquals(Collections.nCopies(4, c.getValue()), got, c.getKey());
    }
    NSExpression random = NSExpression.expressionWithFormat("random()");
    assertEquals(0.5665615750476718, random.expressionValueWithObject(null, seeded(1)));
    assertNotEquals(0.5665615750476718, random.expressionValueWithObject(null, EvalOptions.builder().build()));
  }

  @Test
  void withoutASeedTwoCallsDiffer() {
    List<Object> none = Collections.nCopies(200, null);
    List<Supplier<List<Boolean>>> calls = List.of(
        () -> {
          NSPredicate p = coin();
          return none.stream().map(p::evaluateWithObject).toList();
        },
        () -> none.stream().map(o -> Foundation.evaluatePredicate("randomn:(2) == 0", new PredicateOptions()).value()).toList(),
        () -> values(coin().evaluateMany(none)),
        () -> values(NSPredicate.evaluateAll(none.stream().map(o -> coin()).toList(), null)));
    for (Supplier<List<Boolean>> call : calls) {
      List<Boolean> first = call.get();
      assertTrue(first.contains(true) && first.contains(false));
      assertNotEquals(first, call.get());
    }
  }

  @Test
  void theItemAtAPlaceInABatchHasTheSeedAndThePlace() {
    NSPredicate p = coin();
    // -1 is 2^64 - 1
    for (long seed : new long[] {0, 5, -100, -1, Long.MAX_VALUE, Long.MIN_VALUE}) {
      List<Boolean> expected = IntStream.range(0, 200).mapToObj(i -> p.evaluateWithObject(null, seeded(seed + i))).toList();
      assertEquals(expected, values(p.evaluateMany(Collections.nCopies(200, null), seeded(seed))), Long.toUnsignedString(seed));
    }
  }

  @Test
  void aBatchThatIsSplitGivesWhatOneThatIsntDoes() {
    NSPredicate p = coin();
    List<Boolean> whole = values(p.evaluateMany(Collections.nCopies(5000, null), seeded(9)));
    // by the size of the items and not by their number
    assertEquals(whole.subList(0, 5), values(p.evaluateMany(Collections.nCopies(5, Map.of("text", "x".repeat(700_000))), seeded(9))));
    assertEquals(whole.subList(4096, 4196), values(p.evaluateMany(Collections.nCopies(100, null), seeded(9 + 4096))));
    assertEquals(whole, values(NSPredicate.evaluateAll(Collections.nCopies(5000, p), null, seeded(9))));
    // and without a seed the second chunk doesn't repeat the first
    List<Boolean> fresh = values(coin().evaluateMany(Collections.nCopies(5000, null)));
    assertNotEquals(fresh.subList(0, 200), fresh.subList(4096, 4296));
  }

  @Test
  void aPredicateThatTheLibraryHasForgottenKeepsItsPlace() {
    List<NSPredicate> predicates = IntStream.range(0, 40).mapToObj(i -> NSPredicate.predicateWithFormat("randomn:(2) == 0 AND " + i + " == " + i)).toList();
    List<Boolean> expected = values(NSPredicate.evaluateAll(predicates, null, seeded(3)));
    // when the library remembers none of them, and then half of them
    for (boolean half : new boolean[] {false, true}) {
      CallsTest.forgetAll();
      for (int i = 1; half && i < predicates.size(); i += 2) {
        predicates.get(i).evaluateWithObject(null);
      }
      assertEquals(expected, values(NSPredicate.evaluateAll(predicates, null, seeded(3))), "half of them remembered: " + half);
    }
  }

  @Test
  void aPredicateThatNeedsNoSeedIsAmongOnesThatDo() {
    List<NSPredicate> mixed = new ArrayList<>();
    for (int i = 0; i < 100; i++) {
      mixed.add(NSPredicate.predicateWithFormat("TRUEPREDICATE"));
      mixed.add(coin());
    }
    List<Boolean> got = values(NSPredicate.evaluateAll(mixed, null));
    assertTrue(IntStream.range(0, 100).allMatch(i -> got.get(2 * i)));
    assertTrue(IntStream.range(0, 100).anyMatch(i -> !got.get(2 * i + 1)));
  }

  @Test
  void aPredicateThatCantBeCompiledKeepsItsPlace() {
    NSPredicate p = coin();
    NSPredicate nothing = new NSCompoundPredicate(NSCompoundPredicateType.NSNotPredicateType, List.of());
    for (int count : new int[] {2, 200, 5000}) {
      List<Boolean> expected = values(p.evaluateMany(Collections.nCopies(count + 1, null), seeded(7))).subList(1, count + 1);
      List<NSPredicate> all = new ArrayList<>(Collections.nCopies(count, p));
      all.add(0, nothing);
      List<PredicateResult> got = NSPredicate.evaluateAll(all, null, seeded(7));
      assertNotNull(got.get(0).error());
      assertEquals(expected, values(got.subList(1, count + 1)), "" + count);
    }
    // and among ones that the library has forgotten
    List<NSPredicate> predicates = new ArrayList<>(IntStream.range(0, 40).mapToObj(i -> NSPredicate.predicateWithFormat("randomn:(2) == 0 AND " + i + " == " + i)).toList());
    predicates.add(0, p);
    List<Boolean> expected = values(NSPredicate.evaluateAll(predicates, null, seeded(7))).subList(1, 41);
    predicates.set(0, nothing);
    CallsTest.forgetAll();
    assertEquals(expected, values(NSPredicate.evaluateAll(predicates, null, seeded(7)).subList(1, 41)));
  }
}
