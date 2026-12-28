package net.keeley.moof.foundation;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.fasterxml.jackson.databind.JsonNode;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import org.junit.jupiter.api.Test;

/** predicateFormat and description: NSPredicate's own text of a predicate. */
class PredicateFormatTest {
  private static final NSExpression A = NSExpression.expressionForKeyPath("a");

  private static NSPredicate parsed(String format, Object... arguments) {
    return NSPredicate.predicateWithFormat(format, Arrays.asList(arguments));
  }

  private static NSComparisonPredicate equal(NSExpression left, Object right) {
    return NSComparisonPredicate.predicateWithLeftExpression(left, NSExpression.expressionForConstantValue(right), NSComparisonPredicateModifier.NSDirectPredicateModifier,
        NSPredicateOperatorType.NSEqualToPredicateOperatorType, 0);
  }

  private static List<String> codes(List<Warning> warnings) {
    return warnings.stream().map(Warning::code).toList();
  }

  @Test
  void quotesBackslashesAndPastTheBmp() {
    NSPredicate p = parsed("a == %@", "q\"uo'te\\ \ud83d\ude00");
    assertEquals("a == \"q\\\"uo'te\\\\ \ud83d\ude00\"", p.predicateFormat());
    assertEquals(List.of(), p.predicateFormatWarnings());
    assertTrue(parsed(p.predicateFormat()).isEqual(p));
  }

  @Test
  void aReservedWordAsAKey() {
    assertEquals("#in == 1 AND a.#not == 2", parsed("%K == 1 AND %K.%K == 2", new KeyPath("in"), new KeyPath("a"), new KeyPath("not")).predicateFormat());
  }

  @Test
  void halfASurrogatePair() {
    // an argument with one is refused before there is a predicate, and an escape in a format leaves it out
    assertThrows(IllegalArgumentException.class, () -> parsed("a == %@", "\ud83d"));
    assertEquals("a == \"x\"", parsed("a == \"x\\ud83d\"").predicateFormat());
  }

  @Test
  void aFunctionOn105IsOverSeveralLines() {
    NSPredicate p = NSPredicate.predicateWithFormat("sum:({1, 2}) == 3", List.of(), "10.5.8");
    assertEquals("sum:(\n    {1, 2}\n) == 3", p.predicateFormat());
    assertEquals("sum:({1, 2}) == 3", p.withRelease(null).predicateFormat());
    assertEquals("sum:(\n    {1, 2}\n)", ((NSComparisonPredicate) p).leftExpression().toString());
  }

  @Test
  void aKeyPathAndOneByItsSelector() {
    NSPredicate item = parsed("a.b[0] == 1");
    NSComparisonPredicate called = equal(NSExpression.expressionForFunction(A, "valueForKeyPath:", List.of(NSExpression.expressionForConstantValue("b"))), 1);
    NSComparisonPredicate same = (NSComparisonPredicate) parsed("a.'b' == 1");
    NSPredicate both = NSCompoundPredicate.andPredicateWithSubpredicates(List.of(item, called, same));
    for (NSPredicate p : List.of(both, NSPredicate.fromBytes(both.toBytes()))) {
      assertEquals("a.b[0] == 1 AND FUNCTION(a, \"valueForKeyPath:\" , \"b\") == 1 AND a.\"b\" == 1", p.predicateFormat());
      assertEquals(List.of(), p.predicateFormatWarnings());
    }
    assertEquals("a.b[0] == 1", item.predicateFormat());
    assertEquals(List.of(), item.predicateFormatWarnings());
    // NSPredicate finds the two equal
    assertEquals(same.leftExpression(), called.leftExpression());
    assertEquals(same.leftExpression().hash(), called.leftExpression().hash());
    assertTrue(called.isEqual(same));
    assertEquals("NSFunctionExpression", called.leftExpression().className());
    assertNull(same.leftExpression().className());
  }

  @Test
  void warningsAlsoOnTheParts() {
    NSCompoundPredicate p = (NSCompoundPredicate) parsed("a == %@ AND b == 1", (Object) null);
    assertEquals("a == nil AND b == 1", p.predicateFormat());
    assertEquals(List.of("text-differs"), codes(p.predicateFormatWarnings()));
    // the view doesn't say which part it is about, so each has it
    for (NSPredicate part : p.subpredicates()) {
      assertEquals(List.of("text-differs"), codes(part.predicateFormatWarnings()));
    }
    assertEquals("a == nil", p.subpredicates().get(0).predicateFormat());
    assertEquals(List.of(), ((NSCompoundPredicate) parsed("a == 1 AND b == 2")).subpredicates().get(0).predicateFormatWarnings());
  }

  private static NSPredicate compared(NSExpression left, NSExpression right, String release) {
    return NSComparisonPredicate.predicateWithLeftExpression(left, right, NSComparisonPredicateModifier.NSDirectPredicateModifier, NSPredicateOperatorType.NSEqualToPredicateOperatorType, 0, release);
  }

  @Test
  void aPredicateMadeFromOthersKeepsTheirTextDiffers() {
    NSComparisonPredicate warned = (NSComparisonPredicate) parsed("a == %@", (Object) null);
    NSPredicate other = parsed("b == 1");
    NSCompoundPredicate both = NSCompoundPredicate.andPredicateWithSubpredicates(List.of(warned, other));
    NSPredicate part = ((NSCompoundPredicate) parsed("a == %@ AND b == 1", (Object) null)).subpredicates().get(0);
    NSExpression one = NSExpression.expressionForConstantValue(1);
    NSPredicate filled = NSCompoundPredicate.andPredicateWithSubpredicates(List.of(warned, parsed("c == $v"))).predicateWithSubstitutionVariables(Map.of("v", 1));
    Map<String, NSPredicate> made = new java.util.LinkedHashMap<>();
    made.put("and", both);
    made.put("not of one", NSCompoundPredicate.notPredicateWithSubpredicate(warned));
    made.put("or of an and", NSCompoundPredicate.orPredicateWithSubpredicates(List.of(other, both)));
    made.put("of its sides", compared(warned.leftExpression(), warned.rightExpression(), null));
    made.put("of a part", NSCompoundPredicate.notPredicateWithSubpredicate(part));
    made.put("in a function", compared(NSExpression.expressionForFunction("count:", List.of(NSExpression.expressionForAggregate(List.of(warned.rightExpression())))), one, null));
    made.put("in a subquery", compared(NSExpression.expressionForSubquery(NSExpression.expressionForKeyPath("l"), "x", warned), one, null));
    made.put("from an expression's format", compared(A, NSExpression.expressionWithFormat("%@", Arrays.asList((Object) null)), null));
    made.put("with another release", both.withRelease("14.0"));
    made.put("a part with another release", both.subpredicates().get(0).withRelease("14.0"));
    made.put("a parsed part with another release", part.withRelease("14.0"));
    made.put("with variables", filled);
    made.put("a part of one with variables", ((NSCompoundPredicate) filled).subpredicates().get(0));
    made.forEach((name, p) -> assertEquals(List.of("text-differs"), codes(p.predicateFormatWarnings()), name));
    assertEquals(List.of(), NSCompoundPredicate.andPredicateWithSubpredicates(List.of(other, other)).predicateFormatWarnings());
  }

  @Test
  void aHandedOutExpressionHasThePredicatesRelease() {
    byte[] data = {1, 2};
    NSComparisonPredicate old = (NSComparisonPredicate) NSPredicate.predicateWithFormat("a == %@", List.of(data), "10.14.6");
    for (String release : Arrays.asList("27.3", null)) {
      NSComparisonPredicate newer = (NSComparisonPredicate) compared(old.leftExpression(), old.rightExpression(), release);
      assertEquals("{length = 2, bytes = 0x0102}", newer.rightExpression().toString());
      assertEquals(old.rightExpression(), newer.rightExpression());
    }
    NSExpression constant = NSExpression.expressionForConstantValue(data);
    assertEquals("<0102>", ((NSComparisonPredicate) compared(A, constant, "10.14.6")).rightExpression().toString());
    NSComparisonPredicate nested = (NSComparisonPredicate) compared(A, NSExpression.expressionForFunction("abs:", List.of(constant)), "10.14.6");
    assertEquals("<0102>", nested.rightExpression().arguments().get(0).toString());
    NSComparisonPredicate inNewer = (NSComparisonPredicate) compared(A, NSExpression.expressionForFunction("abs:", List.of(old.rightExpression())), null);
    assertEquals("{length = 2, bytes = 0x0102}", inNewer.rightExpression().arguments().get(0).toString());
  }

  @Test
  void builtAndSubstituted() {
    NSPredicate built = equal(A, "x");
    assertEquals("a == \"x\"", built.predicateFormat());
    assertEquals("a == \"x\" AND a == \"x\"", NSCompoundPredicate.andPredicateWithSubpredicates(List.of(built, built)).predicateFormat());
    assertEquals("a == {1, \"x\"}", parsed("a == $v").predicateWithSubstitutionVariables(Map.of("v", List.of(1, "x"))).predicateFormat());
    assertEquals("a + 1", NSExpression.expressionForFunction("add:to:", List.of(A, NSExpression.expressionForConstantValue(1))).toString());
    assertEquals("a.b + 1", NSExpression.expressionWithFormat("a.b + 1", List.of()).toString());
    assertEquals("\"x\"", NSExpression.expressionForConstantValue("x").toString());
  }

  @Test
  void oneThatCantBeCompiledStillHasAText() {
    NSPredicate named = equal(NSExpression.expressionForVariable("é b"), 1);
    assertThrows(FoundationException.class, () -> named.evaluateWithObject(Map.of()));
    assertEquals("$é b == 1", named.predicateFormat());
    assertEquals(List.of(), named.predicateFormatWarnings());
  }

  @Test
  void fromManyThreads() throws Exception {
    NSCompoundPredicate p = (NSCompoundPredicate) parsed("a == 1 AND b IN {'x', 'y'}");
    ExecutorService threads = Executors.newFixedThreadPool(8);
    try {
      List<Future<String>> read = new ArrayList<>();
      for (int i = 0; i < 400; i++) {
        read.add(threads.submit(() -> p.predicateFormat() + " " + ((NSComparisonPredicate) p.subpredicates().get(1)).rightExpression()));
      }
      for (Future<String> text : read) {
        assertEquals("a == 1 AND b IN {\"x\", \"y\"} {\"x\", \"y\"}", text.get());
      }
    } finally {
      threads.shutdown();
    }
  }

  /** A compiled predicate of a line, or what its view is of, prints what the line has. */
  @Test
  void everyTextOfTheFixtures() throws Exception {
    int count = 0;
    for (String name : List.of("compiled.ndjson", "view.ndjson")) {
      for (String text : Files.readAllLines(Path.of("..", "..", "spec", "foundation", "nspredicate", "fixtures", name), StandardCharsets.UTF_8)) {
        JsonNode line = text.isEmpty() ? null : Calls.MAPPER.readTree(text);
        if (line == null || !line.has("format")) {
          continue;
        }
        String id = line.get("id").asText();
        String format = line.get("format").asText();
        List<String> expected = new ArrayList<>();
        line.path("format_warnings").forEach(w -> expected.add(w.asText()));
        JsonNode request = Calls.read(Calls.read(line.get("request").asText()).get("request").asText());
        JsonNode response = Calls.read(line.get("response").asText());
        JsonNode compiled = response.has("compiled") ? response.get("compiled") : request.path("compiled");
        ViewNode node;
        if (compiled.isTextual()) {
          node = NSPredicate.fromBytes(compiled.asText().getBytes(StandardCharsets.UTF_8));
        } else {
          JsonNode holder = response.has("view") ? response : request;
          node = Views.read(holder.get("view"), holder.has("release") && !holder.get("release").isNull() ? holder.get("release").asText() : null);
        }
        if (node instanceof NSPredicate p) {
          assertEquals(format, p.predicateFormat(), id);
          assertEquals(expected, codes(p.predicateFormatWarnings()), id);
        } else {
          assertEquals(format, node.toString(), id);
        }
        count++;
      }
    }
    assertTrue(count > 3000, "only " + count);
  }

  @Test
  void theWarningsOfAnExpression() {
    NSExpression nil = NSExpression.expressionWithFormat("%@", Arrays.asList((Object) null));
    assertEquals("nil", nil.toString());
    assertEquals(List.of("text-differs"), codes(nil));
    assertEquals(List.of(), codes(NSExpression.expressionWithFormat("a.b + 1", List.of())));
    assertEquals(List.of("text-unconfirmed"), codes(NSExpression.expressionForConstantValue(Map.of("a", 1, "b", 2))));
    NSExpression part = ((NSComparisonPredicate) NSPredicate.predicateWithFormat("a == %@", Arrays.asList((Object) null))).rightExpression();
    assertEquals(List.of("text-differs"), codes(part));
    assertEquals(List.of("text-differs"), codes(NSExpression.expressionForAggregate(List.of(part))));
    NSPredicate inner = NSPredicate.predicateWithFormat("$x == %@", Arrays.asList((Object) null));
    assertEquals(List.of("text-differs"), codes(NSExpression.expressionForSubquery(NSExpression.expressionForKeyPath("a"), "x", inner)));
  }

  private static List<String> codes(NSExpression e) {
    return e.predicateFormatWarnings().stream().map(Warning::code).toList();
  }
}
