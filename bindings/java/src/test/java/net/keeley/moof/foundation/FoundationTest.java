package net.keeley.moof.foundation;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.math.BigInteger;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.time.OffsetDateTime;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;

class FoundationTest {
  private static PredicateResult eval(String format, PredicateOptions opts) {
    return Foundation.evaluatePredicate(format, opts);
  }

  @Test
  void theJarSaysWhatLicensesItHas() throws Exception {
    Path classes = Path.of(Foundation.class.getProtectionDomain().getCodeSource().getLocation().toURI());
    assertTrue(Files.readString(classes.resolve("META-INF/THIRD-PARTY-NOTICES.txt")).contains("UNICODE LICENSE V3"));
    assertTrue(Files.readString(classes.resolve("META-INF/LICENSE")).startsWith("MIT License"));
  }

  @Test
  void integerObject() {
    PredicateResult r = eval("a == 4", new PredicateOptions().object(Map.of("a", 4)));
    assertNull(r.error());
    assertTrue(r.value());
  }

  @Test
  void integerVersusRealDivision() {
    PredicateResult r = eval("a / 3 == 1", new PredicateOptions().object(Map.of("a", 4)));
    assertNull(r.error());
    assertTrue(r.value());
    r = eval("a / 3 == 1", new PredicateOptions().object(Map.of("a", 4.0)));
    assertNull(r.error());
    assertFalse(r.value());
  }

  @Test
  void parseErrorPositionCountsCharacters() {
    PredicateResult r = eval("\"\uD83D\uDE00\" ==", new PredicateOptions());
    assertNotNull(r.error());
    assertEquals("parse", r.error().phase());
    assertEquals(6, r.error().position());
    PredicateParseResult p = Foundation.parsePredicate("\"\uD83D\uDE00\" ==", new PredicateOptions());
    assertFalse(p.ok());
    assertEquals(6, p.error().position());
  }

  @Test
  void deepNestingIsAnErrorAndTheNextCallWorks() {
    PredicateResult r = eval("(".repeat(100000), new PredicateOptions());
    assertNotNull(r.error());
    r = eval("a == 4", new PredicateOptions().object(Map.of("a", 4)));
    assertTrue(r.value());
  }

  @Test
  void nowWorksWithoutNow() {
    PredicateResult r = eval("now() > %@", new PredicateOptions().arguments(List.of(Instant.parse("2020-01-01T00:00:00Z"))));
    assertNull(r.error());
    assertTrue(r.value());
    r = eval("now() == now()", new PredicateOptions());
    assertNull(r.error());
  }

  @Test
  void injectedNowIsWhatNowReturns() {
    Instant now = Instant.parse("2001-01-01T00:00:00.000000500Z");
    PredicateResult r = eval("now() == %@", new PredicateOptions().arguments(List.of(now)).now(now));
    assertNull(r.error());
    assertTrue(r.value());
    r = eval("now() == %@", new PredicateOptions().arguments(List.of(now)).now(now.plusNanos(1)));
    assertNull(r.error());
    assertFalse(r.value());
  }

  @Test
  void emptyOrNullReleaseIsTheDefault() {
    for (String release : new String[] {"", null}) {
      PredicateResult r = eval("1 == 1", new PredicateOptions().release(release));
      assertNull(r.error(), String.valueOf(release));
      assertEquals("27.2.1-26B131", r.release());
    }
  }

  @Test
  void tenMegabyteFormatIsTrue() {
    String pad = " ".repeat(5 << 20);
    PredicateResult r = eval(pad + "TRUEPREDICATE" + pad, new PredicateOptions());
    assertNull(r.error());
    assertTrue(r.value());
  }

  @Test
  void unrecordedReleaseWarns() {
    PredicateResult r = eval("a == 4", new PredicateOptions().object(Map.of("a", 4)).release("15.5"));
    assertNull(r.error());
    assertFalse(r.warnings().isEmpty());
  }

  @Test
  void argumentsVariablesAndDates() {
    Instant d = Instant.parse("2001-01-01T00:00:00.000000500Z");
    PredicateResult r = eval("%K == %@ AND $v == 2 AND d == %@", new PredicateOptions()
        .arguments(List.of(new KeyPath("a"), 4, d))
        .object(Map.of("a", 4, "d", d))
        .variables(Map.of("v", 2)));
    assertNull(r.error());
    assertTrue(r.value());
  }

  @Test
  void releases() {
    List<Release> rs = Foundation.releases();
    assertFalse(rs.isEmpty());
    assertEquals(1, rs.stream().filter(Release::isDefault).count());
  }

  @Test
  void nativeNumbersDataAndNesting() {
    assertTrue(eval("a == 9223372036854775807", new PredicateOptions().object(Map.of("a", BigInteger.valueOf(Long.MAX_VALUE)))).value());
    assertTrue(eval("a < 1 AND a > -1 AND a != 0", new PredicateOptions().object(Map.of("a", Double.NaN))).value());
    assertTrue(eval("1 / a < 0", new PredicateOptions().object(Map.of("a", -0.0))).value());
    assertTrue(eval("x == %@", new PredicateOptions().object(Map.of("x", new byte[] {0, 1, (byte) 255})).arguments(List.of(new byte[] {0, 1, (byte) 255}))).value());
    assertTrue(eval("a.@count == 3", new PredicateOptions().object(Map.of("a", List.of(1, 2, 3)))).value());
    Map<String, Object> m = new LinkedHashMap<>();
    m.put("x", null);
    assertTrue(eval("x == nil", new PredicateOptions().object(m)).value());
    assertTrue(eval("%K == 1", new PredicateOptions().object(Map.of("real", Map.of("int", 1))).arguments(List.of(new KeyPath("real.int")))).value());
  }

  @Test
  void encoding() {
    Object[][] ok = {
      {null, "null"},
      {true, "true"},
      {(byte) -3, "-3"},
      {(short) 7, "7"},
      {Long.MAX_VALUE, "9223372036854775807"},
      {Long.MIN_VALUE, "-9223372036854775808"},
      {BigInteger.valueOf(Long.MIN_VALUE), "-9223372036854775808"},
      {4.0, "{\"real\":\"4\"}"},
      {-0.0, "{\"real\":\"-0\"}"},
      {Double.NaN, "{\"real\":\"NaN\"}"},
      {Double.POSITIVE_INFINITY, "{\"real\":\"+Inf\"}"},
      {Double.NEGATIVE_INFINITY, "{\"real\":\"-Inf\"}"},
      {1e-7, "{\"real\":\"1e-7\"}"},
      {1e-6, "{\"real\":\"0.000001\"}"},
      {1.5e-10, "{\"real\":\"1.5e-10\"}"},
      {1e21, "{\"real\":\"1e+21\"}"},
      {1.5e300, "{\"real\":\"1.5e+300\"}"},
      {1e20, "{\"real\":\"100000000000000000000\"}"},
      {123456.789, "{\"real\":\"123456.789\"}"},
      {0.1, "{\"real\":\"0.1\"}"},
      {Double.MIN_VALUE, "{\"real\":\"5e-324\"}"},
      {Double.MAX_VALUE, "{\"real\":\"1.7976931348623157e+308\"}"},
      {2e23, "{\"real\":\"2e+23\"}"},
      {1.5f, "{\"real\":\"1.5\"}"},
      {0.0, "{\"real\":\"0\"}"},
      {"a<b\"\n", "\"a<b\\\"\\n\""},
      {Instant.parse("2001-01-01T00:00:00Z"), "{\"date\":\"2001-01-01T00:00:00Z\"}"},
      {OffsetDateTime.of(2001, 1, 1, 0, 0, 0, 500000000, ZoneOffset.ofHours(1)).toInstant(), "{\"date\":\"2000-12-31T23:00:00.5Z\"}"},
      {Instant.parse("0000-01-01T00:00:00Z"), "{\"date\":\"0000-01-01T00:00:00Z\"}"},
      {Instant.parse("9999-12-31T23:59:59.999999999Z"), "{\"date\":\"9999-12-31T23:59:59.999999999Z\"}"},
      {new byte[] {0, 1, 2, (byte) 255}, "{\"data\":\"AAEC/w==\"}"},
      {new byte[] {}, "{\"data\":\"\"}"},
      {new byte[] {1}, "{\"data\":\"AQ==\"}"},
      {List.of(1, "a"), "[1,\"a\"]"},
      {Map.of("b", 1, "a", 2), "{\"dictionary\":{\"a\":2,\"b\":1}}"},
      {Map.of("real", "x"), "{\"dictionary\":{\"real\":\"x\"}}"},
      {Map.of("int", 1, "date", 2), "{\"dictionary\":{\"date\":2,\"int\":1}}"},
    };
    for (Object[] c : ok) {
      StringBuilder b = new StringBuilder();
      Values.encode(b, c[0]);
      assertEquals(c[1], b.toString());
    }
    Object[] bad = {
      BigInteger.ONE.shiftLeft(63),
      BigInteger.ONE.shiftLeft(63).negate().subtract(BigInteger.ONE),
      Instant.parse("9999-12-31T23:59:59Z").plusSeconds(1),
      Instant.parse("0000-01-01T00:00:00Z").minusSeconds(1),
      new Object(),
      new int[] {1},
      List.of(new Object()),
      Map.of(1, 2),
      "\uD800",
      List.of(Map.of("a", BigInteger.ONE.shiftLeft(64))),
      new java.util.concurrent.atomic.AtomicInteger(1),
      'c',
    };
    for (Object v : bad) {
      assertThrows(IllegalArgumentException.class, () -> Values.encode(new StringBuilder(), v), String.valueOf(v));
    }
    List<Object> deep = new ArrayList<>();
    deep.add(deep);
    assertThrows(IllegalArgumentException.class, () -> Values.encode(new StringBuilder(), deep));
    assertThrows(IllegalArgumentException.class, () -> eval("a == 1", new PredicateOptions().now(Instant.parse("9999-12-31T23:59:59Z").plusSeconds(1))));
  }

  @Test
  void errorCodesAreTheCodesTheLibraryReports() {
    assertEquals(ErrorCode.EXPECTED_VALUE, ErrorCode.of(eval("a ==", new PredicateOptions()).error().code()));
    PredicateResult r = eval("1 == 1", new PredicateOptions().release("15.5"));
    assertEquals(ErrorCode.RELEASE_NOT_RECORDED.code(), r.warnings().get(0).code());
    assertEquals(ErrorCode.UNKNOWN, ErrorCode.of("no-such-code"));
    assertEquals(ErrorCode.UNKNOWN, ErrorCode.of(null));
    assertEquals("", ErrorCode.UNKNOWN.code());
  }
}
