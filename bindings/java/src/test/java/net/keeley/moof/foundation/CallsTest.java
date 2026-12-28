package net.keeley.moof.foundation;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.stream.IntStream;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.Test;

/** What is sent to the library: a predicate's id while the library remembers it, its encoding when not, and batches in chunks. */
class CallsTest {
  private static Map<String, Object> a(Object value) {
    return Map.of("a", value);
  }

  /** Has the library forget every predicate, by compiling more others than it remembers. */
  static void forgetAll() {
    for (int i = 0; i < 1024; i++) {
      NSPredicate.predicateWithFormat("forgotten == " + i);
    }
  }

  /** The calls from here on, each as its op, a space and the request. */
  private static List<String> tap() {
    List<String> calls = Collections.synchronizedList(new ArrayList<>());
    Calls.tap = (op, request) -> calls.add(op + " " + request);
    return calls;
  }

  @AfterEach
  void untap() {
    Calls.tap = null;
  }

  private static String now(String call) {
    return call.replaceAll(".*\"now\":\"([^\"]*)\".*", "$1");
  }

  @Test
  void manyThreadsGetTheSerialResults() throws Exception {
    NSPredicate p = NSPredicate.predicateWithFormat("a > 100 AND a < 150 OR a == $x");
    Callable<List<Boolean>> task = () -> IntStream.range(0, 200).mapToObj(i -> p.evaluateWithObject(a(i), Map.of("x", 7))).toList();
    List<Boolean> serial = task.call();
    assertEquals(50, serial.stream().filter(b -> b).count());
    for (ExecutorService executor : List.of(Executors.newFixedThreadPool(32), Executors.newVirtualThreadPerTaskExecutor())) {
      try (executor) {
        for (Future<List<Boolean>> got : executor.invokeAll(Collections.nCopies(32, task))) {
          assertEquals(serial, got.get());
        }
      }
    }
  }

  @Test
  void aPredicateThatWasForgottenIsSentAgain() {
    NSPredicate p = NSPredicate.predicateWithFormat("a == 1");
    forgetAll();
    List<String> calls = tap();
    assertTrue(p.evaluateWithObject(a(1)));
    assertEquals(2, calls.size(), calls.toString());
    assertTrue(calls.get(0).startsWith("evaluate {\"compiled\":{\"id\":\""), calls.get(0));
    assertTrue(calls.get(1).startsWith("evaluate {\"compiled\":{\"version\""), calls.get(1));
    assertTrue(calls.get(1).endsWith(",\"remember\":true}"), calls.get(1));
    assertEquals(now(calls.get(0)), now(calls.get(1)));
    calls.clear();
    assertTrue(p.evaluateWithObject(a(1)));
    assertEquals(1, calls.size(), "remembered: " + calls);
  }

  @Test
  void evaluateAllResendsOnlyWhatWasForgotten() {
    NSPredicate first = NSPredicate.predicateWithFormat("a == 1");
    NSPredicate third = NSPredicate.predicateWithFormat("a == 3");
    forgetAll();
    NSPredicate second = NSPredicate.predicateWithFormat("a != 2");
    List<String> calls = tap();
    List<PredicateResult> results = NSPredicate.evaluateAll(List.of(first, second, third), a(1));
    assertEquals(List.of(true, true, false), results.stream().map(PredicateResult::value).toList());
    assertTrue(results.stream().allMatch(r -> r.error() == null), results.toString());
    assertEquals(2, calls.size(), calls.toString());
    String resent = calls.get(1);
    assertTrue(resent.contains("a == 1") && resent.contains("a == 3") && !resent.contains("a != 2"), resent);
    assertTrue(resent.endsWith(",\"remember\":true}"), resent);
    assertEquals(now(calls.get(0)), now(resent));
  }

  @Test
  void morePredicatesThanAreRemembered() {
    List<NSPredicate> predicates = IntStream.range(0, 1100).mapToObj(i -> NSPredicate.predicateWithFormat("a == " + i)).toList();
    List<PredicateResult> results = NSPredicate.evaluateAll(predicates, a(1099));
    assertEquals(1100, results.size());
    for (int i = 0; i < results.size(); i++) {
      assertNull(results.get(i).error());
      assertEquals(i == 1099, results.get(i).value(), "predicate " + i);
    }
  }

  @Test
  void anEncodingOverOneMiBIsSentAsItIs() {
    // The string is in the encoding three times: in the source, the tree and the canonical format.
    NSPredicate p = NSPredicate.predicateWithFormat("a != %@", List.of("x".repeat(400_000)));
    assertTrue(p.toBytes().length > 1 << 20);
    List<String> calls = tap();
    assertTrue(p.evaluateWithObject(a(1)));
    assertEquals(2, p.evaluateMany(List.of(a(1), a(2))).size());
    assertEquals(2, NSPredicate.evaluateAll(List.of(p, p), a(1)).size());
    // one evaluate, one evaluate_many, and a chunk of evaluate_all for each
    assertEquals(4, calls.size(), "one call each");
    assertTrue(calls.stream().noneMatch(c -> c.contains("\"id\":\"") && !c.contains("\"version\"")));
    assertTrue(calls.stream().noneMatch(c -> c.endsWith("\"remember\":true}")));
  }

  @Test
  void batchesAreChunked() {
    NSPredicate p = NSPredicate.predicateWithFormat("a != 0");
    List<String> calls = tap();
    List<PredicateResult> results = p.evaluateMany(Collections.nCopies(10_000, a(1)));
    assertEquals(10_000, results.size());
    assertTrue(results.stream().allMatch(PredicateResult::value));
    assertEquals(3, calls.size());
    assertEquals(1, calls.stream().map(CallsTest::now).distinct().count());

    calls.clear();
    // Three of these make less than 1 MiB and four don't; one over 1 MiB goes alone.
    List<Object> objects = new ArrayList<>(Collections.nCopies(5, a("x".repeat(300_000))));
    objects.add(a("x".repeat(3 << 19)));
    objects.add(a(0));
    results = p.evaluateMany(objects);
    assertEquals(List.of(true, true, true, true, true, true, false), results.stream().map(PredicateResult::value).toList());
    assertEquals(4, calls.size());
  }

  @Test
  void aCallThatABugStoppedIsALibraryException() {
    assertEquals("{}", Calls.answered("{}"));
    assertThrows(LibraryException.class, () -> Calls.answered(null));
  }

  @Test
  void theMethodsAgree() {
    NSPredicate p = NSPredicate.predicateWithFormat("%K > %d AND $x == 1", List.of(new KeyPath("age"), 18));
    Map<String, Object> object = Map.of("age", 30);
    Map<String, Object> variables = Map.of("x", 1);
    EvalOptions options = EvalOptions.builder().variables(variables).build();
    assertTrue(p.evaluateWithObject(object, variables));
    assertTrue(p.evaluateWithObject(object, options));
    assertFalse(p.evaluateWithObject(object, Map.of("x", 2)));
    assertEquals(ErrorCode.VARIABLE_NOT_BOUND.code(), assertThrows(PredicateEvaluationException.class, () -> p.evaluateWithObject(object)).error().code());
    Map<String, Object> none = null;
    assertThrows(PredicateEvaluationException.class, () -> p.evaluateWithObject(object, none));
    assertEquals(List.of(p.evaluateDetailed(object, options)), p.evaluateMany(List.of(object), options));
    assertEquals(p.evaluateMany(List.of(object), options), NSPredicate.evaluateAll(List.of(p), object, options));

    NSPredicate bound = p.predicateWithSubstitutionVariables(variables);
    assertTrue(bound.evaluateWithObject(object));
    NSPredicate moved = bound.withRelease("12.7.6");
    assertEquals(NSPredicate.predicateWithFormat("1 == 1", null, "12.7.6").release(), moved.release());
    assertTrue(moved.evaluateMany(List.of(object)).get(0).value());

    assertTrue(NSPredicate.predicateWithValue(true).evaluateWithObject(null));
    assertFalse(NSPredicate.predicateWithValue(false).evaluateWithObject(null));
    assertEquals(moved.release(), NSPredicate.predicateWithValue(true, "12.7.6").release());
    assertThrows(PredicateFormatException.class, () -> NSPredicate.predicateWithFormat("a =="));
  }
}
