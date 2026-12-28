package net.keeley.moof.foundation;

import static net.keeley.moof.foundation.NSMatchingOptions.NSMatchingAnchored;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;

import com.fasterxml.jackson.databind.JsonNode;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import org.junit.jupiter.api.Test;

/** NSRegularExpression and NSString's compare:options:. */
class StringsTest {
  private static final NSRange NOT_FOUND = new NSRange(NSRange.NSNotFound, 0);

  // A Java String can hold half of a surrogate pair, so every question can be asked.
  @Test
  void everyRecordedQuestion() throws Exception {
    for (Map.Entry<String, Integer> file : Map.of("regular-expressions.ndjson", 633, "string-comparisons.ndjson", 520).entrySet()) {
      int asked = 0;
      List<String> wrong = new ArrayList<>();
      for (String line : Files.readAllLines(Path.of("..", "..", "spec", "foundation", file.getKey()), StandardCharsets.UTF_8)) {
        if (line.isEmpty()) {
          continue;
        }
        JsonNode question = Calls.read(line);
        asked++;
        JsonNode want = question.has("error") ? question.get("error") : question.get("response");
        JsonNode got;
        try {
          got = Calls.MAPPER.valueToTree(ask(question.get("op").asText(), question.get("request")));
        } catch (StringException e) {
          got = Calls.MAPPER.valueToTree(e.code());
        }
        // compared as read back from text, which has one kind of number for each size
        if (!Calls.read(Calls.MAPPER.writeValueAsString(got)).equals(want)) {
          wrong.add(line + " got " + got);
        }
      }
      assertEquals(List.of(), wrong.subList(0, Math.min(wrong.size(), 5)), file.getKey());
      assertEquals(file.getValue(), asked, file.getKey());
    }
  }

  // The members of the response, asked for as a program would.
  private static Map<String, Object> ask(String op, JsonNode r) {
    String string = r.path("string").asText();
    long options = r.path("matchingOptions").asLong();
    NSRange range = r.has("range") ? new NSRange(r.get("range").get(0).asInt(), r.get("range").get(1).asInt()) : null;
    if (op.equals("string_compare")) {
      return Map.of("result", NSString.compare(r.get("a").asText(), r.get("b").asText(), r.path("options").asLong(), range).rawValue());
    }
    if (op.equals("regex_escape")) {
      return Map.of("string", r.path("template").asBoolean() ? NSRegularExpression.escapedTemplateForString(string) : NSRegularExpression.escapedPatternForString(string));
    }
    NSRegularExpression re = NSRegularExpression.regularExpressionWithPattern(r.get("pattern").asText(), r.path("options").asLong());
    String template = r.path("template").asText();
    return switch (op) {
      case "regex_info" -> Map.of("groups", re.numberOfCaptureGroups(), "names", re.names);
      case "regex_count" -> Map.of("count", re.numberOfMatchesInString(string, options, range));
      case "regex_matches" -> {
        List<NSTextCheckingResult> matches;
        if (r.has("limit")) {
          assertEquals(1, r.get("limit").asInt(), "no method has another limit");
          NSTextCheckingResult first = re.firstMatchInString(string, options, range);
          matches = first == null ? List.of() : List.of(first);
        } else {
          matches = re.matchesInString(string, options, range);
        }
        yield Map.of("matches", matches.stream().map(m -> m.ranges).toList());
      }
      case "regex_replace" -> Map.of("string", re.stringByReplacingMatchesInString(string, options, range, template), "count", re.numberOfMatchesInString(string, options, range));
      case "regex_replacement" -> {
        int[] match = Calls.MAPPER.convertValue(r.get("match"), int[].class);
        yield Map.of("string", re.replacementStringForResult(new NSTextCheckingResult(match, re.names, string), string, r.path("offset").asInt(), template));
      }
      default -> throw new AssertionError("no such op " + op);
    };
  }

  @Test
  void theConstantsHaveApplesNumbers() {
    assertEquals(
        List.of(1L, 2L, 4L, 8L, 16L, 32L, 64L),
        List.of(
            NSRegularExpressionOptions.NSRegularExpressionCaseInsensitive,
            NSRegularExpressionOptions.NSRegularExpressionAllowCommentsAndWhitespace,
            NSRegularExpressionOptions.NSRegularExpressionIgnoreMetacharacters,
            NSRegularExpressionOptions.NSRegularExpressionDotMatchesLineSeparators,
            NSRegularExpressionOptions.NSRegularExpressionAnchorsMatchLines,
            NSRegularExpressionOptions.NSRegularExpressionUseUnixLineSeparators,
            NSRegularExpressionOptions.NSRegularExpressionUseUnicodeWordBoundaries));
    assertEquals(
        List.of(4L, 8L, 16L),
        List.of(NSMatchingOptions.NSMatchingAnchored, NSMatchingOptions.NSMatchingWithTransparentBounds, NSMatchingOptions.NSMatchingWithoutAnchoringBounds));
    assertEquals(
        List.of(1L, 2L, 4L, 8L, 64L, 128L, 256L, 512L, 1024L),
        List.of(
            NSStringCompareOptions.NSCaseInsensitiveSearch,
            NSStringCompareOptions.NSLiteralSearch,
            NSStringCompareOptions.NSBackwardsSearch,
            NSStringCompareOptions.NSAnchoredSearch,
            NSStringCompareOptions.NSNumericSearch,
            NSStringCompareOptions.NSDiacriticInsensitiveSearch,
            NSStringCompareOptions.NSWidthInsensitiveSearch,
            NSStringCompareOptions.NSForcedOrderingSearch,
            NSStringCompareOptions.NSRegularExpressionSearch));
    assertEquals(
        List.of(-1L, 0L, 1L),
        List.of(NSComparisonResult.NSOrderedAscending.rawValue(), NSComparisonResult.NSOrderedSame.rawValue(), NSComparisonResult.NSOrderedDescending.rawValue()));
  }

  @Test
  void aResultHasRangesNamesAndTexts() {
    NSRegularExpression re = NSRegularExpression.regularExpressionWithPattern("(?<year>\\d{4})-(\\d\\d)(x)?");
    assertEquals(3, re.numberOfCaptureGroups());
    String string = "\uD83D\uDE00 2024-12";
    NSTextCheckingResult match = re.firstMatchInString(string);
    assertEquals(new NSRange(3, 7), match.range());
    assertEquals(4, match.numberOfRanges());
    assertEquals(new NSRange(8, 2), match.rangeAtIndex(2));
    assertEquals(NOT_FOUND, match.rangeAtIndex(3));
    assertEquals(new NSRange(3, 4), match.rangeWithName("year"));
    assertEquals(NOT_FOUND, match.rangeWithName("month"));
    assertEquals(List.of("2024-12", "12", "2024"), List.of(match.text(), match.text(2), match.text("year")));
    assertNull(match.text(3));
    assertNull(match.text(4));
    assertNull(match.text(-1));
    assertNull(match.text("month"));
    assertThrows(IndexOutOfBoundsException.class, () -> match.rangeAtIndex(4));
    assertNull(re.firstMatchInString("none"));
    assertEquals("12/2024", re.replacementStringForResult(match, string, 0, "$2/$1"));
    assertEquals("2024", re.replacementStringForResult(match, "> " + string, 2, "$1"));
  }

  @Test
  void theFirstRangeTakesTheOptions() {
    NSRegularExpression re = NSRegularExpression.regularExpressionWithPattern("b");
    assertEquals(new NSRange(1, 1), re.rangeOfFirstMatchInString("ab"));
    assertEquals(NOT_FOUND, re.rangeOfFirstMatchInString("ab", NSMatchingAnchored));
  }

  @Test
  void aRangeOutsideOfTheString() {
    NSRegularExpression re = NSRegularExpression.regularExpressionWithPattern("a+");
    String s = "aa \uD83D\uDE00 aaa a";
    for (NSRange outside : List.of(new NSRange(0, 100), new NSRange(100, 0), new NSRange(-1, 1), new NSRange(1, -1), NOT_FOUND, new NSRange(Integer.MIN_VALUE, Integer.MAX_VALUE))) {
      List<Runnable> calls = List.of(
          () -> re.matchesInString(s, 0, outside),
          () -> re.firstMatchInString(s, 0, outside),
          () -> re.rangeOfFirstMatchInString(s, 0, outside),
          () -> re.numberOfMatchesInString(s, 0, outside),
          () -> re.stringByReplacingMatchesInString(s, 0, outside, "x"),
          () -> NSString.compare(s, s, 0, outside));
      for (Runnable call : calls) {
        assertEquals(ErrorCode.RANGE_OUTSIDE_STRING.code(), assertThrows(StringException.class, call::run).code(), outside.toString());
      }
    }
  }

  @Test
  void halfOfASurrogatePairGoesThereAndBack() {
    NSRegularExpression half = NSRegularExpression.regularExpressionWithPattern("\uD83D");
    assertEquals("\uD83D", half.firstMatchInString("a\uD83Db").text());
    assertEquals("\\.\uDC00", NSRegularExpression.escapedPatternForString(".\uDC00"));
    assertEquals("\uD800\uD83D\uDE00", NSRegularExpression.regularExpressionWithPattern("a").stringByReplacingMatchesInString("\uD800a", "\uD83D\uDE00"));
    assertEquals(NSComparisonResult.NSOrderedSame, NSString.compare("\uD800", "\uD800"));
  }

  @Test
  void whatIsWrongIsAnException() {
    StringException e = assertThrows(StringException.class, () -> NSRegularExpression.regularExpressionWithPattern("(a"));
    assertEquals(ErrorCode.REGEX_INVALID.code(), e.code());
    assertEquals("parse", e.phase());
    assertEquals(Map.of("error", "U_REGEX_MISMATCHED_PAREN"), e.values());
    assertEquals(ErrorCode.OPTIONS_UNKNOWN.code(), assertThrows(StringException.class, () -> NSRegularExpression.regularExpressionWithPattern("a", 1 << 20)).code());
    assertEquals(ErrorCode.OPTIONS_UNKNOWN.code(), assertThrows(StringException.class, () -> NSString.compare("a", "a", 1 << 20)).code());
    assertThrows(NullPointerException.class, () -> NSRegularExpression.regularExpressionWithPattern(null));
    assertThrows(NullPointerException.class, () -> NSString.compare("a", null));
  }

  @Test
  void expressionsAreEqualByPatternAndOptions() {
    NSRegularExpression re = NSRegularExpression.regularExpressionWithPattern("a+", 1);
    NSRegularExpression same = NSRegularExpression.regularExpressionWithPattern("a+", 1);
    assertEquals(re, same);
    assertEquals(re.hashCode(), same.hashCode());
    assertNotEquals(re, NSRegularExpression.regularExpressionWithPattern("a+"));
    assertNotEquals(re, NSRegularExpression.regularExpressionWithPattern("b+", 1));
    assertNotEquals(re, "a+");
  }

  @Test
  void optionsOfMinusOneAreUnknown() {
    NSRegularExpression re = NSRegularExpression.regularExpressionWithPattern("a");
    List<Runnable> calls = List.of(
        () -> NSRegularExpression.regularExpressionWithPattern("a", -1),
        () -> NSString.compare("a", "b", -1),
        () -> re.matchesInString("a", -1),
        () -> re.firstMatchInString("a", -1),
        () -> re.rangeOfFirstMatchInString("a", -1),
        () -> re.numberOfMatchesInString("a", -1),
        () -> re.stringByReplacingMatchesInString("a", -1, null, "b"));
    for (Runnable call : calls) {
      assertEquals(ErrorCode.OPTIONS_UNKNOWN.code(), assertThrows(StringException.class, call::run).code());
    }
  }

  @Test
  void notFoundIsTheLargestInt() {
    assertEquals(2147483647, NSRange.NSNotFound);
  }

  @Test
  void anExpressionsOptionsAreUsedForAResultAndShown() {
    NSRegularExpression re = NSRegularExpression.regularExpressionWithPattern("(", NSRegularExpressionOptions.NSRegularExpressionIgnoreMetacharacters);
    assertEquals(4, re.options());
    assertEquals("(!", re.replacementStringForResult(re.firstMatchInString("a(b"), "a(b", 0, "$0!"));
  }

  @Test
  void theFirstMatchStopsTheSearch() {
    // the search after the match at "x" goes on until its limit
    NSRegularExpression re = NSRegularExpression.regularExpressionWithPattern("x|(a+)+\\1b");
    String s = "x" + "a".repeat(40);
    assertEquals(ErrorCode.REGEX_TOO_SLOW.code(), assertThrows(StringException.class, () -> re.matchesInString(s)).code());
    assertEquals(new NSRange(0, 1), re.firstMatchInString(s).range());
    assertEquals(new NSRange(0, 1), re.rangeOfFirstMatchInString(s));
  }

  @Test
  void oneExpressionInManyThreads() throws Exception {
    NSRegularExpression re = NSRegularExpression.regularExpressionWithPattern("\\d+", 0);
    NSTextCheckingResult shared = re.firstMatchInString("x 42");
    ExecutorService executor = Executors.newFixedThreadPool(16);
    try {
      List<Future<?>> results = new ArrayList<>();
      for (int i = 0; i < 64; i++) {
        results.add(executor.submit(() -> {
          assertEquals(List.of("1", "22", "333"), re.matchesInString("1 22 333", 0, null).stream().map(NSTextCheckingResult::text).toList());
          assertEquals("42", shared.text());
        }));
      }
      for (Future<?> result : results) {
        result.get();
      }
    } finally {
      executor.shutdownNow();
    }
  }
}
