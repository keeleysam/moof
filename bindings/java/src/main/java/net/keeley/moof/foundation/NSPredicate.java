package net.keeley.moof.foundation;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.node.NullNode;
import java.io.IOException;
import java.math.BigInteger;
import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.StandardCharsets;
import java.time.Instant;
import java.time.format.DateTimeParseException;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Collections;
import java.util.Deque;
import java.util.IdentityHashMap;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.concurrent.locks.ReentrantLock;
import java.util.function.Consumer;
import java.util.stream.Collectors;
import java.util.regex.Pattern;

/**
A parsed predicate and the macOS release it behaves as. {@link #predicateWithFormat} makes one, to be kept and evaluated many times, which is faster than parsing the format each time.

<pre>{@code
NSPredicate adults = NSPredicate.predicateWithFormat("%K >= %@", List.of(new KeyPath("age"), 18));
boolean ok = adults.evaluateWithObject(Map.of("age", 30));
byte[] stored = adults.toBytes(); // later: NSPredicate.fromBytes(stored)
}</pre>

A predicate that compares two expressions is an {@link NSComparisonPredicate}, and AND, OR or NOT is an {@link NSCompoundPredicate}, so their parts can be read, and both can be built from parts. TRUEPREDICATE and FALSEPREDICATE are of this class itself.

It never changes and is safe for concurrent use. One built from parts is compiled by the first method that needs that, and the first that reads the parts of one from a format calls the library for them.

{@code equals} and {@code hashCode} are strict. Two predicates from a format are equal if the release, the format and arguments, and the type of each constant are the same. Two built from parts are equal if their parts are, and the release that each was asked for. One of each is never equal. Neither method compiles anything, and neither throws: a part that can't be read, which one from changed bytes has, is only equal to itself. {@link #sameTree} and {@link #isEqual} are looser.

One made by {@link #fromBytes} is checked by the first call that evaluates it or makes another predicate of it. If it isn't one that the library could have written, that call and every later one fail with the same error. Until then its methods answer from what the encoding says of itself, and {@link #warnings} is empty.
*/
public sealed class NSPredicate extends ViewNode permits NSComparisonPredicate, NSCompoundPredicate {
  /** The version of the encoding's layout that this library writes, and the latest it reads. */
  private static final int ENCODING_VERSION = 1;

  /** The longest encoding that the library remembers, in bytes. A longer one is sent each time. */
  private static final int REMEMBERED_BYTES = 1 << 20;

  private static final Pattern KEY = Pattern.compile("[0-9a-f]{64}");

  private static final Pattern FOUR_DIGIT_YEAR = Pattern.compile("[0-9]{4}-");

  /** What a predicate holds. It is replaced as a whole when one from bytes has been decoded, and never changed. */
  record State(String encoding, boolean direct, String release, List<Warning> warnings, String format, JsonNode arguments, List<Warning> canonicalWarnings, String key, String treeKey,
      String appleKey, List<String> appleNumbers, String id, String kind, boolean checked, PredicateError error) {
    /** Reads the fields that the methods need from an encoding, or from a response that has one. Throws IllegalArgumentException if one is missing. */
    static State of(String encoding, JsonNode from, List<Warning> warnings, boolean checked) {
      JsonNode derived = from.path("derived");
      JsonNode canonical = derived.path("canonical");
      String release = string(from.path("release"), "release");
      String format = string(canonical.path("format"), "canonical format");
      JsonNode arguments = canonical.path("arguments");
      if (!arguments.isArray()) {
        throw new IllegalArgumentException("it has no canonical arguments");
      }
      // Read once now, so that canonicalFormat() can't fail.
      readArguments(arguments);
      String kind = string(derived.path("kind"), "kind");
      if (!KINDS.contains(kind)) {
        throw new IllegalArgumentException("it has no kind");
      }
      return new State(encoding, Calls.utf8Length(encoding) > REMEMBERED_BYTES, release, warnings, format, arguments, Calls.readWarnings(canonical), key(derived, "key"),
          key(derived, "tree_key"), key(derived, "apple_key"), numbers(derived.path("apple_numbers")), key(derived, "id"), kind, checked, null);
    }

    /** What a predicate that was built from parts holds when it can't be compiled, which is only why. */
    static State refused(PredicateError error, List<Warning> warnings) {
      return new State(null, false, null, warnings, null, null, null, null, null, null, null, null, null, true, error);
    }

    private static String string(JsonNode n, String what) {
      if (!n.isTextual() || n.asText().isEmpty()) {
        throw new IllegalArgumentException("it has no " + what);
      }
      return n.asText();
    }

    private static String key(JsonNode derived, String name) {
      String key = derived.path(name).asText("");
      if (!KEY.matcher(key).matches()) {
        throw new IllegalArgumentException("it has no " + name);
      }
      return key;
    }

    /** The numbers that equal keys don't tell apart, with null for one that is equal to all of them. */
    private static List<String> numbers(JsonNode numbers) {
      List<String> out = new ArrayList<>();
      numbers.forEach(n -> out.add(n.isNull() ? null : n.asText()));
      return out;
    }

    /** Whether the two are equal by isEqual:. A real past 2^53 is equal to several integers that aren't equal to each other. */
    boolean isEqual(State other) {
      if (!appleKey.equals(other.appleKey)) {
        return false;
      }
      for (int i = 0; i < Math.min(appleNumbers.size(), other.appleNumbers.size()); i++) {
        String a = appleNumbers.get(i);
        String b = other.appleNumbers.get(i);
        if (a != null && b != null && !a.equals(b)) {
          return false;
        }
      }
      return true;
    }

    State failed(PredicateError error, List<Warning> warnings) {
      return new State(encoding, direct, release, warnings, format, arguments, canonicalWarnings, key, treeKey, appleKey, appleNumbers, id, kind, true, error);
    }
  }

  /**
  A format and its arguments, as {@link #canonicalFormat} gives them.

  Each argument is a {@link KeyPath} for %K, or a value: null, {@link Boolean}, {@link String}, {@link Long}, {@link Double}, {@link Instant}, {@code byte[]}, or a {@link List}, {@link Set} or {@link Map} of values.

  @param format the canonical format
  @param arguments what fills its placeholders, in order; the list and the collections in it can't be changed
  */
  public record CanonicalFormat(String format, List<Object> arguments) {
    /** Data, at any depth, is equal to data with the same bytes. */
    @Override
    public boolean equals(Object other) {
      return other instanceof CanonicalFormat c && Objects.equals(format, c.format) && Objects.equals(comparable(arguments), comparable(c.arguments));
    }

    @Override
    public int hashCode() {
      return Objects.hash(format, comparable(arguments));
    }

    /** The value with a ByteBuffer for each byte array, which compares by content. */
    private static Object comparable(Object value) {
      if (value instanceof byte[] data) {
        return ByteBuffer.wrap(data);
      }
      if (value instanceof List<?> list) {
        return list.stream().map(CanonicalFormat::comparable).toList();
      }
      if (value instanceof Set<?> set) {
        return set.stream().map(CanonicalFormat::comparable).collect(Collectors.toSet());
      }
      if (value instanceof Map<?, ?> map) {
        Map<Object, Object> out = new LinkedHashMap<>();
        map.forEach((k, v) -> out.put(k, comparable(v)));
        return out;
      }
      return value;
    }
  }

  private static final Set<String> KINDS = Set.of("comparison", "compound", "constant");

  private final ReentrantLock decoding = new ReentrantLock();

  /** Null until a predicate built from parts is compiled. */
  private volatile State state;
  /** The fields of its view, which one from a format or from bytes has once they are asked for. */
  private volatile Object[] fields;

  /** The release that a predicate without a format was asked for, or "" for none, which is compared along with its parts. Null for one from a format. */
  private final String builtFor;

  /** What the library said of the text of what this was read from as a part, or the text-differs of what this was made from. It is set before anything else has the predicate. */
  List<Warning> textWarnings = List.of();

  NSPredicate(State state, String builtFor) {
    this.state = state;
    this.builtFor = builtFor;
  }

  NSPredicate(Object[] fields, String release) {
    this.fields = fields;
    this.builtFor = release == null ? "" : release;
  }

  /** The class that a predicate from the library is of. */
  static NSPredicate of(State state) {
    return of(state, builtFor(state.encoding()));
  }

  private static NSPredicate of(State state, String builtFor) {
    return switch (state.kind()) {
      case "comparison" -> new NSComparisonPredicate(state, builtFor);
      case "compound" -> new NSCompoundPredicate(state, builtFor);
      default -> new NSPredicate(state, builtFor);
    };
  }

  /**
  What an encoding that the library wrote says of the release it was asked for, if it has no source, and otherwise null.

  It reads only what is before the nodes. Within a string the quotes are escaped, so that is where this is.
  */
  private static String builtFor(String encoding) {
    int nodes = encoding.indexOf(",\"nodes\":");
    return builtFor(Calls.read(nodes < 0 ? encoding : encoding.substring(0, nodes) + "}"));
  }

  private static String builtFor(JsonNode encoding) {
    JsonNode source = encoding.get("source");
    return source != null && source.isNull() ? encoding.path("requested").asText("") : null;
  }

  /** {@code predicateWithFormat:} without arguments. See {@link #predicateWithFormat(String, List, String)}. */
  public static NSPredicate predicateWithFormat(String format) {
    return predicateWithFormat(format, null, null);
  }

  /** {@code predicateWithFormat:argumentArray:} for the default release, which is the latest stable one. See {@link #predicateWithFormat(String, List, String)}. */
  public static NSPredicate predicateWithFormat(String format, List<?> argumentArray) {
    return predicateWithFormat(format, argumentArray, null);
  }

  /**
  {@code predicateWithFormat:argumentArray:} for a macOS release.

  @param argumentArray the values for %K (use {@link KeyPath}), %@ and the other placeholders, in order; null is none
  @param release the macOS release to behave as, by name, build or version; null or empty means the default
  @throws PredicateFormatException if the format is wrong, or the release doesn't parse it or isn't one
  */
  public static NSPredicate predicateWithFormat(String format, List<?> argumentArray, String release) {
    return compile("compile", format, argumentArray, release);
  }

  /** {@link #predicateWithFormat(String, List)} for what {@link #canonicalFormat} gave. */
  public static NSPredicate fromCanonical(String format, List<?> argumentArray) {
    return fromCanonical(format, argumentArray, null);
  }

  /** {@link #predicateWithFormat(String, List, String)} for what {@link #canonicalFormat} gave. With the same release it gives the same tree. */
  public static NSPredicate fromCanonical(String format, List<?> argumentArray, String release) {
    return compile("compile_canonical", format, argumentArray, release);
  }

  private static NSPredicate compile(String op, String format, List<?> argumentArray, String release) {
    StringBuilder b = new StringBuilder();
    Calls.writeFormat(b, Objects.requireNonNull(format, "format"), argumentArray);
    Calls.writeRelease(b, release);
    return of(Calls.predicate(op, b.append('}').toString()));
  }

  /** {@code predicateWithValue:}: a predicate that answers {@code value} for every object. */
  public static NSPredicate predicateWithValue(boolean value) {
    return predicateWithValue(value, null);
  }

  /** {@link #predicateWithValue(boolean)} for a macOS release, by name, build or version; null or empty means the default. */
  public static NSPredicate predicateWithValue(boolean value, String release) {
    return predicateWithFormat(value ? "TRUEPREDICATE" : "FALSEPREDICATE", null, release);
  }

  /** {@code evaluateWithObject:}. See {@link #evaluateWithObject(Object, Map)}. */
  public boolean evaluateWithObject(Object object) {
    return evaluateWithObject(object, EvalOptions.NONE);
  }

  /**
  {@code evaluateWithObject:substitutionVariables:}: whether the predicate is true of the object. {@link #evaluateDetailed} also gives the warnings.

  @param substitutionVariables the values of $name; null is none
  @throws PredicateEvaluationException where NSPredicate would raise an exception
  @throws PredicateFormatException if a predicate from {@link #fromBytes} turns out to be wrong, or the request can't be read, such as an object nested too deeply
  @throws IllegalArgumentException if the object or a variable can't be encoded
  */
  public boolean evaluateWithObject(Object object, Map<String, ?> substitutionVariables) {
    EvalOptions options = substitutionVariables == null ? EvalOptions.NONE : EvalOptions.builder().variables(substitutionVariables).build();
    return evaluateWithObject(object, options);
  }

  /** {@link #evaluateWithObject(Object, Map)} with the time and the seed as well. */
  public boolean evaluateWithObject(Object object, EvalOptions options) {
    PredicateResult r = evaluateDetailed(object, options);
    if (r.error() != null) {
      throw Calls.failure(r.error(), r.warnings());
    }
    return r.value();
  }

  /**
  {@code predicateWithSubstitutionVariables:}: the predicate with the values in the places of their $variables. The variables that aren't given stay.

  @throws PredicateFormatException if a value can't take the place of its variable
  */
  public NSPredicate predicateWithSubstitutionVariables(Map<String, ?> substitutionVariables) {
    StringBuilder b = new StringBuilder();
    Calls.writeVariables(b, Objects.requireNonNull(substitutionVariables, "substitutionVariables"));
    return derive("with_substitution_variables", b.toString());
  }

  /** {@link #evaluateDetailed(Object, EvalOptions)} without variables, with {@code now()} as the time of the call. */
  public PredicateResult evaluateDetailed(Object object) {
    return evaluateDetailed(object, EvalOptions.NONE);
  }

  /** {@link #evaluateWithObject(Object, EvalOptions)} with the warnings, and with an error returned in {@link PredicateResult#error()} rather than thrown, whether of evaluating or of a predicate from {@link #fromBytes} that turns out to be wrong. */
  public PredicateResult evaluateDetailed(Object object, EvalOptions options) {
    return Calls.evaluate(this, object, Objects.requireNonNull(options, "options"));
  }

  /** {@link #evaluateMany(List, EvalOptions)} without variables, with {@code now()} as the time of the call. */
  public List<PredicateResult> evaluateMany(List<?> objects) {
    return evaluateMany(objects, EvalOptions.NONE);
  }

  /**
  Evaluates the predicate for each object, as {@link #evaluateDetailed} does but in fewer calls of the library, and gives the results in the same order. It is what {@code -[NSArray filteredArrayUsingPredicate:]} asks of each object.

  What is wrong with one object is its own result's error.

  @throws FoundationException if the predicate or the variables are wrong, so that there are no results
  @throws IllegalArgumentException if an object can't be encoded, naming its index
  */
  public List<PredicateResult> evaluateMany(List<?> objects, EvalOptions options) {
    return Calls.evaluateMany(this, Objects.requireNonNull(objects, "objects"), Objects.requireNonNull(options, "options"));
  }

  /** {@link #evaluateAll(List, Object, EvalOptions)} without variables, with {@code now()} as the time of the call. */
  public static List<PredicateResult> evaluateAll(List<? extends NSPredicate> predicates, Object object) {
    return evaluateAll(predicates, object, EvalOptions.NONE);
  }

  /**
  Evaluates each predicate for one object, as {@link #evaluateDetailed} does but in fewer calls of the library, and gives the results in the same order.

  What is wrong with one predicate is its own result's error.

  @throws FoundationException if the object or the variables are wrong, so that there are no results
  */
  public static List<PredicateResult> evaluateAll(List<? extends NSPredicate> predicates, Object object, EvalOptions options) {
    return Calls.evaluateAll(Objects.requireNonNull(predicates, "predicates"), object, Objects.requireNonNull(options, "options"));
  }

  /**
  The predicate as another macOS release reads it.

  @param release a name, build or version; null or empty means the default
  @throws PredicateFormatException if the release doesn't parse it
  */
  public NSPredicate withRelease(String release) {
    StringBuilder b = new StringBuilder();
    Calls.writeRelease(b, release);
    return derive("with_release", b.toString());
  }

  private NSPredicate derive(String op, String members) {
    NSPredicate made = of(Calls.predicate(op, "{\"compiled\":" + decoded().encoding() + members + "}"));
    made.textWarnings = differences();
    return made;
  }

  /**
  Reads what {@link #toBytes} gave, here or in another language. This only checks its version, and that it is JSON with the fields that the methods need: the first call that evaluates the predicate or makes another of it checks the rest, and can throw {@link PredicateFormatException}.

  @param bytes the encoding
  @throws PredicateFormatException with the code {@link ErrorCode#COMPILED_TOO_NEW} if its layout is of a later version than this library reads
  @throws IllegalArgumentException if it isn't an encoded predicate
  */
  public static NSPredicate fromBytes(byte[] bytes) {
    try {
      String text = StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString();
      JsonNode encoding = Calls.MAPPER.readTree(text);
      JsonNode version = encoding.path("version");
      if (!version.isIntegralNumber() || version.bigIntegerValue().signum() < 1) {
        throw new IllegalArgumentException("it has no version");
      }
      // Before anything else, since a later version can have other fields.
      if (version.bigIntegerValue().compareTo(BigInteger.valueOf(ENCODING_VERSION)) > 0) {
        String message = "this compiled predicate was made by a newer version of this library: its encoding version is " + version.asText() + ", and this library reads up to " + ENCODING_VERSION;
        throw new PredicateFormatException(new PredicateError(ErrorCode.COMPILED_TOO_NEW.code(), message, "request", null), List.of());
      }
      return of(State.of(text, encoding, List.of(), false), builtFor(encoding));
    } catch (CharacterCodingException e) {
      throw new IllegalArgumentException("moof: not an encoded predicate: it is not valid UTF-8", e);
    } catch (IOException | IllegalArgumentException e) {
      throw new IllegalArgumentException("moof: not an encoded predicate: " + e.getMessage(), e);
    }
  }

  /** The state after decoding or compiling, as {@link #checked} gives it, or its error thrown. */
  State decoded() {
    State s = checked();
    if (s.error() != null) {
      throw Calls.failure(s.error(), s.warnings());
    }
    return s;
  }

  /**
  The state after decoding, which one from bytes has done on its first use, or after compiling, which one built from parts has. If the predicate was refused, the state has the error, which is remembered as well as a success. A failure of the library itself isn't remembered, but thrown.

  The lock is held during the call, so that a predicate shared by many threads is decoded or compiled once.
  */
  State checked() {
    State s = state;
    if (s == null || !s.checked()) {
      decoding.lock();
      try {
        s = state;
        if (s == null) {
          s = compile();
          state = s;
        } else if (!s.checked()) {
          s = decode(s);
          state = s;
        }
      } finally {
        decoding.unlock();
      }
    }
    return s;
  }

  private State compile() {
    try {
      StringBuilder b = new StringBuilder("{\"view\":").append(Views.text(this));
      Calls.writeRelease(b, builtFor);
      return Calls.predicate("compile_view", b.append('}').toString());
    } catch (PredicateFormatException e) {
      return State.refused(e.error(), e.warnings());
    } catch (PredicateEvaluationException e) {
      return State.refused(e.error(), e.warnings());
    }
  }

  private State decode(State s) {
    try {
      State decoded = Calls.predicate("decode", "{\"compiled\":" + s.encoding() + "}");
      // The class was chosen by what the bytes say of themselves.
      if (!decoded.kind().equals(s.kind())) {
        String message = "not an encoding that this library writes: it says that its predicate is a " + s.kind() + ", and it is a " + decoded.kind();
        return s.failed(new PredicateError(ErrorCode.COMPILED_INVALID.code(), message, "request", null), List.of());
      }
      return decoded;
    } catch (PredicateFormatException e) {
      return s.failed(e.error(), e.warnings());
    } catch (PredicateEvaluationException e) {
      return s.failed(e.error(), e.warnings());
    }
  }

  /** The state for a method that answers from the encoding, which one built from parts has to be compiled for first. */
  private State compiled() {
    State s = state;
    if (s == null) {
      s = checked();
    }
    if (s.encoding() == null) {
      throw Calls.failure(s.error(), s.warnings());
    }
    return s;
  }

  @Override
  ViewKinds kind() {
    return ViewKinds.CONSTANT;
  }

  @Override
  Object[] fields() {
    Object[] f = fields;
    if (f == null) {
      decoding.lock();
      try {
        f = fields;
        if (f == null) {
          State s = decoded();
          JsonNode response = Calls.evaluateRequest("view", s, "");
          if (response.has("error")) {
            throw Calls.failure(Calls.readError(response.get("error")), Calls.readWarnings(response));
          }
          List<Warning> warned = new ArrayList<>(Calls.readWarnings(response, "text_warnings"));
          warned.addAll(textWarnings);
          ViewNode root = Views.read(response.path("view"), s.release(), List.copyOf(warned));
          if (root.kind() != kind()) {
            throw new LibraryException("moof: unreadable view: it is of another kind of predicate");
          }
          f = root.fields();
          fields = f;
        }
      } finally {
        decoding.unlock();
      }
    }
    return f;
  }

  /** The release that the expressions are handed out for: that of a predicate from a format, or the one that was asked for, or "". */
  String releaseOfParts() {
    return builtFor != null ? builtFor : compiled().release();
  }

  /** The full name of the macOS release this behaves as, such as {@code 27.2.1-26B131}. Where another was asked for, {@link #warnings} says so. */
  public String release() {
    return compiled().release();
  }

  /** The notes about how the predicate was made. Each evaluation reports them too. */
  public List<Warning> warnings() {
    return compiled().warnings();
  }

  /**
  {@code predicateFormat}, the text that NSPredicate has for this on its release. It can't always be parsed back, which {@link #canonicalFormat} can.

  @throws FoundationException for a predicate built from parts that NSPredicate can't have, such as one with an operator number that isn't Apple's
  */
  public String predicateFormat() {
    return appleText().path("format").asText();
  }

  /**
  The notes about {@link #predicateFormat}: text-unconfirmed where no recording shows that NSPredicate has that text, and text-differs where it is known to have another one. Most predicates have none.

  A part of a predicate has the text-differs of the whole one too, and one made from others has theirs.

  @throws FoundationException where {@link #predicateFormat} does
  */
  public List<Warning> predicateFormatWarnings() {
    List<Warning> warnings = new ArrayList<>(Calls.readWarnings(appleText()));
    for (Warning w : differences()) {
      if (!warnings.contains(w)) {
        warnings.add(w);
      }
    }
    return List.copyOf(warnings);
  }

  /**
  The text-differs of what a predicate that isn't from a format was made from. A view doesn't show what differs, so the library can't say it of the whole.

  Each node keeps what was said of what it was read from, and a predicate from a format is asked for what is said of it.
  */
  List<Warning> differences() {
    return builtFor == null ? List.of() : differencesOf(this);
  }

  /** The same for a predicate or an expression. */
  static List<Warning> differencesOf(Object root) {
    Set<Warning> found = new LinkedHashSet<>();
    Set<Object> seen = Collections.newSetFromMap(new IdentityHashMap<>());
    Deque<Object> left = new ArrayDeque<>(List.of(root));
    while (!left.isEmpty()) {
      Object next = left.pop();
      if (!seen.add(next)) {
        continue;
      }
      List<Warning> warned = List.of();
      if (next instanceof List<?> list) {
        list.forEach(left::push);
      } else if (next instanceof NSExpression e) {
        warned = e.textWarnings;
        pushAll(left, e.fields());
      } else if (next instanceof NSPredicate p) {
        warned = p.textWarnings;
        if (p != root && p.builtFor == null) {
          warned = Calls.readWarnings(p.appleText());
        } else {
          pushAll(left, p.fields());
        }
      }
      warned.stream().filter(w -> w.code().equals("text-differs")).forEach(found::add);
    }
    return List.copyOf(found);
  }

  private static void pushAll(Deque<Object> left, Object[] fields) {
    for (Object field : fields) {
      if (field != null) {
        left.push(field);
      }
    }
  }

  /** The response of predicate_format: for the compiled predicate, or for the view of one built from parts that can't be compiled. */
  private JsonNode appleText() {
    State s = checked();
    JsonNode response;
    if (s.error() == null) {
      response = Calls.evaluateRequest("predicate_format", s, "");
    } else if (s.encoding() == null) {
      StringBuilder b = new StringBuilder("{\"view\":").append(Views.text(this));
      Calls.writeRelease(b, builtFor);
      response = Calls.call("predicate_format", b.append('}').toString());
    } else {
      throw Calls.failure(s.error(), s.warnings());
    }
    if (response.has("error")) {
      throw Calls.failure(Calls.readError(response.get("error")), Calls.readWarnings(response));
    }
    return response;
  }

  /**
  A format and its arguments that {@link #fromCanonical} makes the same tree of, for the same release. It isn't the text of {@code predicateFormat}. The same tree always has the same canonical format.
  */
  public CanonicalFormat canonicalFormat() {
    State s = compiled();
    return new CanonicalFormat(s.format(), readArguments(s.arguments()));
  }

  /** The notes about {@link #canonicalFormat}, such as that no format says just what an AND of nothing is. Most predicates have none. */
  public List<Warning> canonicalWarnings() {
    return compiled().canonicalWarnings();
  }

  /** A hash that is the same for predicates that are equal, in every process and in every language of the library. */
  public long hash() {
    if (builtFor != null && readable()) {
      return Views.hash(this);
    }
    // one from bytes whose parts can't be read is hashed by what it says of itself
    State s = state;
    return s == null || s.key() == null ? 0 : Long.parseUnsignedLong(s.key().substring(0, 16), 16);
  }

  /** Whether the parts can be read, which those of one from bytes that were changed can't. */
  boolean readable() {
    try {
      fields();
      return true;
    } catch (RuntimeException e) {
      return false;
    }
  }

  /** Whether the two have the same tree, whatever their releases and the formats they were compiled from. */
  public boolean sameTree(NSPredicate other) {
    return compiled().treeKey().equals(other.compiled().treeKey());
  }

  /** {@code isEqual:}, which compares the trees and takes 1, 1.0 and true for the same. */
  public boolean isEqual(NSPredicate other) {
    return compiled().isEqual(other.compiled());
  }

  /** The encoding, which is JSON text in UTF-8 that every language of the library reads. It has the release in it, so a stored predicate goes on answering as it did. */
  public byte[] toBytes() {
    return compiled().encoding().getBytes(StandardCharsets.UTF_8);
  }

  @Override
  public boolean equals(Object other) {
    if (this == other) {
      return true;
    }
    if (!(other instanceof NSPredicate p) || !Objects.equals(builtFor, p.builtFor)) {
      return false;
    }
    if (builtFor != null) {
      boolean mine = readable();
      boolean theirs = p.readable();
      if (mine || theirs) {
        return mine && theirs && Views.same(this, p);
      }
      // two from bytes whose parts can't be read are the same if their bytes have the same key
    }
    return state != null && p.state != null && state.key() != null && state.key().equals(p.state.key());
  }

  @Override
  public int hashCode() {
    return Long.hashCode(hash());
  }

  /** {@code description}, which is {@link #predicateFormat}. One that has none says why, so that this never throws. {@link #canonicalFormat} is the text that can always be parsed back. */
  @Override
  public String toString() {
    try {
      return predicateFormat();
    } catch (RuntimeException e) {
      return getClass().getSimpleName() + "[" + e.getMessage() + "]";
    }
  }

  private static List<Object> readArguments(JsonNode arguments) {
    List<Object> out = new ArrayList<>();
    for (JsonNode a : arguments) {
      JsonNode path = a.get("keypath");
      JsonNode value = a.get("value");
      if (path == null && value == null) {
        throw new IllegalArgumentException("an argument can't be read");
      }
      out.add(path != null ? new KeyPath(path.asText()) : readValue(value));
    }
    return Collections.unmodifiableList(out);
  }

  /** The Java value of spec/foundation/wire.md's JSON encoding of a value. It keeps its own stack, so that a deeply nested value needs none of the thread's. */
  static Object readValue(JsonNode wire) {
    Object[] out = new Object[1];
    Deque<Map.Entry<JsonNode, Consumer<Object>>> left = new ArrayDeque<>();
    left.push(Map.entry(wire, v -> out[0] = v));
    while (!left.isEmpty()) {
      Map.Entry<JsonNode, Consumer<Object>> next = left.pop();
      next.getValue().accept(readOne(next.getKey(), left));
    }
    return out[0];
  }

  /** One value. The items of a list or a dictionary are left to be read, each with where it goes. */
  private static Object readOne(JsonNode wire, Deque<Map.Entry<JsonNode, Consumer<Object>>> left) {
    if (wire.isNull()) {
      return null;
    }
    if (wire.isBoolean()) {
      return wire.asBoolean();
    }
    if (wire.isTextual()) {
      return wire.asText();
    }
    if (wire.isIntegralNumber() && wire.canConvertToLong()) {
      return wire.asLong();
    }
    if (wire.isArray()) {
      List<Object> list = new ArrayList<>(Collections.nCopies(wire.size(), null));
      for (int i = 0; i < wire.size(); i++) {
        int at = i;
        left.push(Map.entry(wire.get(i), v -> list.set(at, v)));
      }
      return Collections.unmodifiableList(list);
    }
    if (wire.isObject() && wire.size() == 1) {
      Map.Entry<String, JsonNode> tagged = wire.properties().iterator().next();
      JsonNode content = tagged.getValue();
      switch (tagged.getKey()) {
        case "real":
          return switch (content.asText()) {
            case "+Inf" -> Double.POSITIVE_INFINITY;
            case "-Inf" -> Double.NEGATIVE_INFINITY;
            default -> Double.valueOf(content.asText());
          };
        case "date":
          return readDate(content.asText());
        case "data":
          return Base64.getDecoder().decode(content.asText());
        case "set":
          // an item has to be read whole before it goes into a set, so the set is filled after them: what is left goes from the last to the first
          Set<Object> set = new LinkedHashSet<>();
          List<Object> items = new ArrayList<>(Collections.nCopies(content.size(), null));
          left.push(Map.entry(NullNode.getInstance(), v -> set.addAll(items)));
          for (int i = 0; i < content.size(); i++) {
            int at = i;
            left.push(Map.entry(content.get(i), v -> items.set(at, v)));
          }
          return Collections.unmodifiableSet(set);
        case "dictionary":
          Map<String, Object> map = new LinkedHashMap<>();
          // the keys go in now, which keeps their order
          content.properties().forEach(e -> {
            map.put(e.getKey(), null);
            left.push(Map.entry(e.getValue(), v -> map.put(e.getKey(), v)));
          });
          return Collections.unmodifiableMap(map);
        default:
      }
    }
    throw new IllegalArgumentException("an argument can't be read");
  }

  /** A date of the wire format, whose years are 0000 to 9999. */
  private static Instant readDate(String text) {
    try {
      if (FOUR_DIGIT_YEAR.matcher(text).lookingAt()) {
        return Instant.parse(Values.normalDate(text));
      }
    } catch (DateTimeParseException e) {
      // said below
    }
    String message = "a date can't be read, as the years of one are 0000 to 9999: " + text.substring(0, Math.min(text.length(), 64));
    throw new PredicateFormatException(new PredicateError(ErrorCode.VIEW_INVALID.code(), message, "request", null), List.of());
  }
}
