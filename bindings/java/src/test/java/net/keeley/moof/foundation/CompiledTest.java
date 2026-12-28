package net.keeley.moof.foundation;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertInstanceOf;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.math.BigInteger;
import java.nio.charset.StandardCharsets;
import java.time.Instant;
import java.util.AbstractList;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.function.Executable;

class CompiledTest {
  private static NSPredicate compile(String format, Object... args) {
    return NSPredicate.predicateWithFormat(format, Arrays.asList(args));
  }

  private static Map<String, Object> a(Object value) {
    return Map.of("a", value);
  }

  private static EvalOptions variables(Map<String, ?> v) {
    return EvalOptions.builder().variables(v).build();
  }

  private static void assertCode(ErrorCode code, PredicateError error) {
    assertEquals(code, ErrorCode.of(error.code()), error.toString());
  }

  private static String text(NSPredicate p) {
    return new String(p.toBytes(), StandardCharsets.UTF_8);
  }

  private static NSPredicate fromText(String text) {
    return NSPredicate.fromBytes(text.getBytes(StandardCharsets.UTF_8));
  }

  @Test
  void compileAndEvaluate() {
    NSPredicate p = compile("%K >= %@ AND name BEGINSWITH $prefix", new KeyPath("age"), 18);
    EvalOptions opts = variables(Map.of("prefix", "a"));
    assertTrue(p.evaluateWithObject(Map.of("age", 20, "name", "ann"), opts));
    assertFalse(p.evaluateWithObject(Map.of("age", 17, "name", "ann"), opts));
    PredicateResult r = p.evaluateDetailed(Map.of("age", 20, "name", "bob"), opts);
    assertNull(r.error());
    assertFalse(r.value());
    assertEquals(p.release(), r.release());
    assertTrue(compile("SELF == nil").evaluateWithObject(null));
    assertTrue(compile("a == 1").evaluateDetailed(a(1)).value());
  }

  @Test
  void now() {
    Instant t = Instant.parse("2001-02-03T04:05:06.000000007Z");
    NSPredicate p = compile("now() == %@", t);
    assertTrue(p.evaluateWithObject(null, EvalOptions.builder().now(t).build()));
    assertFalse(p.evaluateWithObject(null));
    assertTrue(compile("now() > %@", t).evaluateWithObject(null));
  }

  @Test
  void errorsHaveAPhaseEach() {
    PredicateFormatException parse = assertThrows(PredicateFormatException.class, () -> compile("\"\uD83D\uDE00\" =="));
    assertEquals("parse", parse.error().phase());
    assertEquals(6, parse.error().position());
    assertTrue(parse.getMessage().contains(parse.error().code()), parse.getMessage());

    PredicateFormatException release = assertThrows(PredicateFormatException.class, () -> NSPredicate.predicateWithFormat("a == 1", List.of(), "10.3"));
    assertEquals("release", release.error().phase());
    assertCode(ErrorCode.RELEASE_BEFORE_NSPREDICATE, release.error());

    NSPredicate unbound = compile("a == $x");
    PredicateEvaluationException evaluate = assertThrows(PredicateEvaluationException.class, () -> unbound.evaluateWithObject(a(1)));
    assertEquals("evaluate", evaluate.error().phase());
    PredicateResult r = unbound.evaluateDetailed(a(1));
    assertEquals(evaluate.error(), r.error());
    assertFalse(r.value());

    Map<String, Object> deep = Map.of();
    for (int i = 0; i < 70; i++) {
      deep = Map.of("a", deep);
    }
    Object tooDeep = deep;
    PredicateFormatException request = assertThrows(PredicateFormatException.class, () -> unbound.evaluateWithObject(tooDeep));
    assertCode(ErrorCode.REQUEST_INVALID, request.error());

    assertInstanceOf(FoundationException.class, parse);
    assertInstanceOf(FoundationException.class, evaluate);
    assertInstanceOf(FoundationException.class, new LibraryException("x"));
  }

  @Test
  void warningsCome() {
    NSPredicate p = NSPredicate.predicateWithFormat("a == 1", List.of(), "27.9");
    assertEquals(ErrorCode.RELEASE_NOT_RECORDED, ErrorCode.of(p.warnings().get(0).code()));
    assertTrue(p.evaluateWithObject(a(1)));
    assertEquals(p.warnings(), p.evaluateDetailed(a(1)).warnings());
    NSPredicate failing = NSPredicate.predicateWithFormat("a == $x", List.of(), "27.9");
    assertEquals(failing.warnings(), assertThrows(PredicateEvaluationException.class, () -> failing.evaluateWithObject(a(1))).warnings());
    assertEquals(List.of(), NSPredicate.predicateWithFormat("a == 1", null).warnings());
    assertEquals(p.release(), NSPredicate.predicateWithFormat("a == 1", null, "").release());
  }

  @Test
  void equalityAndHashing() {
    Map<NSPredicate, String> map = new HashMap<>();
    map.put(compile("x / 7 == 1"), "integer");
    map.put(compile("x / 7.0 == 1"), "real");
    assertEquals(2, map.size());
    assertEquals("integer", map.get(compile("x / 7 == 1")));
    assertEquals("real", map.get(compile("x / 7.0 == 1")));

    NSPredicate one = compile("a == 1");
    NSPredicate real = compile("a == 1.0");
    NSPredicate spaced = compile("a  ==  1");
    assertNotEquals(one, real);
    assertFalse(one.sameTree(real));
    assertTrue(one.isEqual(real));
    // As on a Mac, a real past 2^53 is equal to both of two integers that aren't equal to each other.
    NSPredicate large = compile("a == 9007199254740992");
    NSPredicate next = compile("a == 9007199254740993");
    NSPredicate both = compile("a == 9007199254740992.0");
    assertTrue(large.isEqual(both) && both.isEqual(next) && next.isEqual(next));
    assertFalse(large.isEqual(next));
    assertNotEquals(one, spaced);
    assertTrue(one.sameTree(spaced));
    assertEquals(compile("a == 1"), one);
    assertEquals(compile("a == 1").hash(), one.hash());
    assertEquals(compile("a == 1").hashCode(), one.hashCode());
    assertNotEquals(one, null);
    assertNotEquals(one, "a == 1");
    String key = text(one).replaceAll(".*\"key\":\"([0-9a-f]{16}).*", "$1");
    assertEquals(Long.parseUnsignedLong(key, 16), one.hash());

    NSPredicate nan = compile("a == %@", Double.NaN);
    assertEquals(nan, compile("a == %@", Double.NaN));
    assertTrue(nan.isEqual(compile("a == %@", Double.NaN)));
    assertFalse(nan.isEqual(one) || one.isEqual(nan));
  }

  @Test
  void canonicalFormatLosesNothing() {
    Instant date = Instant.parse("2001-02-03T04:05:06.123456789Z");
    byte[] data = {0, 1, 2, (byte) 255};
    NSPredicate p = compile("%K == %@ AND b == %@ AND c == %@ AND d == %@ AND e == %@ AND f == %@ AND g == %@",
        new KeyPath("a b"), date, data, Long.MIN_VALUE, -0.0, Double.NEGATIVE_INFINITY,
        Arrays.asList(Long.MAX_VALUE, 1.5, null, true), Map.of("k", "v\0"));
    NSPredicate.CanonicalFormat c = p.canonicalFormat();
    assertEquals(new KeyPath("a b"), c.arguments().get(0));
    assertEquals(date, c.arguments().get(1));
    assertArrayEquals(data, (byte[]) c.arguments().get(2));
    assertEquals(Long.MIN_VALUE, c.arguments().get(3));
    assertEquals(-0.0, c.arguments().get(4));
    assertEquals(Double.NEGATIVE_INFINITY, c.arguments().get(5));
    assertEquals(Arrays.asList(Long.MAX_VALUE, 1.5, null, true), c.arguments().get(6));
    assertEquals(Map.of("k", "v\0"), c.arguments().get(7));
    NSPredicate again = NSPredicate.fromCanonical(c.format(), c.arguments(), p.release());
    assertTrue(again.sameTree(p), again.toString());
    assertEquals(c.format(), again.canonicalFormat().format());

    ((byte[]) c.arguments().get(2))[0] = 9;
    assertArrayEquals(data, (byte[]) p.canonicalFormat().arguments().get(2));
    assertThrows(UnsupportedOperationException.class, () -> c.arguments().add(1));
    assertEquals(p.predicateFormat(), p.toString());
    assertEquals("SIZE == 10", compile("size==10").toString());
    assertTrue(NSPredicate.fromCanonical("a == 1", List.of()).sameTree(compile("a == 1")));
  }

  @Test
  void longKeysAndStringsCanBeRead() {
    Map<String, Object> dictionary = Map.of("k".repeat(60_000), 1);
    NSPredicate p = compile("a == %@", dictionary);
    assertEquals(dictionary.keySet(), ((Map<?, ?>) p.canonicalFormat().arguments().get(0)).keySet());
    assertEquals(p, NSPredicate.fromBytes(p.toBytes()));
  }

  @Test
  void theErrorOfABadValueSaysWhereItIs() {
    NSPredicate p = NSPredicate.predicateWithValue(true);
    Map<String, Object> bad = Map.of("a", List.of(1, Map.of("b c", new Object())));
    String message = ": cannot encode a value of type java.lang.Object";
    assertEquals("moof: object[\"a\"][1][\"b c\"]" + message, assertThrows(IllegalArgumentException.class, () -> p.evaluateWithObject(bad)).getMessage());
    assertEquals("moof: objects[1][\"a\"][1][\"b c\"]" + message, assertThrows(IllegalArgumentException.class, () -> p.evaluateMany(List.of(1, bad))).getMessage());
    assertEquals("moof: variables[\"x\"][0]" + message, assertThrows(IllegalArgumentException.class, () -> p.predicateWithSubstitutionVariables(Map.of("x", List.of(new Object())))).getMessage());
    assertEquals("moof: arguments[0][\"k\"]" + message, assertThrows(IllegalArgumentException.class, () -> compile("a == %@", Map.of("k", new Object()))).getMessage());
    assertEquals("moof" + message, assertThrows(IllegalArgumentException.class, () -> p.evaluateWithObject(new Object())).getMessage());
    List<Object> itself = new ArrayList<>();
    itself.add(itself);
    assertTrue(assertThrows(IllegalArgumentException.class, () -> p.evaluateWithObject(itself)).getMessage().startsWith("moof: value is nested"));
  }

  @Test
  void oneCatchGetsTheCodeOfEitherErrorOfAPredicate() {
    List<String> codes = new ArrayList<>();
    for (Executable use : List.<Executable>of(() -> compile("a =="), () -> compile("a > 3").evaluateWithObject(Map.of("a", "x")))) {
      try {
        use.execute();
      } catch (PredicateErrorException e) {
        codes.add(e.error().code() + " " + e.warnings().size());
      } catch (Throwable other) {
        throw new AssertionError(other);
      }
    }
    assertEquals(List.of("expected-value 0", "order-string 0"), codes);
  }

  @Test
  void aConstantSaysWhereAndALongPathIsCut() {
    String message = ": cannot encode a value of type java.lang.Object";
    assertEquals("moof: constantValue[\"y\"]" + message, assertThrows(IllegalArgumentException.class, () -> NSExpression.expressionForConstantValue(Map.of("y", new Object()))).getMessage());
    Object deep = new Object();
    for (int i = 0; i < 900; i++) {
      deep = List.of(deep);
    }
    Object bad = Map.of("k".repeat(1000), deep);
    NSPredicate p = NSPredicate.predicateWithValue(true);
    assertEquals("moof: object[\"" + "k".repeat(200) + "...\"]" + "[0]".repeat(6) + "..." + message, assertThrows(IllegalArgumentException.class, () -> p.evaluateWithObject(bad)).getMessage());
    assertEquals("moof: object[\"q\\\"x\"]" + message, assertThrows(IllegalArgumentException.class, () -> p.evaluateWithObject(Map.of("q\"x", new Object()))).getMessage());
    assertEquals("moof: variables[\"q\\\"x\"]" + message, assertThrows(IllegalArgumentException.class, () -> p.predicateWithSubstitutionVariables(Map.of("q\"x", new Object()))).getMessage());
  }

  @Test
  void parseHasTheWarningsOfThePredicate() {
    assertEquals(compile("size == 10").warnings(), Foundation.parsePredicate("size == 10", new PredicateOptions()).warnings());
    assertEquals(List.of(), Foundation.parsePredicate("a == 1", new PredicateOptions()).warnings());
    assertEquals(List.of(), Foundation.parsePredicate("a ==", new PredicateOptions()).warnings());
  }

  @Test
  void bytesRoundTrip() {
    NSPredicate p = NSPredicate.predicateWithFormat("a == %@", List.of(1), "27.9");
    NSPredicate q = NSPredicate.fromBytes(p.toBytes());
    assertEquals(p, q);
    assertEquals(p.hash(), q.hash());
    assertTrue(p.sameTree(q));
    assertTrue(p.isEqual(q));
    assertEquals(p.release(), q.release());
    assertEquals(p.canonicalFormat(), q.canonicalFormat());
    // It has no warnings until something, printing included, has decoded it.
    assertEquals(List.of(), q.warnings());
    assertEquals(p.toString(), q.toString());
    assertArrayEquals(p.toBytes(), q.toBytes());
    assertTrue(q.evaluateWithObject(a(1)));
    assertEquals(p.warnings(), q.warnings());
    q.toBytes()[0] = 'x';
    assertArrayEquals(p.toBytes(), q.toBytes());
  }

  @Test
  void fromBytesRefusesWhatIsNotAnEncoding() {
    String good = text(compile("a == 1"));
    for (String bad : List.of(
        "", "x", "[]", "null", "{}", good + "{}", good.substring(1),
        good.replace("\"version\":1", "\"version\":0"),
        good.replace("\"version\":1", "\"version\":\"1\""),
        good.replace("\"version\":1", "\"version\":1.5"),
        good.replace("\"release\":", "\"released\":"),
        good.replace("\"derived\":", "\"derive\":"),
        good.replaceFirst("\"key\":\"..", "\"key\":\"XY"),
        good.replaceFirst("\"id\":\"..", "\"id\":\""),
        good.replace("\"arguments\":[]}", "\"arguments\":[{\"value\":{\"real\":\"x\"}}]}"))) {
      assertThrows(IllegalArgumentException.class, () -> fromText(bad), bad);
    }
    assertThrows(IllegalArgumentException.class, () -> NSPredicate.fromBytes(new byte[] {'{', (byte) 0xff, '}'}));
  }

  /** A later version of the layout needn't have the fields that the methods need. */
  @Test
  void fromBytesOfALaterVersionSaysSo() {
    String good = text(compile("a == 1"));
    for (String newer : List.of("{\"version\":2}", "{\"version\":2,\"release\":{},\"derived\":[]}", good.replace("\"version\":1", "\"version\":18446744073709551615"))) {
      PredicateFormatException e = assertThrows(PredicateFormatException.class, () -> fromText(newer), newer);
      assertCode(ErrorCode.COMPILED_TOO_NEW, e.error());
      assertEquals("request", e.error().phase());
    }
    // the core gives the same message
    PredicateError mine = assertThrows(PredicateFormatException.class, () -> fromText("{\"version\":2}")).error();
    String core = Foundation.callJson("decode", "{\"compiled\":{\"version\":2}}");
    assertTrue(core.contains("\"message\":\"" + mine.message() + "\""), core);
  }

  @Test
  void anEvaluationErrorOfAStoredPredicateHasItsWarnings() {
    NSPredicate p = NSPredicate.fromBytes(text(NSPredicate.predicateWithFormat("uppercase(a) == 'A'", null)).replace("\"release\":\"27.2.1-26B131\",\"requested\":null", "\"release\":\"10.4.11-8S2167\",\"requested\":\"10.4.5\"").getBytes(StandardCharsets.UTF_8));
    PredicateResult r = p.evaluateDetailed(a(1));
    assertCode(ErrorCode.RELEASE_DOESNT_PARSE, r.error());
    assertEquals(List.of(ErrorCode.RELEASE_OLDER_THAN_RECORDINGS.code()), r.warnings().stream().map(Warning::code).toList());
    assertEquals(r.warnings(), assertThrows(PredicateFormatException.class, () -> p.evaluateWithObject(a(1))).warnings());
  }

  @Test
  void aStoredPredicateThatIsWrongIsAPredicateError() {
    String good = text(compile("a == 1"));
    NSPredicate newer = fromText(good.replace("\"release\":\"27.2.1-26B131\"", "\"release\":\"99.1-45A123\""));
    NSPredicate changed = fromText(good.replace("\"format\":\"a == 1\",\"arguments\":[],\"variables\"", "\"format\":\"a == 2\",\"arguments\":[],\"variables\""));
    // Until they are decoded they answer from what they say of themselves, which is that they are equal.
    assertEquals(newer, changed);
    for (NSPredicate p : List.of(newer, changed)) {
      ErrorCode code = p == newer ? ErrorCode.COMPILED_TOO_NEW : ErrorCode.COMPILED_SOURCE_MISMATCH;
      PredicateFormatException first = assertThrows(PredicateFormatException.class, () -> p.evaluateWithObject(a(1)));
      assertCode(code, first.error());
      assertEquals(new PredicateResult(false, first.error(), List.of(), ""), p.evaluateDetailed(a(1)));
      assertThrows(PredicateFormatException.class, () -> p.evaluateMany(List.of(a(1)), EvalOptions.builder().build()));
      assertThrows(PredicateFormatException.class, () -> p.withRelease("27.3"));
      List<PredicateResult> all = NSPredicate.evaluateAll(List.of(p, compile("a == 1")), a(1), EvalOptions.builder().build());
      assertEquals(first.error(), all.get(0).error());
      assertTrue(all.get(1).value());
    }
  }

  @Test
  void withReleaseAndSubstitutionKeepTheVariables() {
    NSPredicate p = compile("a == $x AND b == $y");
    NSPredicate bound = p.predicateWithSubstitutionVariables(Map.of("x", 1));
    NSPredicate moved = bound.withRelease("26.0");
    assertTrue(moved.release().startsWith("26.0"), moved.release());
    assertTrue(moved.evaluateWithObject(Map.of("a", 1, "b", 2), variables(Map.of("y", 2))));
    assertFalse(moved.evaluateWithObject(Map.of("a", 3, "b", 2), variables(Map.of("x", 3, "y", 2))));
    assertEquals(p.release(), moved.withRelease(null).release());
    assertEquals(List.of(), bound.warnings());
    NSPredicate old = NSPredicate.predicateWithFormat("a == $x", List.of(), "10.4.11");
    NSPredicate withNull = old.predicateWithSubstitutionVariables(Collections.singletonMap("x", null));
    assertEquals(ErrorCode.SUBSTITUTION_UNCONFIRMED, ErrorCode.of(withNull.warnings().get(0).code()));
    NSPredicate minus = NSPredicate.predicateWithFormat("-$x == -1", List.of(), "10.4.11");
    assertThrows(PredicateFormatException.class, () -> minus.predicateWithSubstitutionVariables(Collections.singletonMap("x", null)));
  }

  @Test
  void batches() {
    NSPredicate p = compile("a == 1");
    EvalOptions none = EvalOptions.builder().build();
    List<PredicateResult> many = p.evaluateMany(Arrays.asList(a(1), a(2), null), none);
    assertEquals(3, many.size());
    assertTrue(many.get(0).value());
    assertFalse(many.get(1).value());
    assertFalse(many.get(2).value());
    assertEquals(List.of(), p.evaluateMany(List.of(), none));
    assertEquals(List.of(), NSPredicate.evaluateAll(List.of(), a(1), none));

    List<PredicateResult> all = NSPredicate.evaluateAll(List.of(p, compile("a == $x"), compile("a == 2")), a(1), none);
    assertTrue(all.get(0).value());
    assertEquals("evaluate", all.get(1).error().phase());
    assertFalse(all.get(2).value());
    assertNull(all.get(2).error());
  }

  @Test
  void anEmptyBatchHasWhatItSharesChecked() {
    NSPredicate p = compile("a == 1");
    NSPredicate refused = fromText(text(p).replace("\"format\":\"a == 1\",\"arguments\":[],\"variables\"", "\"format\":\"a == 2\",\"arguments\":[],\"variables\""));
    // a value that can be written and that nests deeper than the library reads
    List<Object> nested = List.of();
    for (int i = 0; i < 200; i++) {
      nested = List.of(nested);
    }
    List<Object> deep = nested;
    EvalOptions bad = variables(Map.of("v", deep));
    assertCode(ErrorCode.REQUEST_INVALID, assertThrows(PredicateFormatException.class, () -> p.evaluateMany(List.of(), bad)).error());
    // nothing is sent for a predicate that was refused either
    for (List<NSPredicate> none : List.of(List.<NSPredicate>of(), List.of(refused))) {
      assertCode(ErrorCode.REQUEST_INVALID, assertThrows(PredicateFormatException.class, () -> NSPredicate.evaluateAll(none, a(1), bad)).error());
    }
    assertCode(ErrorCode.REQUEST_INVALID, assertThrows(PredicateFormatException.class, () -> NSPredicate.evaluateAll(List.of(), deep)).error());
  }

  @Test
  void theCallersMistakesNameTheIndex() {
    NSPredicate p = compile("a == 1");
    EvalOptions none = EvalOptions.builder().build();
    for (Object bad : new Object[] {new Object(), BigInteger.ONE.shiftLeft(70), Map.of(1, 2), "\uD800", Instant.MAX, Instant.parse("+10000-01-01T00:00:00Z")}) {
      IllegalArgumentException one = assertThrows(IllegalArgumentException.class, () -> p.evaluateWithObject(bad));
      IllegalArgumentException many = assertThrows(IllegalArgumentException.class, () -> p.evaluateMany(List.of(a(1), bad), none));
      assertEquals(one.getMessage().replace("moof: ", "moof: objects[1]: "), many.getMessage());
    }
    List<NSPredicate> predicates = Arrays.asList(p, null);
    IllegalArgumentException e = assertThrows(IllegalArgumentException.class, () -> NSPredicate.evaluateAll(predicates, a(1), none));
    assertTrue(e.getMessage().contains("predicates[1]"), e.getMessage());
    assertThrows(IllegalArgumentException.class, () -> compile("a == %@", new Object()));
  }

  @Test
  void theCallersOwnExceptionsGoThroughUnchanged() {
    NSPredicate p = compile("a == 1");
    EvalOptions none = EvalOptions.builder().build();
    IllegalArgumentException own = new IllegalArgumentException("mine");
    List<Object> throwing = new AbstractList<>() {
      @Override
      public Object get(int i) {
        throw own;
      }

      @Override
      public int size() {
        return 1;
      }
    };
    assertSame(own, assertThrows(IllegalArgumentException.class, () -> p.evaluateMany(throwing, none)));
    assertSame(own, assertThrows(IllegalArgumentException.class, () -> p.evaluateMany(new ArrayList<>(List.of(throwing)), none)));
    assertSame(own, assertThrows(IllegalArgumentException.class, () -> p.evaluateWithObject(throwing)));
  }

  @Test
  void badNamesAndValuesAreNamed() {
    NSPredicate p = compile("a == $x");
    Map<String, Object> nullName = new HashMap<>();
    nullName.put(null, 1);
    Object bad = new Object();
    assertMessage("a variable name is null", () -> p.evaluateWithObject(a(1), variables(nullName)));
    assertMessage("a variable name is null", () -> p.predicateWithSubstitutionVariables(nullName));
    assertMessage("a variable name is null", () -> Foundation.evaluatePredicate("a == $x", new PredicateOptions().variables(nullName)));
    assertMessage("variables[\"y\"]: cannot encode", () -> p.evaluateWithObject(a(1), variables(Map.of("x", 1, "y", bad))));
    assertMessage("variables[\"x\"]: cannot encode", () -> p.predicateWithSubstitutionVariables(Map.of("x", bad)));
    assertMessage("arguments[1]: cannot encode", () -> compile("a == %@ AND b == %@", 1, bad));
    assertMessage("arguments[0]: string is not valid", () -> NSPredicate.fromCanonical("a == %@", List.of("\uD800")));
    assertMessage("arguments[0]: cannot encode", () -> Foundation.parsePredicate("a == %@", new PredicateOptions().arguments(List.of(bad))));
    assertMessage("a key path is null", () -> new KeyPath(null));
  }

  private static void assertMessage(String part, org.junit.jupiter.api.function.Executable call) {
    IllegalArgumentException e = assertThrows(IllegalArgumentException.class, call);
    assertTrue(e.getMessage().startsWith("moof: " + part), e.getMessage());
  }

  @Test
  void batchesWithoutOptions() {
    NSPredicate p = compile("a == 1");
    assertEquals(List.of(true, false), p.evaluateMany(List.of(a(1), a(2))).stream().map(PredicateResult::value).toList());
    assertEquals(List.of(true, false), NSPredicate.evaluateAll(List.of(p, compile("a == 2")), a(1)).stream().map(PredicateResult::value).toList());
  }

  @Test
  void canonicalFormatsWithNullComponentsCompare() {
    NSPredicate.CanonicalFormat empty = new NSPredicate.CanonicalFormat(null, null);
    assertEquals(empty, new NSPredicate.CanonicalFormat(null, null));
    assertEquals(empty.hashCode(), new NSPredicate.CanonicalFormat(null, null).hashCode());
    assertNotEquals(empty, new NSPredicate.CanonicalFormat("a", null));
    assertNotEquals(new NSPredicate.CanonicalFormat("a", List.of()), empty);
  }

  @Test
  void canonicalFormatsCompareDataByContent() {
    Object[] args = {new byte[] {1, 2}, Arrays.asList(new byte[] {3}, null), Map.of("k", new byte[] {4}), Double.NaN};
    String format = "a == %@ AND b == %@ AND c == %@ AND d == %@";
    NSPredicate.CanonicalFormat one = compile(format, args).canonicalFormat();
    NSPredicate.CanonicalFormat same = compile(format, args).canonicalFormat();
    assertEquals(one, same);
    assertEquals(one.hashCode(), same.hashCode());
    for (int i = 0; i < 3; i++) {
      Object[] other = args.clone();
      other[i] = i == 0 ? new byte[] {1, 3} : i == 1 ? Arrays.asList(new byte[] {4}, null) : Map.of("k", new byte[] {5});
      assertNotEquals(one, compile(format, other).canonicalFormat(), "argument " + i);
    }
    assertNotEquals(one, compile("a == %@", args[0]).canonicalFormat());
    assertNotEquals(one, null);
  }

  @Test
  void optionsAreACopy() {
    Map<String, Object> v = new HashMap<>(Map.of("x", 1));
    v.put("n", null);
    EvalOptions opts = variables(v);
    v.put("x", 2);
    assertTrue(compile("a == $x AND $n == nil").evaluateWithObject(a(1), opts));
  }
}
