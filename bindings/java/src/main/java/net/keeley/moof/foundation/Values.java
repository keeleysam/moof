package net.keeley.moof.foundation;

import com.fasterxml.jackson.core.io.JsonStringEncoder;
import java.math.BigDecimal;
import java.math.BigInteger;
import java.math.MathContext;
import java.math.RoundingMode;
import java.time.DateTimeException;
import java.time.Instant;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.time.OffsetDateTime;
import java.time.ZoneOffset;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Deque;
import java.util.Iterator;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.function.BiConsumer;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Encodes Java values as spec/foundation/wire.md's JSON encoding of a value. Integers are bare JSON numbers, everything else that needs a tag is tagged. */
final class Values {
  private static final int MAX_DEPTH = 1000;
  private static final BigInteger MIN_I64 = BigInteger.valueOf(Long.MIN_VALUE);
  private static final BigInteger MAX_I64 = BigInteger.valueOf(Long.MAX_VALUE);

  private Values() {}

  /** A value that can't be encoded, as told from an exception that the caller's own collection throws while it is read. */
  static final class Unencodable extends IllegalArgumentException {
    private static final long serialVersionUID = 1L;

    Unencodable(String message) {
      super(message);
    }

    /** The keys and indexes that lead to the value that can't be encoded, such as ["a"][0], or "". */
    String path = "";

    /** The same, saying which of the caller's values it is, and where in it. */
    Unencodable at(String where) {
      Unencodable named = new Unencodable("moof: " + where + path + ": " + getMessage().replaceFirst("^moof: ", ""));
      named.initCause(this);
      return named;
    }
  }

  static void encode(StringBuilder b, Object v) {
    try {
      encode(b, v, Values::writeString);
    } catch (Unencodable e) {
      place(e, v);
      throw e;
    }
  }

  private static void place(Unencodable e, Object v) {
    // No path says more of one that is too deep, or holds itself, and looking for it would take long.
    if (!e.getMessage().contains(" nested more than ")) {
      e.path = pathToBad(v);
    }
  }

  /* How much of a path an error shows, as in Go: a value can hold itself, and a key can be of any length. */
  private static final int MAX_STEPS = 7;
  private static final int MAX_TEXT = 200;

  /** A key as a path has it, cut if it is long and quoted as in JSON. */
  static String step(String key) {
    int bytes = 0;
    int end = 0;
    while (end < key.length()) {
      int c = key.codePointAt(end);
      bytes += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
      if (bytes > MAX_TEXT) {
        break;
      }
      end += Character.charCount(c);
    }
    String shown = end < key.length() ? key.substring(0, end) + "..." : key;
    return "[\"" + String.valueOf(JsonStringEncoder.getInstance().quoteAsString(shown)) + "\"]";
  }

  /** The path to the first value that can't be encoded. It is only worked out once encoding has failed. */
  private static String pathToBad(Object value) {
    StringBuilder path = new StringBuilder();
    Object at = value;
    int steps = 0;
    while (at instanceof List<?> || at instanceof Map<?, ?> map && map.keySet().stream().allMatch(String.class::isInstance)) {
      if (steps++ == MAX_STEPS) {
        path.append("...");
        break;
      }
      Object bad = null;
      if (at instanceof List<?> list) {
        int i = 0;
        for (Object item : list) {
          if (!encodable(item)) {
            path.append('[').append(i).append(']');
            bad = item;
            break;
          }
          i++;
        }
        if (i == list.size()) {
          break;
        }
      } else {
        List<String> keys = new ArrayList<>();
        ((Map<?, ?>) at).keySet().forEach(k -> keys.add((String) k));
        keys.sort(Values::compareCodePoints);
        String found = null;
        for (String k : keys) {
          if (!encodable(((Map<?, ?>) at).get(k))) {
            found = k;
            break;
          }
        }
        if (found == null) {
          break;
        }
        path.append(step(found));
        bad = ((Map<?, ?>) at).get(found);
      }
      at = bad;
    }
    return path.toString();
  }

  private static boolean encodable(Object v) {
    try {
      encode(new StringBuilder(), v, Values::writeString);
      return true;
    } catch (Unencodable e) {
      return false;
    }
  }

  /**
  A constant of a node, as a view has it.

  A string with half a surrogate pair is refused here rather than when it is compiled, since it couldn't be read back.
  */
  static void encodeConstant(StringBuilder b, Object v) {
    try {
      encode(b, v, (out, s) -> {
        if (!wholePairs(s)) {
          throw new PredicateFormatException(new PredicateError(ErrorCode.VIEW_INVALID.code(), "a constant has a string with half a surrogate pair", "request", null), List.of());
        }
        Views.writeString(out, s);
      });
    } catch (Unencodable e) {
      place(e, v);
      // the name is only there for something inside of the value
      throw e.path.isEmpty() ? e : e.at("constantValue");
    }
  }

  private static boolean wholePairs(String s) {
    return s.codePoints().noneMatch(c -> c >= 0xd800 && c <= 0xdfff);
  }

  /** A list, a set or a map that is being written: what is left of it, and for a map its values by the keys that are left. */
  private record Open(Iterator<?> left, Map<?, ?> map, String end) {}

  /** It keeps its own stack of what it is inside, so that a deeply nested value needs none of the thread's. */
  private static void encode(StringBuilder b, Object v, BiConsumer<StringBuilder, String> strings) {
    Deque<Open> around = new ArrayDeque<>();
    Object value = v;
    while (true) {
      if (around.size() > MAX_DEPTH) {
        throw new Unencodable("moof: value is nested more than " + MAX_DEPTH + " levels deep");
      }
      boolean opened = false;
      if (value == null) {
        b.append("null");
      } else if (value instanceof Boolean x) {
        b.append(x.booleanValue());
      } else if (value instanceof Integer || value instanceof Long || value instanceof Short || value instanceof Byte) {
        b.append(((Number) value).longValue());
      } else if (value instanceof BigInteger x) {
        if (x.compareTo(MIN_I64) < 0 || x.compareTo(MAX_I64) > 0) {
          throw new Unencodable("moof: integer " + x + " is outside the signed 64-bit range");
        }
        b.append(x.longValue());
      } else if (value instanceof Double x) {
        writeReal(b, x);
      } else if (value instanceof Float x) {
        writeReal(b, x.doubleValue());
      } else if (value instanceof String x) {
        strings.accept(b, x);
      } else if (value instanceof Instant x) {
        b.append("{\"date\":\"");
        writeInstant(b, x, "date");
        b.append("\"}");
      } else if (value instanceof byte[] x) {
        b.append("{\"data\":\"").append(Base64.getEncoder().encodeToString(x)).append("\"}");
      } else if (value instanceof List<?> x) {
        b.append('[');
        around.push(new Open(x.iterator(), null, "]"));
        opened = true;
      } else if (value instanceof Set<?> x) {
        b.append("{\"set\":[");
        around.push(new Open(x.iterator(), null, "]}"));
        opened = true;
      } else if (value instanceof Map<?, ?> x) {
        // Keys sort by their UTF-8 bytes, which is the order of their code points. The wrapper means a key named like a tag is just a key.
        List<String> keys = new ArrayList<>(x.size());
        for (Object k : x.keySet()) {
          if (!(k instanceof String s)) {
            throw new Unencodable("moof: dictionary keys must be strings, got " + (k == null ? "null" : k.getClass().getName()));
          }
          keys.add(s);
        }
        keys.sort(Values::compareCodePoints);
        b.append("{\"dictionary\":{");
        around.push(new Open(keys.iterator(), x, "}}"));
        opened = true;
      } else {
        throw new Unencodable("moof: cannot encode a value of type " + value.getClass().getName());
      }
      // the next value is the next item of the innermost list, set or map that has one, and those that have none are closed
      while (!around.isEmpty() && !around.peek().left().hasNext()) {
        b.append(around.pop().end());
        opened = false;
      }
      Open top = around.peek();
      if (top == null) {
        return;
      }
      if (!opened) {
        b.append(',');
      }
      value = top.left().next();
      if (top.map() != null) {
        strings.accept(b, (String) value);
        b.append(':');
        value = top.map().get(value);
      }
    }
  }

  private static int compareCodePoints(String a, String b) {
    int i = 0;
    int j = 0;
    while (i < a.length() && j < b.length()) {
      int x = a.codePointAt(i);
      int y = b.codePointAt(j);
      if (x != y) {
        return Integer.compare(x, y);
      }
      i += Character.charCount(x);
      j += Character.charCount(y);
    }
    return Integer.compare(a.length() - i, b.length() - j);
  }

  static void writeString(StringBuilder b, String s) {
    if (!wholePairs(s)) {
      throw new Unencodable("moof: string is not valid UTF-16 (lone surrogate)");
    }
    b.append('"');
    JsonStringEncoder.getInstance().quoteAsString(s, b);
    b.append('"');
  }

  private static final Pattern RFC3339 = Pattern.compile("(\\d{4})-(\\d\\d)-(\\d\\d)[Tt](\\d\\d):(\\d\\d):(\\d\\d)(?:\\.(\\d{1,9}))?(?:[Zz]|([+-])(\\d\\d):(\\d\\d))");

  /** A date as the library writes it: in UTC, with a Z, and without zeros at the end of the fraction (spec/foundation/wire.md, "Values"). Text that isn't a date comes back as it is. */
  static String normalDate(String text) {
    Matcher m = RFC3339.matcher(text);
    if (!m.matches()) {
      return text;
    }
    int month = Integer.parseInt(m.group(2));
    int day = Integer.parseInt(m.group(3));
    int hour = Integer.parseInt(m.group(4));
    int minute = Integer.parseInt(m.group(5));
    int second = Integer.parseInt(m.group(6));
    if (month < 1 || month > 12 || day < 1 || day > 31 || hour > 23 || minute > 59 || second > 60) {
      return text;
    }
    int offset = m.group(8) == null ? 0 : (Integer.parseInt(m.group(9)) * 3600 + Integer.parseInt(m.group(10)) * 60) * (m.group(8).equals("-") ? -1 : 1);
    long days = LocalDate.of(Integer.parseInt(m.group(1)), month, 1).toEpochDay() + day - 1;
    LocalDateTime t = LocalDateTime.ofEpochSecond(days * 86_400 + hour * 3600 + minute * 60 + second - offset, 0, ZoneOffset.UTC);
    if (t.getYear() < 0 || t.getYear() > 9999) {
      return text;
    }
    String fraction = m.group(7) == null ? "" : m.group(7).replaceFirst("0+$", "");
    return String.format(Locale.ROOT, "%04d-%02d-%02dT%02d:%02d:%02d%s%sZ", t.getYear(), t.getMonthValue(), t.getDayOfMonth(), t.getHour(), t.getMinute(), t.getSecond(), fraction.isEmpty() ? "" : ".", fraction);
  }

  /** Writes RFC 3339 in UTC with only the fractional digits needed. The wire format covers years 0000 to 9999. */
  static void writeInstant(StringBuilder b, Instant t, String what) {
    OffsetDateTime d;
    try {
      d = t.atOffset(ZoneOffset.UTC);
    } catch (DateTimeException e) {
      // The very ends of Instant's range have no date and time at all.
      throw new Unencodable("moof: " + what + " " + t + " is outside years 0000-9999");
    }
    int y = d.getYear();
    if (y < 0 || y > 9999) {
      throw new Unencodable("moof: " + what + " year " + y + " is outside 0000-9999");
    }
    pad(b, y, 4);
    b.append('-');
    pad(b, d.getMonthValue(), 2);
    b.append('-');
    pad(b, d.getDayOfMonth(), 2);
    b.append('T');
    pad(b, d.getHour(), 2);
    b.append(':');
    pad(b, d.getMinute(), 2);
    b.append(':');
    pad(b, d.getSecond(), 2);
    int nanos = d.getNano();
    if (nanos != 0) {
      String frac = String.format(Locale.ROOT, "%09d", nanos);
      int end = frac.length();
      while (frac.charAt(end - 1) == '0') {
        end--;
      }
      b.append('.').append(frac, 0, end);
    }
    b.append('Z');
  }

  private static void pad(StringBuilder b, int n, int width) {
    String s = Integer.toString(n);
    for (int i = s.length(); i < width; i++) {
      b.append('0');
    }
    b.append(s);
  }

  private static void writeReal(StringBuilder b, double f) {
    b.append("{\"real\":\"").append(realText(f)).append("\"}");
  }

  /** The text of a real the way Go's encoding/json writes a float64, which is what the wire format specifies, plus the names for NaN and the infinities. */
  static String realText(double f) {
    if (Double.isNaN(f)) {
      return "NaN";
    }
    if (Double.isInfinite(f)) {
      return f > 0 ? "+Inf" : "-Inf";
    }
    boolean negative = Double.doubleToRawLongBits(f) < 0;
    double abs = Math.abs(f);
    if (abs == 0) {
      return negative ? "-0" : "0";
    }
    // Shortest decimal digits that read back as the same double, and the exponent of the first digit. Java 17's Double.toString is not always the shortest, so this works from the exact value.
    String digits = null;
    int exp = 0;
    BigDecimal exact = new BigDecimal(abs);
    exact:
    for (int p = 1; p <= 17; p++) {
      for (RoundingMode mode : new RoundingMode[] {RoundingMode.HALF_EVEN, RoundingMode.FLOOR, RoundingMode.CEILING}) {
        BigDecimal r = exact.round(new MathContext(p, mode));
        if (r.doubleValue() == abs) {
          String u = r.unscaledValue().toString();
          exp = r.precision() - r.scale() - 1;
          int end = u.length();
          while (end > 1 && u.charAt(end - 1) == '0') {
            end--;
          }
          digits = u.substring(0, end);
          break exact;
        }
      }
    }
    StringBuilder out = new StringBuilder();
    if (negative) {
      out.append('-');
    }
    if (abs < 1e-6 || abs >= 1e21) {
      out.append(digits.charAt(0));
      if (digits.length() > 1) {
        out.append('.').append(digits, 1, digits.length());
      }
      out.append('e').append(exp < 0 ? '-' : '+');
      int e = Math.abs(exp);
      // Two digits at least for a positive exponent; a negative one is cleaned of its leading zero (e-09 becomes e-9), as encoding/json does.
      if (e < 10 && exp > 0) {
        out.append('0');
      }
      out.append(e);
    } else if (exp >= 0) {
      if (digits.length() <= exp + 1) {
        out.append(digits);
        for (int i = digits.length(); i < exp + 1; i++) {
          out.append('0');
        }
      } else {
        out.append(digits, 0, exp + 1).append('.').append(digits, exp + 1, digits.length());
      }
    } else {
      out.append("0.");
      for (int i = 0; i < -exp - 1; i++) {
        out.append('0');
      }
      out.append(digits);
    }
    return out.toString();
  }
}
