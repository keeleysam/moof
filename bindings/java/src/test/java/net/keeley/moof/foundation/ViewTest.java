package net.keeley.moof.foundation;

import static net.keeley.moof.foundation.NSComparisonPredicateModifier.NSAnyPredicateModifier;
import static net.keeley.moof.foundation.NSComparisonPredicateModifier.NSDirectPredicateModifier;
import static net.keeley.moof.foundation.NSComparisonPredicateOptions.NSCaseInsensitivePredicateOption;
import static net.keeley.moof.foundation.NSCompoundPredicateType.NSAndPredicateType;
import static net.keeley.moof.foundation.NSCompoundPredicateType.NSNotPredicateType;
import static net.keeley.moof.foundation.NSCompoundPredicateType.NSOrPredicateType;
import static net.keeley.moof.foundation.NSPredicateOperatorType.NSBeginsWithPredicateOperatorType;
import static net.keeley.moof.foundation.NSPredicateOperatorType.NSContainsPredicateOperatorType;
import static net.keeley.moof.foundation.NSPredicateOperatorType.NSEqualToPredicateOperatorType;
import static net.keeley.moof.foundation.NSPredicateOperatorType.NSGreaterThanOrEqualToPredicateOperatorType;
import static net.keeley.moof.foundation.NSPredicateOperatorType.NSGreaterThanPredicateOperatorType;
import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertInstanceOf;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.fasterxml.jackson.databind.JsonNode;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.EnumSet;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.Supplier;
import java.util.stream.Collectors;
import java.util.stream.IntStream;
import java.util.stream.Stream;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.function.Executable;

class ViewTest {
  private static NSPredicate parsed(String format) {
    return NSPredicate.predicateWithFormat(format);
  }

  private static NSExpression key(String path) {
    return NSExpression.expressionForKeyPath(path);
  }

  private static NSExpression constant(Object value) {
    return NSExpression.expressionForConstantValue(value);
  }

  private static NSExpression variable(String name) {
    return NSExpression.expressionForVariable(name);
  }

  private static NSExpression call(String name, NSExpression... arguments) {
    return NSExpression.expressionForFunction(name, List.of(arguments));
  }

  private static NSCompoundPredicate both(NSPredicate... all) {
    return NSCompoundPredicate.andPredicateWithSubpredicates(List.of(all));
  }

  private static NSCompoundPredicate either(NSPredicate... all) {
    return NSCompoundPredicate.orPredicateWithSubpredicates(List.of(all));
  }

  private static NSCompoundPredicate not(NSPredicate p) {
    return NSCompoundPredicate.notPredicateWithSubpredicate(p);
  }

  private static NSComparisonPredicate equal(NSExpression left, NSExpression right) {
    return compare(left, right, NSEqualToPredicateOperatorType, 0);
  }

  private static NSComparisonPredicate compare(NSExpression left, NSExpression right, NSPredicateOperatorType type, long options) {
    return NSComparisonPredicate.predicateWithLeftExpression(left, right, NSDirectPredicateModifier, type, options);
  }

  private static NSComparisonPredicate equalFor(String release) {
    return NSComparisonPredicate.predicateWithLeftExpression(key("a"), constant(1), NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0, release);
  }

  private static void refused(ErrorCode code, Executable run) {
    FoundationException e = assertThrows(FoundationException.class, run);
    PredicateError error = e instanceof PredicateFormatException f ? f.error() : ((PredicateEvaluationException) e).error();
    assertEquals(code.code(), error.code(), error.message());
  }

  private static List<String> codes(List<Warning> warnings) {
    return warnings.stream().map(Warning::code).toList();
  }

  private static void same(Object a, Object b) {
    assertEquals(a, b);
    assertEquals(b, a);
    assertEquals(a.hashCode(), b.hashCode());
    assertEquals(hash(a), hash(b));
  }

  private static void different(Object a, Object b) {
    assertNotEquals(a, b);
    assertNotEquals(b, a);
  }

  private static long hash(Object node) {
    return node instanceof NSPredicate p ? p.hash() : ((NSExpression) node).hash();
  }

  @Test
  void theSamePredicateFromAFormatAndFromParts() {
    NSPredicate p = parsed("age >= 18 AND name BEGINSWITH[c] 'a'");
    NSCompoundPredicate q = both(
        compare(key("age"), constant(18), NSGreaterThanOrEqualToPredicateOperatorType, 0),
        compare(key("name"), constant("a"), NSBeginsWithPredicateOperatorType, NSCaseInsensitivePredicateOption));
    NSCompoundPredicate c = assertInstanceOf(NSCompoundPredicate.class, p);
    for (NSCompoundPredicate x : List.of(c, q)) {
      assertSame(NSAndPredicateType, x.compoundPredicateType());
      assertEquals(2, x.subpredicates().size());
    }
    for (int i = 0; i < 2; i++) {
      NSComparisonPredicate a = (NSComparisonPredicate) c.subpredicates().get(i);
      NSComparisonPredicate b = (NSComparisonPredicate) q.subpredicates().get(i);
      assertEquals(a.comparisonPredicateModifier(), b.comparisonPredicateModifier());
      assertEquals(a.predicateOperatorType(), b.predicateOperatorType());
      assertEquals(a.options(), b.options());
      same(a.leftExpression(), b.leftExpression());
      same(a.rightExpression(), b.rightExpression());
    }
    for (Map<String, Object> object : List.of(Map.<String, Object>of("age", 20, "name", "Anna"), Map.<String, Object>of("age", 17, "name", "Anna"), Map.<String, Object>of("age", 20, "name", "Bo"))) {
      assertEquals(p.evaluateWithObject(object), q.evaluateWithObject(object));
    }
    assertTrue(q.isEqual(p) && p.isEqual(q) && q.sameTree(p));
    different(p, q);
    assertEquals(p.canonicalFormat(), q.canonicalFormat());
  }

  @Test
  void theClassSaysWhatAPredicateIs() {
    for (Object[] c : new Object[][] {{"a == 1", NSComparisonPredicate.class}, {"NOT a == 1", NSCompoundPredicate.class}, {"TRUEPREDICATE", NSPredicate.class}}) {
      NSPredicate p = parsed((String) c[0]);
      for (NSPredicate q : List.of(p, p.withRelease("15.5"), NSPredicate.fromBytes(p.toBytes()), p.predicateWithSubstitutionVariables(Map.of()), NSPredicate.fromCanonical((String) c[0], null))) {
        assertSame(c[1], q.getClass(), (String) c[0]);
      }
    }
    // 10.4 has two comparisons for a BETWEEN
    assertInstanceOf(NSCompoundPredicate.class, parsed("a BETWEEN {1, 2}").withRelease("10.4.11"));
  }

  @Test
  void everyPartOfAFormat() {
    NSCompoundPredicate p = (NSCompoundPredicate) parsed("NONE a.b[0] IN[cd] {$x, SELF, SUBQUERY(l, $y, $y.k == uppercase:('a'))}");
    assertSame(NSNotPredicateType, p.compoundPredicateType());
    NSComparisonPredicate inner = (NSComparisonPredicate) p.subpredicates().get(0);
    assertSame(NSAnyPredicateModifier, inner.comparisonPredicateModifier());
    assertEquals(3, inner.options());
    NSExpression left = inner.leftExpression();
    assertSame(NSExpressionType.NSFunctionExpressionType, left.expressionType());
    assertEquals("valueForKeyPath:", left.function());
    same(key("a"), left.operand());
    assertEquals(List.of(key("b"), constant(0)), left.arguments().get(0).arguments());
    @SuppressWarnings("unchecked")
    List<NSExpression> items = (List<NSExpression>) inner.rightExpression().collection();
    same(variable("x"), items.get(0));
    same(NSExpression.expressionForEvaluatedObject(), items.get(1));
    NSExpression subquery = items.get(2);
    same(key("l"), subquery.collection());
    assertEquals("y", subquery.variable());
    NSComparisonPredicate compared = (NSComparisonPredicate) subquery.predicate();
    NSExpression specifier = compared.leftExpression().arguments().get(0);
    assertEquals("NSKeyPathSpecifierExpression", specifier.className());
    assertEquals("k", specifier.text());
    assertEquals(10, specifier.expressionType().rawValue());
    assertEquals("uppercase:", compared.rightExpression().function());
    assertNull(compared.rightExpression().operand());
    assertTrue(not(inner).isEqual(p));
  }

  @Test
  void partsInAnotherOrderAndOneInTwoPlaces() {
    NSCompoundPredicate p = (NSCompoundPredicate) parsed("(a == 1 OR b == 2) AND (c == 3 OR d == 4)");
    NSCompoundPredicate first = (NSCompoundPredicate) p.subpredicates().get(0);
    NSPredicate second = p.subpredicates().get(1);
    NSCompoundPredicate q = either(second, first.subpredicates().get(1), second);
    assertSame(NSOrPredicateType, q.compoundPredicateType());
    int[][] cases = {{0, 0}, {2, 0}, {0, 3}};
    List<Boolean> got = Arrays.stream(cases).map(c -> q.evaluateWithObject(Map.of("a", 0, "b", c[0], "c", c[1], "d", 0))).toList();
    assertEquals(List.of(false, true, true), got);
    assertEquals("(c == 3 OR d == 4) OR b == 2 OR (c == 3 OR d == 4)", q.canonicalFormat().format());
  }

  @Test
  void setExpressionsConditionalsAndAnyKey() {
    NSComparisonPredicate one = equal(key("a"), constant(1));
    Map<String, Object> data = Map.of("a", 1, "l", List.of(1, 2), "r", List.of(2, 3));
    NSExpression union = NSExpression.expressionForUnionSet(key("l"), key("r"));
    NSExpression intersect = NSExpression.expressionForIntersectSet(key("l"), key("r"));
    NSExpression minus = NSExpression.expressionForMinusSet(key("l"), key("r"));
    NSExpression conditional = NSExpression.expressionForConditional(one, constant(2), constant(3));
    NSExpression anyKey = NSExpression.expressionForAnyKey();
    Map<String, NSExpression> forms = Map.of("l UNION r", union, "l INTERSECT r", intersect, "l MINUS r", minus, "TERNARY(a == 1, 2, 3)", conditional, "ANYKEY", anyKey);
    forms.forEach((text, built) -> {
      NSExpression read = NSExpression.expressionWithFormat(text);
      same(read, built);
      assertEquals(text, built.toString());
      assertEquals(read.expressionType(), built.expressionType());
      assertTrue(equal(built, key("a")).isEqual(parsed(text + " == a")), text);
      if (text.equals("ANYKEY")) {
        refused(ErrorCode.ANY_KEY, () -> built.expressionValueWithObject(data));
        refused(ErrorCode.ANY_KEY, () -> read.expressionValueWithObject(data));
      } else {
        assertEquals(read.expressionValueWithObject(data), built.expressionValueWithObject(data), text);
      }
    });
    assertEquals("[1, 2, 3]", union.expressionValueWithObject(data).toString());
    assertEquals("[2]", intersect.expressionValueWithObject(data).toString());
    assertEquals("[1]", minus.expressionValueWithObject(data).toString());
    assertEquals(2L, conditional.expressionValueWithObject(Map.of("a", 1)));
    assertEquals(3L, conditional.expressionValueWithObject(Map.of("a", 0)));
    NSExpression read = equal(union, key("a")).leftExpression();
    same(union, NSExpression.expressionForUnionSet(read.leftExpression(), read.rightExpression()));
    read = equal(intersect, key("a")).leftExpression();
    same(intersect, NSExpression.expressionForIntersectSet(read.leftExpression(), read.rightExpression()));
    read = equal(minus, key("a")).leftExpression();
    same(minus, NSExpression.expressionForMinusSet(read.leftExpression(), read.rightExpression()));
    read = equal(conditional, key("a")).leftExpression();
    same(one, read.predicate());
    same(constant(2), read.trueExpression());
    same(constant(3), read.falseExpression());
    same(conditional, NSExpression.expressionForConditional(read.predicate(), read.trueExpression(), read.falseExpression()));
    assertThrows(UnsupportedOperationException.class, union::predicate);
    assertThrows(UnsupportedOperationException.class, conditional::leftExpression);
    assertThrows(UnsupportedOperationException.class, anyKey::collection);
    for (Executable wrong : List.<Executable>of(
        () -> NSExpression.expressionForUnionSet(null, key("r")),
        () -> NSExpression.expressionForMinusSet(key("l"), null),
        () -> NSExpression.expressionForConditional(null, constant(2), constant(3)),
        () -> NSExpression.expressionForConditional(one, constant(2), null))) {
      assertThrows(NullPointerException.class, wrong);
    }
  }

  @Test
  void olderReleasesOfTheFormsMadeFromParts() {
    NSExpression union = NSExpression.expressionForUnionSet(key("l"), key("r"));
    NSExpression conditional = NSExpression.expressionForConditional(equal(key("a"), constant(1)), constant(2), constant(3));
    Map<String, Object> data = Map.of("a", 1, "l", List.of(), "r", List.of());
    for (Object[] c : new Object[][] {{union, "10.4.11", false}, {union, "10.5.8", true}, {conditional, "10.5.8", false}, {conditional, "10.6.8", true}}) {
      NSPredicate p = NSComparisonPredicate.predicateWithLeftExpression(key("a"), (NSExpression) c[0], NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0, (String) c[1]);
      if ((boolean) c[2]) {
        p.evaluateWithObject(data);
      } else {
        refused(ErrorCode.CONSTRUCTOR_UNAVAILABLE, p::release);
      }
    }
  }

  @Test
  void anAssignmentIsReadPrintedAndCompared() {
    NSExpression first = NSExpression.expressionWithFormat("$x := 5");
    same(first, NSExpression.expressionWithFormat("$x := 5"));
    assertEquals("$x := 5", first.toString());
    assertEquals("NSVariableAssignmentExpression", first.className());
    assertEquals("$x := 5", first.text());
    assertNotEquals(first, NSExpression.expressionWithFormat("$x := 6"));
    for (Executable evaluate : List.<Executable>of(() -> first.expressionValueWithObject(Map.of()), () -> equal(key("a"), first).evaluateWithObject(Map.of()))) {
      refused(ErrorCode.VIEW_NOT_MODELLED, evaluate);
      assertTrue(assertThrows(FoundationException.class, evaluate).getMessage().contains("$x := 5"));
    }
  }

  @Test
  void everyConstructor() {
    NSExpression items = NSExpression.expressionForAggregate(List.of(constant(1), key("b"), variable("v")));
    NSExpression above = NSExpression.expressionForSubquery(items, "x", compare(variable("x"), constant(1), NSGreaterThanPredicateOperatorType, 0));
    NSComparisonPredicate p = equal(call("count:", above), call("add:to:", constant(1), constant(1)));
    assertEquals("count:(SUBQUERY({1, b, $v}, $x, $x > 1)) == 1 + 1", p.canonicalFormat().format());
    assertTrue(p.evaluateWithObject(Map.of("b", 2), Map.of("v", 3)));
    NSExpression length = NSExpression.expressionForFunction(variable("v"), "valueForKeyPath:", List.of(constant("a.length")));
    same(variable("v"), length.operand());
    assertEquals("valueForKeyPath:", length.function());
    same(constant("a.length"), length.arguments().get(0));
    assertTrue(equal(length, constant(3)).evaluateWithObject(null, Map.of("v", Map.of("a", "abc"))));
    same(either(p), new NSCompoundPredicate(NSOrPredicateType, List.of(p)));
    same(equal(key("a"), constant(1)), new NSComparisonPredicate(key("a"), constant(1), NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0));
    refused(ErrorCode.VIEW_INVALID, () -> equal(call("nonsense:", constant(1)), constant(1)).evaluateWithObject(Map.of()));
  }

  @Test
  void compoundsThatNoFormatHas() {
    assertEquals(List.of(true, false, true), Stream.of(both(), either(), both(equal(key("a"), constant(1)))).map(p -> p.evaluateWithObject(Map.of("a", 1))).toList());
    NSPredicate p = NSCompoundPredicate.andPredicateWithSubpredicates(List.of(either()), "27.3");
    assertEquals("FALSEPREDICATE", p.canonicalFormat().format());
    assertEquals(List.of(ErrorCode.CANONICAL_APPROXIMATE.code()), codes(p.canonicalWarnings()));
    assertEquals(List.of(), p.warnings());
    assertEquals(List.of(), parsed("a == 1").canonicalWarnings());
    assertEquals(List.of(), codes(p.withRelease("12.7.6").warnings()));
    refused(ErrorCode.NOT_WITHOUT_PREDICATE, () -> new NSCompoundPredicate(NSNotPredicateType, List.of()).release());
    // a NOT of several answers for the first
    NSPredicate several = new NSCompoundPredicate(NSNotPredicateType, List.of(equal(key("a"), constant(2)), equal(key("a"), constant(1))));
    assertTrue(several.evaluateWithObject(Map.of("a", 1)));
    assertEquals(List.of(ErrorCode.NOT_IGNORES_PREDICATES.code()), codes(several.warnings()));
    assertEquals("NOT a == 2", several.canonicalFormat().format());
    assertEquals(List.of(ErrorCode.CANONICAL_APPROXIMATE.code()), codes(several.canonicalWarnings()));
    refused(ErrorCode.CONSTRUCTOR_UNAVAILABLE, () -> NSComparisonPredicate.predicateWithLeftExpression(key("a"), constant("b"), NSDirectPredicateModifier, NSContainsPredicateOperatorType, 0, "10.4.11").release());
  }

  @Test
  void anExpressionHasTheAccessorsOfItsTypeAndNoOthers() {
    NSExpression a = key("a");
    List<Supplier<Object>> others = List.of(a::constantValue, a::variable, a::function, a::operand, a::arguments, a::collection, a::predicate, a::leftExpression, a::rightExpression, a::trueExpression, a::falseExpression, a::className, a::text);
    for (Supplier<Object> other : others) {
      UnsupportedOperationException e = assertThrows(UnsupportedOperationException.class, other::get);
      assertTrue(e.getMessage().contains("NSKeyPathExpressionType"), e.getMessage());
    }
    assertThrows(UnsupportedOperationException.class, () -> constant(1).keyPath());
    assertSame(NSExpressionType.NSConstantValueExpressionType, constant(1).expressionType());
    assertSame(NSExpressionType.NSConstantValueExpressionType, NSExpressionType.of(0));
    assertEquals("77", NSExpressionType.of(77).toString());
  }

  @Test
  void constantsAreCopiedAndExact() {
    byte[] data = {1};
    List<Object> list = new ArrayList<>(List.of(1));
    Map<String, Object> map = new LinkedHashMap<>(Map.of("a", data));
    NSExpression e = constant(Arrays.asList(1, list, data, map, null));
    String before = e.toString();
    list.add(3);
    data[0] = 2;
    map.put("b", 1);
    @SuppressWarnings("unchecked")
    List<Object> read = (List<Object>) e.constantValue();
    assertThrows(UnsupportedOperationException.class, () -> read.add(4));
    ((byte[]) read.get(2))[0] = 3;
    assertArrayEquals(new byte[] {1}, (byte[]) ((List<?>) e.constantValue()).get(2));
    assertEquals(before, e.toString());
    assertEquals(List.of(1L), ((List<?>) e.constantValue()).get(1));

    assertEquals(9007199254740993L, constant(9007199254740993L).constantValue());
    assertEquals(Long.MIN_VALUE, constant(Long.MIN_VALUE).constantValue());
    assertEquals(-0.0, constant(-0.0).constantValue());
    assertEquals(Double.NaN, constant(Double.NaN).constantValue());
    for (String text : List.of("0000-01-01T00:00:00.000000001Z", "9999-12-31T23:59:59.999999999Z")) {
      assertEquals(Instant.parse(text), constant(Instant.parse(text)).constantValue());
      assertEquals(Instant.parse(text), ((NSComparisonPredicate) NSPredicate.predicateWithFormat("a == %@", List.of(Instant.parse(text)))).rightExpression().constantValue());
    }
    NSComparisonPredicate exact = equal(key("a"), constant(9007199254740993L));
    assertTrue(exact.evaluateWithObject(Map.of("a", 9007199254740993L)));
    assertFalse(exact.evaluateWithObject(Map.of("a", 9007199254740992L)));
    assertThrows(IllegalArgumentException.class, () -> constant(new Object()));
    assertThrows(IllegalArgumentException.class, () -> constant(java.math.BigInteger.ONE.shiftLeft(63)));
  }

  @Test
  void equalityOfExpressionsIsStrict() {
    List<Object> values = Arrays.asList(1, 1.0, true, "1", null, Double.NaN, -0.0, 0.0, 0, List.of(1), List.of(1.0), Map.of("a", 1), Map.of("a", 1.0), new byte[] {49}, 1L << 53, (1L << 53) + 1, Instant.EPOCH);
    List<NSExpression> all = new ArrayList<>(values.stream().map(ViewTest::constant).toList());
    all.add(key("1"));
    all.add(variable("1"));
    all.add(NSExpression.expressionForAggregate(List.of(constant(1))));
    assertEquals(all.size(), all.stream().map(NSExpression::hash).distinct().count());
    for (int i = 0; i < all.size(); i++) {
      for (int j = 0; j < all.size(); j++) {
        assertEquals(i == j, all.get(i).equals(all.get(j)), all.get(i) + " " + all.get(j));
      }
    }
    same(constant(1), constant(1L));
    same(constant(Double.NaN), constant(Double.longBitsToDouble(0x7ff8000000000123L)));
    Map<String, Object> one = new LinkedHashMap<>();
    Map<String, Object> two = new LinkedHashMap<>();
    // by UTF-8 bytes U+E000 comes before U+10000, which compareTo has the other way round
    List<String> keys = List.of("a", "", "10", "9", "\ue000", "\ud800\udc00");
    keys.forEach(k -> one.put(k, k));
    for (int i = keys.size(); i > 0; i--) {
      two.put(keys.get(i - 1), keys.get(i - 1));
    }
    same(constant(one), constant(two));
    assertEquals(List.of("", "10", "9", "a", "\ue000", "\ud800\udc00"), List.copyOf(((Map<?, ?>) constant(one).constantValue()).keySet()));
    assertEquals("253aa982ee986c08", String.format("%016x", key("a.b").hash()));
    assertFalse(key("a").equals("a"));
    assertFalse(key("a").equals(parsed("a == 1")));
  }

  @Test
  void equalityOfBuiltPredicates() {
    NSComparisonPredicate a = equal(key("a"), constant(1));
    NSComparisonPredicate b = equal(key("a"), constant(1));
    same(a, b);
    different(a, equal(key("a"), constant(1.0)));
    assertTrue(a.isEqual(equal(key("a"), constant(1.0))));
    same(a, NSPredicate.fromBytes(a.toBytes()));
    same(a, a.withRelease(""));
    NSComparisonPredicate old = equalFor("10.9");
    same(old, NSPredicate.fromBytes(old.toBytes()));
    same(old, a.withRelease("10.9"));
    same(a, equalFor(""));
    different(a, old);
    // the release is as it was given, whatever it is found to be
    different(old, equalFor(old.release()));
    NSPredicate p = parsed("a == 1");
    different(a, p);
    different(a, p.predicateWithSubstitutionVariables(Map.of()));
    different(a, NSPredicate.fromBytes(p.toBytes()));
    same(both(p), both(a));
    assertFalse(both(both(a, b), a).isEqual(parsed("(a == 1 AND a == 1) AND a == 1")));
    assertTrue(both(a, b, a).isEqual(parsed("a == 1 AND a == 1 AND a == 1")));
    assertEquals(1, new HashSet<>(List.of(a, b, NSPredicate.fromBytes(a.toBytes()))).size());
  }

  @Test
  void equalsAndHashCodeCompileNothing() {
    NSPredicate odd = compare(key("a"), constant(1), NSPredicateOperatorType.of(77), 0);
    Calls.tap = (op, request) -> {
      if (op.startsWith("compile")) {
        throw new AssertionError("compiled: " + op);
      }
    };
    try {
      same(both(odd, equalFor("10.9")), both(odd, equalFor("10.9")));
      same(odd, compare(key("a"), constant(1), NSPredicateOperatorType.of(77), 0));
    } finally {
      Calls.tap = null;
    }
  }

  @Test
  void oneFromBytesSaysItsOwnKindAndIsCheckedWhenItIsUsed() {
    String bytes = new String(parsed("a == 1").toBytes(), StandardCharsets.UTF_8);
    NSPredicate lied = NSPredicate.fromBytes(bytes.replace("\"kind\":\"comparison\"", "\"kind\":\"compound\"").getBytes(StandardCharsets.UTF_8));
    assertInstanceOf(NSCompoundPredicate.class, lied);
    refused(ErrorCode.COMPILED_INVALID, () -> ((NSCompoundPredicate) lied).subpredicates());
    refused(ErrorCode.COMPILED_INVALID, () -> lied.evaluateWithObject(Map.of()));
    assertThrows(IllegalArgumentException.class, () -> NSPredicate.fromBytes(bytes.replace(",\"kind\":\"comparison\"", "").getBytes(StandardCharsets.UTF_8)));
  }

  @Test
  void theReleaseOfABuiltOne() {
    NSComparisonPredicate old = equalFor("10.9");
    assertTrue(old.release().startsWith("10.9.5"), old.release());
    assertTrue(old.withRelease("10.11").release().startsWith("10.11.6"));
    NSCompoundPredicate p = (NSCompoundPredicate) NSPredicate.predicateWithFormat("NOT a == 1", null, "10.9");
    assertEquals(old.release(), p.subpredicates().get(0).release());
    refused(ErrorCode.RELEASE_INVALID, () -> equalFor("99.x").release());
  }

  @Test
  void whatCantBeCompiledCanStillBeLookedAtAndCompared() {
    NSComparisonPredicate odd = compare(key("a"), constant(1), NSPredicateOperatorType.of(77), 0);
    assertEquals(77, odd.predicateOperatorType().rawValue());
    same(odd, compare(key("a"), constant(1), NSPredicateOperatorType.of(77), 0));
    assertTrue(odd.toString().contains(ErrorCode.OPERATOR_TYPE_UNKNOWN.code()), odd.toString());
    for (Executable use : List.<Executable>of(() -> odd.evaluateWithObject(Map.of("a", 1)), odd::release, odd::warnings, odd::toBytes, odd::canonicalFormat, () -> odd.sameTree(odd), () -> odd.withRelease("15.5"), () -> odd.evaluateMany(List.of(1)))) {
      refused(ErrorCode.OPERATOR_TYPE_UNKNOWN, use);
    }
    assertEquals(ErrorCode.OPERATOR_TYPE_UNKNOWN.code(), odd.evaluateDetailed(Map.of()).error().code());
    List<PredicateResult> all = NSPredicate.evaluateAll(List.of(odd, equalFor(null)), Map.of("a", 1));
    assertEquals(ErrorCode.OPERATOR_TYPE_UNKNOWN.code(), all.get(0).error().code());
    assertTrue(all.get(1).value());

    Supplier<NSPredicate> deep = () -> {
      NSPredicate p = equal(key("a"), constant(1));
      for (int i = 0; i < 100_000; i++) {
        p = not(p);
      }
      return p;
    };
    NSPredicate one = deep.get();
    refused(ErrorCode.NESTING_TOO_DEEP, () -> one.evaluateWithObject(Map.of()));
    same(one, deep.get());

    java.util.function.IntFunction<NSPredicate> wide = value -> {
      NSPredicate p = equal(key("a"), constant(value));
      for (int i = 0; i < 60; i++) {
        p = both(p, p);
      }
      return p;
    };
    refused(ErrorCode.COMPILED_TOO_LARGE, () -> wide.apply(1).evaluateWithObject(Map.of()));
    same(wide.apply(1), wide.apply(1));
    different(wide.apply(1), wide.apply(2));
  }

  @Test
  void halfASurrogatePairIsAnErrorOfTheLibrary() {
    for (Object value : List.of("\ud800", List.of("a\udc00"), Map.of("\udfff", 1))) {
      refused(ErrorCode.VIEW_INVALID, () -> constant(value));
    }
    for (NSExpression e : List.of(key("\ud800"), variable("a\udc00"))) {
      refused(ErrorCode.VIEW_INVALID, () -> equal(e, constant(1)).evaluateWithObject(Map.of()));
      e.hash();
      refused(ErrorCode.VIEW_INVALID, () -> e.expressionValueWithObject(Map.of()));
    }
    different(key("\ud800"), key("\ud801"));
  }

  @Test
  void wrongArguments() {
    NSExpression a = key("a");
    for (Executable wrong : List.<Executable>of(
        () -> equal(null, a),
        () -> equal(a, null),
        () -> compare(a, a, null, 0),
        () -> new NSComparisonPredicate(a, a, null, NSEqualToPredicateOperatorType, 0),
        () -> both((NSPredicate) null),
        () -> not(null),
        () -> new NSCompoundPredicate(null, List.of()),
        () -> key(null),
        () -> variable(null),
        () -> call(null),
        () -> call("abs:", (NSExpression) null),
        () -> NSExpression.expressionForFunction(null, "abs:", List.of()),
        () -> NSExpression.expressionForSubquery(a, "x", null))) {
      assertThrows(NullPointerException.class, wrong);
    }
    assertThrows(IllegalArgumentException.class, () -> compare(a, a, NSEqualToPredicateOperatorType, -1));
    assertThrows(IllegalArgumentException.class, () -> NSPredicateOperatorType.of(-1));
    List<NSPredicate> parts = new ArrayList<>(List.of(equal(a, constant(1))));
    NSCompoundPredicate p = NSCompoundPredicate.andPredicateWithSubpredicates(parts);
    parts.clear();
    assertEquals(1, p.subpredicates().size());
    assertThrows(UnsupportedOperationException.class, () -> p.subpredicates().clear());
  }

  @Test
  void aBetweenHasNoOptions() {
    NSComparisonPredicate between = new NSComparisonPredicate(NSExpression.expressionForKeyPath("a"), NSExpression.expressionForConstantValue(List.of(1, 2)),
        NSComparisonPredicateModifier.NSDirectPredicateModifier, NSPredicateOperatorType.NSBetweenPredicateOperatorType, 5);
    assertEquals(0, between.options());
    assertEquals(between, NSPredicate.fromBytes(between.toBytes()));
    assertTrue(between.evaluateWithObject(Map.of("a", 2)));
  }

  @Test
  void optionsKeepBitsWithoutAName() {
    NSComparisonPredicate p = compare(key("a"), constant("A"), NSEqualToPredicateOperatorType, NSCaseInsensitivePredicateOption | 8);
    assertEquals(9, p.options());
    assertTrue(p.evaluateWithObject(Map.of("a", "a")));
  }

  @Test
  void aForgottenIdIsSentAgainToReadTheParts() {
    List<NSPredicate> kept = IntStream.range(0, 1100).mapToObj(i -> NSPredicate.predicateWithFormat("a == " + i)).toList();
    NSPredicate first = NSPredicate.predicateWithFormat("a == -5");
    for (int i = 0; i < kept.size(); i++) {
      assertEquals((long) i, ((NSComparisonPredicate) kept.get(i)).rightExpression().constantValue());
    }
    assertEquals(-5L, ((NSComparisonPredicate) first).rightExpression().constantValue());
  }

  @Test
  void aKeyPathOfAnyKindIsOnlyKeys() {
    Map<String, Object> cases = new LinkedHashMap<>();
    cases.put("b c", Map.of("b c", 1));
    cases.put("", Map.of("", 1));
    cases.put("a.", Map.of("a", Map.of("", 1)));
    cases.put("and", Map.of("and", 1));
    cases.put("self", Map.of("self", 1));
    cases.put("SELF", Map.of("SELF", 1));
    cases.put("l[0]", Map.of("l[0]", 1));
    cases.forEach((path, object) -> {
      NSComparisonPredicate p = equal(key(path), constant(1));
      assertTrue(p.evaluateWithObject(object), path);
      NSPredicate.CanonicalFormat c = p.canonicalFormat();
      NSPredicate again = NSPredicate.fromCanonical(c.format(), c.arguments());
      assertTrue(again.sameTree(p), c.format());
      assertEquals(path, ((NSComparisonPredicate) again).leftExpression().keyPath(), c.format());
    });
  }

  @Test
  void nodesReadByManyThreads() throws Exception {
    ExecutorService executor = Executors.newFixedThreadPool(8);
    try {
      for (int round = 0; round < 20; round++) {
        NSCompoundPredicate p = (NSCompoundPredicate) parsed("a == " + round + " AND b == 2");
        NSCompoundPredicate q = both(equal(key("a"), constant(round)), equal(key("b"), constant(2)));
        List<Future<Long>> hashes = new ArrayList<>();
        for (int i = 0; i < 8; i++) {
          hashes.add(executor.submit(() -> {
            assertEquals(2, p.subpredicates().size());
            q.evaluateWithObject(Map.of("a", 0, "b", 2));
            return both(p.subpredicates().toArray(NSPredicate[]::new)).hash();
          }));
        }
        for (Future<Long> h : hashes) {
          assertEquals(q.hash(), h.get());
        }
      }
    } finally {
      executor.shutdownNow();
    }
  }

  private static Object value(String format, List<?> arguments, Map<String, ?> context) {
    return NSExpression.expressionWithFormat(format, arguments).expressionValueWithObject(Map.of("a", Map.of("b", 2), "l", List.of(1, 2, 3)), context);
  }

  private static Object value(String format) {
    return value(format, null, null);
  }

  @Test
  void anExpressionFromAFormatIsWhatItsPartsMake() {
    NSExpression e = NSExpression.expressionWithFormat("%K + %@", List.of(new KeyPath("a.b"), 1));
    same(call("add:to:", key("a.b"), constant(1)), e);
    same(constant(1), NSExpression.expressionWithFormat("(1)"));
    assertTrue(equal(e, constant(3)).evaluateWithObject(Map.of("a", Map.of("b", 2))));
  }

  @Test
  void theValueOfAnExpression() {
    assertEquals(3L, value("a.b + 1"));
    assertEquals(Map.of("b", 2L), value("a"));
    assertNull(value("missing"));
    assertEquals(List.of(2L, "x", 1.5), value("{a.b, 'x', $v}", null, Map.of("v", 1.5)));
    assertEquals(List.of(2L, 3L), value("SUBQUERY(l, $x, $x > $least)", null, Map.of("least", 1)));
    assertEquals(Long.MAX_VALUE, value("9223372036854775807"));
    assertEquals(true, value("YES"));
    assertEquals(2.0, value("4 / 2.0"));
    Instant now = Instant.parse("2026-12-20T00:00:00Z");
    assertEquals(now, NSExpression.expressionWithFormat("now()").expressionValueWithObject(null, EvalOptions.builder().now(now).build()));
    assertInstanceOf(Instant.class, value("now()"));
    assertEquals(2L, key("a.b").expressionValueWithObject(Map.of("a", Map.of("b", 2))));
    assertNull(key("a.b").expressionValueWithObject(null));
    assertThrows(IllegalArgumentException.class, () -> key("a").expressionValueWithObject(new Object()));
  }

  @Test
  void anExpressionOnARelease() {
    NSExpression e = NSExpression.expressionWithFormat("CAST(1, 'NSString')", null, "10.4");
    assertEquals("1", e.expressionValueWithObject(null, EvalOptions.builder().build(), "10.4"));
    refused(ErrorCode.RELEASE_DOESNT_PARSE, () -> NSExpression.expressionWithFormat("uppercase:('a')", null, "10.4"));
    refused(ErrorCode.RELEASE_INVALID, () -> e.expressionValueWithObject(null, EvalOptions.builder().build(), "99.x"));
  }

  @Test
  void errorsOfExpressions() {
    Object[][] cases = {{"", ErrorCode.EXPECTED_VALUE, 0}, {"'\ud83d\ude00' +", ErrorCode.EXPECTED_VALUE, 5}, {"a == 1", ErrorCode.NOT_AN_EXPRESSION, null}};
    for (Object[] c : cases) {
      PredicateFormatException e = assertThrows(PredicateFormatException.class, () -> NSExpression.expressionWithFormat((String) c[0]));
      assertEquals(((ErrorCode) c[1]).code(), e.error().code(), (String) c[0]);
      assertEquals(c[2], e.error().position(), (String) c[0]);
    }
    PredicateEvaluationException e = assertThrows(PredicateEvaluationException.class, () -> value("$v"));
    assertEquals(ErrorCode.VARIABLE_NOT_BOUND.code(), e.error().code());
    // an expression is checked when it is used
    NSExpression no = call("no:");
    refused(ErrorCode.VIEW_INVALID, () -> no.expressionValueWithObject(null));
    refused(ErrorCode.VIEW_INVALID, () -> not(equal(no, constant(1))).release());
  }

  @Test
  void fillingInVariables() {
    NSComparisonPredicate built = equal(call("from:subtract:", constant(0), variable("v")), key("a"));
    NSComparisonPredicate p = (NSComparisonPredicate) built.predicateWithSubstitutionVariables(Map.of("v", 5));
    same(constant(5), p.leftExpression().arguments().get(1));
    assertTrue(p.evaluateWithObject(Map.of("a", -5)));
    NSComparisonPredicate q = (NSComparisonPredicate) parsed("-$v == a");
    // the variable's place is all that changes: the subtraction of the minus sign stays
    NSExpression minus = ((NSComparisonPredicate) q.predicateWithSubstitutionVariables(Map.of("v", 5))).leftExpression();
    same(call("from:subtract:", constant(0), constant(5)), minus);
    assertEquals(q.leftExpression().function(), minus.function());
  }

  @Test
  void aViewThatNobodyMadeIsAnErrorOfTheLibrary() {
    String constant = "{\"constant_value\":{\"constant_value\":1}}";
    String aggregate = "{\"aggregate\":{\"collection\":[0]}}";
    for (String view : List.of(
        "{\"nodes\":[{\"aggregate\":{\"collection\":[0]}}],\"root\":0}",
        "{\"nodes\":[{\"aggregate\":{\"collection\":[1]}}," + constant + "],\"root\":1}",
        "{\"nodes\":[" + constant + ",{\"aggregate\":{\"collection\":[0,0]}}],\"root\":1}",
        "{\"nodes\":[" + constant + "," + aggregate + ",{\"aggregate\":{\"collection\":[1,0]}}],\"root\":2}",
        "{\"nodes\":[" + constant + "," + constant + "],\"root\":1}",
        "{\"nodes\":[" + constant + "],\"root\":1}",
        "{\"nodes\":[],\"root\":0}",
        "{\"nodes\":[{\"nothing\":{}}],\"root\":0}",
        "{\"nodes\":[{\"key_path\":{}}],\"root\":0}",
        "{\"nodes\":[{\"key_path\":{\"key_path\":1}}],\"root\":0}",
        "{\"nodes\":[" + constant + ",{\"compound\":{\"compound_predicate_type\":0,\"subpredicates\":[0]}}],\"root\":1}",
        "{}")) {
      assertThrows(LibraryException.class, () -> Views.read(Calls.read(view), "27.3"), view);
    }
  }

  /** Every view of the fixtures is read, written again as it was, hashed, and compared with itself read again and with the one before it. */
  @Test
  void everyViewOfTheFixtures() throws Exception {
    int views = 0;
    ViewNode before = null;
    String beforeText = null;
    var kinds = EnumSet.noneOf(ViewKinds.class);
    for (String line : Files.readAllLines(Path.of("..", "..", "spec", "foundation", "nspredicate", "fixtures", "view.ndjson"), StandardCharsets.UTF_8)) {
      if (line.isEmpty()) {
        continue;
      }
      JsonNode fx = Calls.MAPPER.readTree(line);
      if (!fx.has("hash")) {
        continue;
      }
      String id = fx.get("id").asText();
      String response = fx.get("response").asText();
      String holder = response.startsWith("{\"view\":") ? response : Calls.read(fx.get("request").asText()).get("request").asText();
      JsonNode view = Calls.read(holder).get("view");
      ViewNode one = Views.read(view, "27.3");
      String text = Views.text(one);
      assertTrue(holder.startsWith("{\"view\":" + text), id + ": " + text);
      assertEquals(fx.get("hash").asText(), String.format("%016x", Views.hash(one)), id);
      assertTrue(Views.same(one, Views.read(view, "27.3")), id);
      if (before != null && !beforeText.equals(text)) {
        assertFalse(Views.same(one, before), id);
      }
      before = one;
      beforeText = text;
      for (JsonNode node : view.get("nodes")) {
        String kind = node.fieldNames().next();
        kinds.add(Arrays.stream(ViewKinds.values()).filter(k -> k.wireName.equals(kind)).findFirst().orElseThrow());
      }
      views++;
    }
    assertTrue(views > 1300, "only " + views);
    assertEquals(EnumSet.allOf(ViewKinds.class).stream().map(Enum::name).collect(Collectors.toSet()), kinds.stream().map(Enum::name).collect(Collectors.toSet()));
  }

  @Test
  void comparingWhatCantBeReadDoesntThrow() {
    String bytes = new String(parsed("a == 1").toBytes(), StandardCharsets.UTF_8);
    byte[] changed = bytes.replace("\"format\":\"a == 1\"", "\"format\":\"a == 2\"").getBytes(StandardCharsets.UTF_8);
    NSPredicate tampered = NSPredicate.fromBytes(changed);
    NSPredicate one = NSCompoundPredicate.notPredicateWithSubpredicate(tampered);
    NSPredicate other = NSCompoundPredicate.notPredicateWithSubpredicate(tampered);
    NSPredicate apart = NSCompoundPredicate.notPredicateWithSubpredicate(NSPredicate.fromBytes(changed));
    assertEquals(one.hashCode(), apart.hashCode());
    assertEquals(one, other);
    assertEquals(one, one);
    assertNotEquals(one, apart);
    assertNotEquals(apart, one);
    assertNotEquals(one, NSCompoundPredicate.notPredicateWithSubpredicate(parsed("a == 1")));
    assertEquals(2, new HashSet<>(List.of(one, other, apart)).size());
    NSExpression subquery = NSExpression.expressionForSubquery(key("a"), "x", tampered);
    assertEquals(subquery.hashCode(), NSExpression.expressionForSubquery(key("a"), "x", tampered).hashCode());
    assertEquals(subquery, NSExpression.expressionForSubquery(key("a"), "x", tampered));
    assertNotEquals(subquery, NSExpression.expressionForSubquery(key("a"), "x", parsed("a == 1")));
    // the hash isn't kept for what is above a part that couldn't be read
    refused(ErrorCode.COMPILED_SOURCE_MISMATCH, () -> one.evaluateWithObject(Map.of()));
    assertEquals(apart.hashCode(), one.hashCode());
  }

  @Test
  void aDateThatCantBeReadIsTheLibrarysError() {
    for (String date : List.of("55871-11-09T22:13:20Z", "-1149-02-15T14:13:20Z")) {
      JsonNode wire = Calls.read("[{\"date\":\"" + date + "\"}]");
      refused(ErrorCode.VIEW_INVALID, () -> NSPredicate.readValue(wire));
    }
    // What the core makes of these can change, but an error is always the library's own.
    Map<String, Object> object = Map.of("d", Instant.parse("2020-01-01T00:00:00Z"));
    NSPredicate p = parsed("d < CAST(1700000000000,'NSDate')");
    for (Runnable use : List.<Runnable>of(
        () -> ((NSComparisonPredicate) p).rightExpression().constantValue(),
        () -> NSCompoundPredicate.andPredicateWithSubpredicates(List.of(p)).evaluateWithObject(object),
        () -> NSExpression.expressionWithFormat("d - 1e11").expressionValueWithObject(object),
        () -> NSExpression.expressionWithFormat("d + 1e15").expressionValueWithObject(object))) {
      try {
        use.run();
      } catch (FoundationException | UnsupportedOperationException e) {
        // the library's own, or a field that the expression doesn't have
      }
    }
  }

  @Test
  void deepValuesOnASmallStack() throws Throwable {
    Object deep = 1L;
    for (int i = 0; i < 990; i++) {
      deep = i % 2 == 0 ? List.of(deep) : Map.of("k", deep);
    }
    Object value = deep;
    Object deeper = deep;
    for (int i = 0; i < 100_000; i++) {
      deeper = List.of(deeper);
    }
    Object tooDeep = deeper;
    AtomicReference<Throwable> failed = new AtomicReference<>();
    Thread thread = new Thread(null, () -> {
      try {
        NSExpression e = constant(value);
        assertEquals(e, constant(value));
        e.hash();
        // too deep to have a text, so it says so
        assertTrue(e.toString().startsWith("NSExpression["), e::toString);
        Object got = e.constantValue();
        for (int i = 989; i >= 0; i--) {
          got = i % 2 == 0 ? ((List<?>) got).get(0) : ((Map<?, ?>) got).get("k");
        }
        assertEquals(1L, got);
        for (Runnable use : List.<Runnable>of(
            () -> e.expressionValueWithObject(Map.of()),
            () -> NSPredicate.predicateWithFormat("a == %@", List.of(value)),
            () -> parsed("a == $v").evaluateWithObject(value, Map.of("v", value)),
            () -> NSComparisonPredicate.predicateWithLeftExpression(e, e, NSDirectPredicateModifier, NSEqualToPredicateOperatorType, 0).evaluateWithObject(null))) {
          try {
            use.run();
          } catch (FoundationException x) {
            // nested too deeply for the library, which it says
          }
        }
        assertThrows(IllegalArgumentException.class, () -> constant(tooDeep));
        assertThrows(IllegalArgumentException.class, () -> parsed("a == 1").evaluateWithObject(tooDeep));
      } catch (Throwable t) {
        failed.set(t);
      }
    }, "small", 256 << 10);
    thread.start();
    thread.join();
    if (failed.get() != null) {
      throw failed.get();
    }
  }
}
