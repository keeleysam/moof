package net.keeley.moof.foundation;

import com.fasterxml.jackson.core.JsonFactory;
import com.fasterxml.jackson.core.StreamReadConstraints;
import com.fasterxml.jackson.databind.DeserializationFeature;
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import java.io.IOException;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.function.BiConsumer;
import java.util.function.BiFunction;
import java.util.function.Consumer;
import net.keeley.moof.internal.Native;

/** The requests and responses of the calls on compiled predicates, as spec/foundation/wire.md has them under "Calls on compiled predicates". */
final class Calls {
  /** A batch is sent in chunks that each end at this many bytes of items or this many items, whichever comes first. */
  private static final int CHUNK_BYTES = 1 << 20;

  private static final int CHUNK_ITEMS = 4096;
  private static final String REMEMBER = ",\"remember\":true";

  // A response holds a caller's own strings and keys, which can be longer than Jackson allows unless told otherwise.
  static final ObjectMapper MAPPER = new ObjectMapper(JsonFactory.builder()
      .streamReadConstraints(StreamReadConstraints.builder().maxStringLength(Integer.MAX_VALUE).maxNameLength(Integer.MAX_VALUE).build())
      .build())
      .enable(DeserializationFeature.FAIL_ON_TRAILING_TOKENS);

  private Calls() {}

  static JsonNode read(String text) {
    try {
      return MAPPER.readTree(text);
    } catch (IOException e) {
      throw new LibraryException("moof: unreadable response: " + e.getMessage(), e);
    }
  }

  static PredicateError readError(JsonNode n) {
    if (n == null || n.isNull()) {
      return null;
    }
    return new PredicateError(
        n.path("code").asText(),
        n.path("message").asText(),
        n.has("phase") ? n.get("phase").asText() : null,
        n.has("position") ? n.get("position").asInt() : null);
  }

  static List<Warning> readWarnings(JsonNode response) {
    return readWarnings(response, "warnings");
  }

  static List<Warning> readWarnings(JsonNode response, String member) {
    List<Warning> warnings = new ArrayList<>();
    for (JsonNode w : response.path(member)) {
      warnings.add(new Warning(w.path("code").asText(), w.path("message").asText()));
    }
    return List.copyOf(warnings);
  }

  static PredicateResult readResult(JsonNode response) {
    return new PredicateResult(response.path("result").asBoolean(false), readError(response.get("error")), readWarnings(response), response.path("release").asText(""));
  }

  static boolean hasCode(JsonNode response, ErrorCode code) {
    return code.code().equals(response.path("error").path("code").asText());
  }

  /** The exception for a response that has an error. */
  static FoundationException failure(PredicateError error, List<Warning> warnings) {
    return "evaluate".equals(error.phase()) ? new PredicateEvaluationException(error, warnings) : new PredicateFormatException(error, warnings);
  }

  /** For the tests: is given the op and the request of each call, where parse_json and evaluate_json are the calls of those names. */
  static volatile BiConsumer<String, String> tap;

  /** Makes a call and gives its answer. A bug in the library that stops it is a LibraryException. */
  static String send(String op, String request) {
    BiConsumer<String, String> tap = Calls.tap;
    if (tap != null) {
      tap.accept(op, request);
    }
    return answered(switch (op) {
      case "parse_json" -> Native.parse(request);
      case "evaluate_json" -> Native.evaluate(request);
      default -> Native.call(op, request);
    });
  }

  static String answered(String answer) {
    if (answer == null) {
      throw new LibraryException("moof: a bug in the library stopped the call");
    }
    return answer;
  }

  /** One call of the library. A bug inside it is an LibraryException, except inside a batch, where it is left as that item's result. */
  static JsonNode call(String op, String request) {
    JsonNode response = read(send(op, request));
    if (hasCode(response, ErrorCode.INTERNAL_ERROR)) {
      throw new LibraryException("moof: " + response.path("error").path("message").asText());
    }
    return response;
  }

  /** Makes one of the calls that answer with a predicate. */
  static NSPredicate.State predicate(String op, String request) {
    JsonNode response = call(op, request);
    if (response.has("error")) {
      throw failure(readError(response.get("error")), readWarnings(response));
    }
    try {
      return NSPredicate.State.of(response.path("compiled").asText(), response, readWarnings(response), true);
    } catch (IllegalArgumentException e) {
      throw new LibraryException("moof: unreadable response: " + e.getMessage(), e);
    }
  }

  // Requests

  /** Writes {"format":...,"arguments":[...] without the closing brace. Null arguments are left out. */
  static void writeFormat(StringBuilder b, String format, List<?> arguments) {
    b.append("{\"format\":");
    Values.writeString(b, format);
    if (arguments != null) {
      b.append(",\"arguments\":[");
      int i = 0;
      for (Object a : arguments) {
        if (i > 0) {
          b.append(',');
        }
        try {
          if (a instanceof KeyPath k) {
            b.append("{\"keypath\":");
            Values.writeString(b, k.path());
          } else {
            b.append("{\"value\":");
            Values.encode(b, a);
          }
        } catch (Values.Unencodable e) {
          throw e.at("arguments[" + i + "]");
        }
        b.append('}');
        i++;
      }
      b.append(']');
    }
  }

  static void writeObject(StringBuilder b, Object object) {
    if (object != null) {
      b.append(",\"object\":");
      try {
        Values.encode(b, object);
      } catch (Values.Unencodable e) {
        // the name is only there for something inside of the object
        throw e.path.isEmpty() ? e : e.at("object");
      }
    }
  }

  static void writeVariables(StringBuilder b, Map<String, ?> variables) {
    for (String name : variables.keySet()) {
      if (name == null) {
        throw new IllegalArgumentException("moof: a variable name is null");
      }
    }
    b.append(",\"variables\":{");
    // Sorted by key so the request is deterministic.
    boolean first = true;
    for (Map.Entry<String, ?> e : new TreeMap<String, Object>(variables).entrySet()) {
      if (!first) {
        b.append(',');
      }
      first = false;
      try {
        Values.writeString(b, e.getKey());
        b.append(':');
        Values.encode(b, e.getValue());
      } catch (Values.Unencodable unencodable) {
        throw unencodable.at("variables" + Values.step(e.getKey()));
      }
    }
    b.append('}');
  }

  static void writeRelease(StringBuilder b, String release) {
    if (release != null && !release.isEmpty()) {
      b.append(",\"release\":");
      Values.writeString(b, release);
    }
  }

  /** The time is always sent, the current one if the caller gave none, so that it is the same for all the calls of a batch. */
  static void writeNow(StringBuilder b, Instant now) {
    b.append(",\"now\":\"");
    Values.writeInstant(b, now != null ? now : Instant.now(), "now");
    b.append('"');
  }

  /** The members that every evaluation has. The clock is read here, once for all the requests of one call. */
  private static void writeInputs(StringBuilder b, EvalOptions options) {
    if (options.variables != null) {
      writeVariables(b, options.variables);
    }
    writeNow(b, options.now);
  }

  private static String byId(NSPredicate.State p) {
    return "{\"id\":\"" + p.id() + "\"}";
  }

  // Evaluation

  /** Asks by id first, and once more with the encoding if the library has forgotten the predicate or never had it. */
  static JsonNode evaluateRequest(String op, NSPredicate.State p, String members) {
    if (!p.direct()) {
      JsonNode response = call(op, "{\"compiled\":" + byId(p) + members + "}");
      if (!hasCode(response, ErrorCode.COMPILED_NOT_CACHED)) {
        return response;
      }
    }
    return call(op, "{\"compiled\":" + p.encoding() + members + (p.direct() ? "" : REMEMBER) + "}");
  }

  /** The member of a request with the seed of random() and randomn:, or nothing if the caller gave none, where the library makes one itself. In a batch each item's seed is the call's plus its place, so a part of one is sent that of its first item. */
  static String seed(Long given, int before) {
    return given == null ? "" : ",\"random\":\"" + Long.toUnsignedString(given + before) + "\"";
  }

  static PredicateResult evaluate(NSPredicate predicate, Object object, EvalOptions options) {
    NSPredicate.State p = predicate.checked();
    if (p.error() != null) {
      return refused(p);
    }
    StringBuilder members = new StringBuilder();
    writeObject(members, object);
    writeInputs(members, options);
    return readResult(evaluateRequest("evaluate", p, members + seed(options.random, 0)));
  }

  /** The result of a predicate that decoding refused. */
  private static PredicateResult refused(NSPredicate.State p) {
    return new PredicateResult(false, p.error(), p.warnings(), "");
  }

  private static JsonNode results(JsonNode response) {
    JsonNode results = response.get("results");
    if (results == null) {
      throw failure(readError(response.get("error")), readWarnings(response));
    }
    return results;
  }

  static List<PredicateResult> evaluateMany(NSPredicate predicate, List<?> objects, EvalOptions options) {
    NSPredicate.State p = predicate.decoded();
    StringBuilder inputs = new StringBuilder();
    writeInputs(inputs, options);
    List<PredicateResult> out = new ArrayList<>();
    BiFunction<Integer, String, JsonNode> send = (first, items) -> results(evaluateRequest("evaluate_many", p, ",\"objects\":[" + items + "]" + inputs + seed(options.random, first)));
    Batch batch = new Batch(send, r -> out.add(readResult(r)));
    int i = 0;
    for (Object object : objects) {
      StringBuilder item = new StringBuilder();
      try {
        Values.encode(item, object);
      } catch (Values.Unencodable e) {
        throw e.at("objects[" + i + "]");
      }
      batch.add(item.toString());
      i++;
    }
    batch.end();
    return List.copyOf(out);
  }

  static List<PredicateResult> evaluateAll(List<? extends NSPredicate> predicates, Object object, EvalOptions options) {
    // The list is read once, so that it can't differ between the two rounds.
    List<NSPredicate> list = new ArrayList<>(predicates);
    for (int i = 0; i < list.size(); i++) {
      if (list.get(i) == null) {
        throw new IllegalArgumentException("moof: predicates[" + i + "] is null");
      }
    }
    StringBuilder shared = new StringBuilder();
    writeObject(shared, object);
    writeInputs(shared, options);
    PredicateResult[] out = new PredicateResult[list.size()];
    NSPredicate.State[] states = new NSPredicate.State[list.size()];
    // the places of the predicates that have no result yet
    Set<Integer> pending = new HashSet<>();
    for (int i = 0; i < out.length; i++) {
      states[i] = list.get(i).checked();
      if (states[i].error() != null) {
        out[i] = refused(states[i]);
      } else {
        pending.add(i);
      }
    }
    // The second round has the encodings of the predicates that the first didn't find by their ids. In both, what has no predicate to send is null, so that each keeps its place, which its random numbers depend on.
    for (boolean byId : new boolean[] {true, false}) {
      Set<Integer> missed = new HashSet<>();
      Set<Integer> wanted = pending;
      String tail = shared + (byId ? "" : REMEMBER);
      BiFunction<Integer, String, JsonNode> send = (first, items) -> results(call("evaluate_all", "{\"compiled\":[" + items + "]" + tail + seed(options.random, first) + "}"));
      int[] next = {0};
      Batch batch = new Batch(send, r -> {
        int i = next[0]++;
        if (!wanted.contains(i)) {
          return;
        }
        if (hasCode(r, ErrorCode.COMPILED_NOT_CACHED)) {
          missed.add(i);
        } else {
          out[i] = readResult(r);
        }
      });
      for (int i = 0; i < list.size(); i++) {
        if (!wanted.contains(i)) {
          batch.add("null");
        } else {
          batch.add(byId && !states[i].direct() ? byId(states[i]) : states[i].encoding());
        }
      }
      batch.end();
      pending = missed;
      if (missed.isEmpty()) {
        break;
      }
    }
    return List.copyOf(Arrays.asList(out));
  }

  /** The bytes of s as UTF-8, for a string without lone surrogates, which is all that Values writes and the library sends. */
  static long utf8Length(CharSequence s) {
    long n = 0;
    for (int i = 0; i < s.length(); i++) {
      char c = s.charAt(i);
      n += c < 0x80 ? 1 : c < 0x800 || Character.isSurrogate(c) ? 2 : 3;
    }
    return n;
  }

  /** Sends the items of a batch in chunks, and gives their results to put in order. */
  private static final class Batch {
    /** Makes one call with items joined by commas, of which the first is the item at this place, and gives its results. */
    private final BiFunction<Integer, String, JsonNode> send;
    /** Takes the response for the next item. */
    private final Consumer<JsonNode> put;

    private final List<String> items = new ArrayList<>();
    private long bytes;
    /** How many items the chunks before the one being filled had. */
    private int before;
    private boolean sent;

    Batch(BiFunction<Integer, String, JsonNode> send, Consumer<JsonNode> put) {
      this.send = send;
      this.put = put;
    }

    void add(String item) {
      long n = utf8Length(item) + 1;
      if (!items.isEmpty() && bytes + n > CHUNK_BYTES) {
        finish();
      }
      items.add(item);
      bytes += n;
      if (items.size() == CHUNK_ITEMS || bytes >= CHUNK_BYTES) {
        finish();
      }
    }

    /** Sends the last chunk. If there were no items at all it still makes a call, which reads what they would share. */
    void end() {
      finish();
      if (!sent) {
        send.apply(0, "");
      }
    }

    /** Sends the chunk being filled. */
    private void finish() {
      if (!items.isEmpty()) {
        sent = true;
        sendItems(items, before);
        before += items.size();
        items.clear();
        bytes = 0;
      }
    }

    private void sendItems(List<String> chunk, int first) {
      JsonNode results = send.apply(first, String.join(",", chunk));
      if (results.size() != chunk.size()) {
        throw new LibraryException("moof: unreadable response: " + results.size() + " results for " + chunk.size() + " items");
      }
      results.forEach(put);
    }
  }
}
