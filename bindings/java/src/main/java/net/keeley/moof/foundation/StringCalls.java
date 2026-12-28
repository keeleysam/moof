package net.keeley.moof.foundation;

import com.fasterxml.jackson.core.io.JsonStringEncoder;
import com.fasterxml.jackson.databind.JsonNode;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;

/** The calls of spec/foundation/wire.md, "Regular expressions and strings". */
final class StringCalls {
  private StringCalls() {}

  // Half of a surrogate pair is written as an escape, which these calls read, unlike those of predicates.
  private static void writeString(StringBuilder b, String s) {
    b.append('"');
    int done = 0;
    for (int i = 0; i < s.length(); i++) {
      char c = s.charAt(i);
      if (!Character.isSurrogate(c)) {
        continue;
      }
      if (Character.isHighSurrogate(c) && i + 1 < s.length() && Character.isLowSurrogate(s.charAt(i + 1))) {
        i++;
        continue;
      }
      b.append(JsonStringEncoder.getInstance().quoteAsString(s.substring(done, i))).append("\\u").append(Integer.toHexString(c));
      done = i + 1;
    }
    b.append(JsonStringEncoder.getInstance().quoteAsString(s.substring(done))).append('"');
  }

  private static StringBuilder member(StringBuilder b, String name, String value) {
    b.append(",\"").append(name).append("\":");
    writeString(b, Objects.requireNonNull(value, name));
    return b;
  }

  private static void writeRange(StringBuilder b, NSRange range) {
    if (range != null) {
      b.append(",\"range\":[").append(range.location()).append(',').append(range.length()).append(']');
    }
  }

  private static JsonNode call(String op, StringBuilder request) {
    JsonNode response = Calls.call(op, request.append('}').toString());
    JsonNode error = response.get("error");
    if (error != null) {
      Map<String, String> values = new LinkedHashMap<>();
      error.path("values").fields().forEachRemaining(e -> values.put(e.getKey(), e.getValue().asText()));
      throw new StringException(error.path("code").asText(), error.path("message").asText(), error.path("phase").asText(), values);
    }
    return response;
  }

  /*
  {"pattern":...,"options":... without the closing brace.

  Options are an NSUInteger, so here and below a negative long is written as the unsigned number with its bits, and the library says which of them it doesn't know.
  */
  private static StringBuilder pattern(String pattern, long options) {
    StringBuilder b = new StringBuilder("{\"pattern\":");
    writeString(b, pattern);
    return b.append(",\"options\":").append(Long.toUnsignedString(options));
  }

  static NSRegularExpression info(String pattern, long options) {
    JsonNode response = call("regex_info", pattern(Objects.requireNonNull(pattern, "pattern"), options));
    Map<String, Integer> names = new LinkedHashMap<>();
    response.path("names").fields().forEachRemaining(e -> names.put(e.getKey(), e.getValue().asInt()));
    return new NSRegularExpression(pattern, options, response.path("groups").asInt(), Collections.unmodifiableMap(names));
  }

  private static StringBuilder search(NSRegularExpression re, String string, long options, NSRange range) {
    StringBuilder b = member(pattern(Objects.requireNonNull(re, "re").pattern, re.options), "string", string).append(",\"matchingOptions\":").append(Long.toUnsignedString(options));
    writeRange(b, range);
    return b;
  }

  static List<NSTextCheckingResult> matches(NSRegularExpression re, String string, long options, NSRange range, int limit) {
    StringBuilder b = search(re, string, options, range);
    if (limit > 0) {
      b.append(",\"limit\":").append(limit);
    }
    JsonNode matches = call("regex_matches", b).path("matches");
    List<NSTextCheckingResult> results = new ArrayList<>(matches.size());
    for (JsonNode match : matches) {
      int[] ranges = new int[match.size()];
      for (int i = 0; i < ranges.length; i++) {
        ranges[i] = match.get(i).asInt();
      }
      results.add(new NSTextCheckingResult(ranges, re.names, string));
    }
    return Collections.unmodifiableList(results);
  }

  static int count(NSRegularExpression re, String string, long options, NSRange range) {
    return call("regex_count", search(re, string, options, range)).path("count").asInt();
  }

  static String replace(NSRegularExpression re, String string, long options, NSRange range, String template) {
    return call("regex_replace", member(search(re, string, options, range), "template", template)).path("string").asText();
  }

  static String replacement(NSRegularExpression re, NSTextCheckingResult result, String string, int offset, String template) {
    StringBuilder b = member(pattern(Objects.requireNonNull(re, "re").pattern, re.options), "string", string);
    b.append(",\"match\":").append(Arrays.toString(Objects.requireNonNull(result, "result").ranges)).append(",\"offset\":").append(offset);
    return call("regex_replacement", member(b, "template", template)).path("string").asText();
  }

  static String escape(String string, boolean template) {
    StringBuilder b = new StringBuilder("{\"string\":");
    writeString(b, Objects.requireNonNull(string, "string"));
    b.append(",\"template\":").append(template);
    return call("regex_escape", b).path("string").asText();
  }

  static NSComparisonResult compare(String a, String b, long options, NSRange range) {
    StringBuilder request = new StringBuilder("{\"a\":");
    writeString(request, Objects.requireNonNull(a, "a"));
    member(request, "b", b).append(",\"options\":").append(Long.toUnsignedString(options));
    writeRange(request, range);
    int result = call("string_compare", request).path("result").asInt();
    return result < 0 ? NSComparisonResult.NSOrderedAscending : result > 0 ? NSComparisonResult.NSOrderedDescending : NSComparisonResult.NSOrderedSame;
  }
}
