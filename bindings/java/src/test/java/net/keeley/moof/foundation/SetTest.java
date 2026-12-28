package net.keeley.moof.foundation;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.fasterxml.jackson.databind.JsonNode;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import org.junit.jupiter.api.Test;

/** Sets as values: what is read as one, what comes back as one, and nodes that have one. */
class SetTest {
  private static Set<Object> set(Object... items) {
    return new LinkedHashSet<>(Arrays.asList(items));
  }

  private static NSExpression constant(Object value) {
    return NSExpression.expressionForConstantValue(value);
  }

  private static boolean holds(Object object, String format, Object... arguments) {
    return NSPredicate.predicateWithFormat(format, Arrays.asList(arguments)).evaluateWithObject(object);
  }

  private static Object valueOf(Object object, String format) {
    return NSExpression.expressionWithFormat(format).expressionValueWithObject(object);
  }

  @Test
  void aSetIsRead() {
    Map<String, Integer> keys = new HashMap<>();
    keys.put("a", 1);
    for (Set<?> s : List.of(set(1L, 2L), new HashSet<>(List.of(2, 1)), Set.of(1, 2))) {
      Map<String, Object> object = Map.of("s", s, "x", 1);
      assertTrue(holds(object, "s.@count == 2"));
      assertTrue(holds(object, "ANY s == 2"));
      assertTrue(holds(object, "2 IN s"));
      assertTrue(holds(object, "s IN {%@}", set(2, 1)));
      assertTrue(holds(object, "x IN %@", s));
      assertTrue(holds(object, "s == %@", s));
      assertTrue(NSPredicate.predicateWithFormat("$v == s").evaluateWithObject(object, Map.of("v", s)));
      assertTrue(new NSComparisonPredicate(NSExpression.expressionForKeyPath("s"), constant(s), NSComparisonPredicateModifier.NSDirectPredicateModifier, NSPredicateOperatorType.NSEqualToPredicateOperatorType, 0).evaluateWithObject(object));
      assertFalse(holds(object, "s == %@", List.of(1, 2)));
      assertFalse(holds(Map.of("s", List.of(1, 2)), "s == %@", s));
    }
    assertTrue(holds(Map.of("s", keys.keySet()), "\"a\" IN s AND s.@count == 1"));
  }

  @Test
  void aSetComesBackInTheLibrarysOrder() {
    for (Object value : List.of(valueOf(Map.of("s", set(2, 1)), "s"), valueOf(Map.of("s", set(Map.of("k", 2), Map.of("k", 1))), "s.k"))) {
      assertEquals(List.of(1L, 2L), new ArrayList<>((Set<?>) value));
      assertThrows(UnsupportedOperationException.class, () -> ((Set<?>) value).remove(1L));
    }
    assertEquals(Set.of(), valueOf(Map.of("x", Set.of()), "x"));
    Object nested = valueOf(Map.of("x", set(Map.of("a", Set.of()), set(Set.of(), 2), List.of(set(3)))), "x");
    assertEquals(set(set(2L, Set.of()), Map.of("a", Set.of()), List.of(set(3L))), nested);
    for (Object item : (Set<?>) nested) {
      assertTrue(((Set<?>) nested).contains(item), item.toString());
    }
  }

  @Test
  void anIntegerComesBackAsALong() {
    Set<?> s = (Set<?>) valueOf(Map.of("s", set(1, 2)), "s");
    assertFalse(s.contains(1));
    assertTrue(s.contains(1L));
  }

  @Test
  void inConstantsArgumentsAndSubstitution() {
    NSPredicate p = NSPredicate.predicateWithFormat("a == %@ AND b == $v", List.of(set(2, 1)));
    NSComparisonPredicate first = (NSComparisonPredicate) ((NSCompoundPredicate) p).subpredicates().get(0);
    assertEquals(List.of(1L, 2L), new ArrayList<>((Set<?>) first.rightExpression().constantValue()));
    NSPredicate.CanonicalFormat canonical = p.canonicalFormat();
    assertEquals(List.of(set(1L, 2L)), canonical.arguments());
    assertEquals(p, NSPredicate.fromCanonical(canonical.format(), canonical.arguments()));
    NSPredicate substituted = p.predicateWithSubstitutionVariables(Map.of("v", set(4, 3)));
    assertEquals(List.of(set(1L, 2L), set(3L, 4L)), substituted.canonicalFormat().arguments());
    NSPredicate.CanonicalFormat data = new NSPredicate.CanonicalFormat("x == %@", List.of(set(new byte[] {1})));
    NSPredicate.CanonicalFormat same = new NSPredicate.CanonicalFormat("x == %@", List.of(set(new byte[] {1})));
    assertEquals(data, same);
    assertEquals(data.hashCode(), same.hashCode());
  }

  @Test
  void equalityHashAndStoredFormsDoNotDependOnTheOrder() {
    List<Object> items = new ArrayList<>(Arrays.asList("b", "a", 3, 1.5, true, null, List.of(1, 2), Map.of("k", set(1, 2))));
    Set<Object> a = new LinkedHashSet<>(items);
    Collections.reverse(items);
    Set<Object> b = new LinkedHashSet<>(items);
    assertEquals(constant(a), constant(b));
    assertEquals(constant(a).hashCode(), constant(b).hashCode());
    assertEquals(constant(a).hash(), constant(b).hash());
    assertNotEquals(constant(set(1, 2)), constant(List.of(1, 2)));
    assertNotEquals(constant(set(1, 2)), constant(set(1, 3)));
    assertEquals(constant(set(1, 1L)), constant(set(1)));
    // a key of a dictionary that is named like the tag is only a key
    assertNotEquals(constant(Map.of("set", List.of(1, 2))), constant(Map.of("set", List.of(2, 1))));
    NSPredicate p = NSPredicate.predicateWithFormat("x == %@", List.of(a));
    NSPredicate loaded = NSPredicate.fromBytes(p.toBytes());
    assertEquals(p, loaded);
    assertEquals(p.hashCode(), loaded.hashCode());
  }

  @Test
  void aSetThatChangesLater() {
    Set<Object> s = set(1, 2);
    NSPredicate p = NSPredicate.predicateWithFormat("x == %@", List.of(s));
    NSExpression c = constant(s);
    s.add(3);
    assertTrue(p.evaluateWithObject(Map.of("x", set(1, 2))));
    assertEquals(constant(set(1, 2)), c);
  }

  @Test
  void nestingAndWhatCannotBeWritten() {
    assertTrue(holds(Map.of("x", nested(60)), "x != nil"));
    assertThrows(FoundationException.class, () -> holds(Map.of("x", nested(70)), "x != nil"));
    List<Object> loop = new ArrayList<>();
    loop.add(loop);
    assertTrue(assertThrows(IllegalArgumentException.class, () -> constant(Collections.singletonList(loop))).getMessage().contains("nested more than"));
    String message = assertThrows(IllegalArgumentException.class, () -> constant(Map.of("a", Set.of(new Object())))).getMessage();
    assertTrue(message.contains("[\"a\"]") && message.contains("java.lang.Object"), message);
  }

  private static Set<Object> nested(int levels) {
    Set<Object> value = set();
    for (int i = 1; i < levels; i++) {
      value = set(value);
    }
    return value;
  }

  @Test
  void everyPairOfTheNodeEqualityFixtures() throws IOException {
    JsonNode cases = Calls.MAPPER.readTree(Files.readString(Path.of("..", "..", "spec", "foundation", "nspredicate", "fixtures", "node-equality.json"), StandardCharsets.UTF_8));
    assertTrue(cases.size() >= 35);
    for (JsonNode c : cases) {
      String id = c.get("id").asText();
      ViewNode a = read(c.get("a"));
      ViewNode b = read(c.get("b"));
      assertEquals(c.get("hash_a").asText(), String.format("%016x", Views.hash(a)), id);
      assertEquals(c.get("hash_b").asText(), String.format("%016x", Views.hash(b)), id);
      assertEquals(c.get("equal").asBoolean(), Views.same(a, b), id);
      assertEquals(c.get("equal").asBoolean(), a.equals(b), id);
      assertEquals(c.get("equal").asBoolean(), b.equals(a), id);
    }
  }

  /** A node is compared and hashed by its dates in the library's form, and writes them as they were. */
  @Test
  void datesInANode() throws IOException {
    String[][] same = {
      {"{\"date\":\"2026-01-01T02:00:00.500+02:00\"}", "{\"date\":\"2026-01-01T00:00:00.5Z\"}"},
      {"{\"date\":\"2026-01-01T05:30:00.123456789+05:30\"}", "{\"date\":\"2026-01-01T00:00:00.123456789Z\"}"},
      {"{\"date\":\"2026-01-01T00:00:00.000000000Z\"}", "{\"date\":\"2026-01-01T00:00:00Z\"}"},
      {"{\"date\":\"2026-01-01t00:00:00z\"}", "{\"date\":\"2026-01-01T00:00:00Z\"}"},
      {"{\"date\":\"2025-12-31T23:00:00-01:00\"}", "{\"date\":\"2026-01-01T00:00:00Z\"}"},
      {"{\"date\":\"2024-02-28T23:00:00-02:00\"}", "{\"date\":\"2024-02-29T01:00:00Z\"}"},
      {"{\"date\":\"2026-12-31T23:59:60Z\"}", "{\"date\":\"2027-01-01T00:00:00Z\"}"},
      {"{\"date\":\"0000-01-01T01:00:00+01:00\"}", "{\"date\":\"0000-01-01T00:00:00Z\"}"},
      {"{\"date\":\"0001-01-01T00:00:00+00:01\"}", "{\"date\":\"0000-12-31T23:59:00Z\"}"},
      {"{\"date\":\"9999-12-31T22:00:00.9-01:59\"}", "{\"date\":\"9999-12-31T23:59:00.9Z\"}"},
      {"[{\"date\":\"2026-01-01T02:00:00.500+02:00\"}]", "[{\"date\":\"2026-01-01T00:00:00.5Z\"}]"},
      {"{\"dictionary\":{\"d\":{\"date\":\"2026-01-01T02:00:00.500+02:00\"}}}", "{\"dictionary\":{\"d\":{\"date\":\"2026-01-01T00:00:00.5Z\"}}}"},
      {"{\"set\":[{\"date\":\"2026-01-01T02:00:00.500+02:00\"},{\"date\":\"2026-01-01T00:00:00.5Z\"}]}", "{\"set\":[{\"date\":\"2026-01-01T00:00:00.5Z\"}]}"}
    };
    String[][] different = {
      {"{\"date\":\"2026-01-01T01:00:00.123456789+01:00\"}", "{\"date\":\"2026-01-01T00:00:00.123456788Z\"}"},
      {"{\"date\":\"2026-01-01T00:00:00+01:00\"}", "{\"date\":\"2026-01-01T00:00:00Z\"}"},
      {"{\"dictionary\":{\"date\":\"2026-01-01T02:00:00+02:00\"}}", "{\"dictionary\":{\"date\":\"2026-01-01T00:00:00Z\"}}"}
    };
    for (boolean equal : new boolean[] {true, false}) {
      for (String[] pair : equal ? same : different) {
        ViewNode a = read(Calls.MAPPER.readTree(pair[0]));
        ViewNode b = read(Calls.MAPPER.readTree(pair[1]));
        assertEquals(equal, Views.same(a, b), pair[0]);
        assertEquals(equal, a.equals(b), pair[0]);
        assertEquals(equal, b.equals(a), pair[0]);
        assertEquals(equal, Views.hash(a) == Views.hash(b), pair[0]);
        assertEquals(equal, a.hashCode() == b.hashCode(), pair[0]);
        assertTrue(Views.text(a).contains(pair[0]), pair[0]);
      }
    }
    ViewNode fine = read(Calls.MAPPER.readTree("{\"date\":\"2026-01-01T02:00:00.123456789+02:00\"}"));
    assertEquals(Instant.parse("2026-01-01T00:00:00.123456789Z"), ((NSExpression) fine).constantValue());
  }

  private static ViewNode read(JsonNode value) throws IOException {
    return Views.read(Calls.read("{\"nodes\":[{\"constant_value\":{\"constant_value\":" + Calls.MAPPER.writeValueAsString(value) + "}}],\"root\":0}"), "27.3");
  }
}
