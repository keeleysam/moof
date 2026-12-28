package net.keeley.moof.foundation;

import com.fasterxml.jackson.databind.JsonNode;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import net.keeley.moof.internal.Native;

/** What the library has besides Apple's classes: evaluating a format once, checking one, the releases it can behave as, and the calls that take and give JSON. A predicate to use more than once is an {@link NSPredicate}. */
public final class Foundation {
  private Foundation() {}

  /** Takes a request as spec/foundation/wire.md describes it and returns the response text. The request is passed through untouched. */
  public static String parsePredicateJson(String request) {
    return Calls.send("parse_json", Objects.requireNonNull(request, "request"));
  }

  /** Like {@link #parsePredicateJson} for evaluation. A request without {@code now} takes the time of the call, and one without {@code random} a new seed. */
  public static String evaluatePredicateJson(String request) {
    return Calls.send("evaluate_json", Objects.requireNonNull(request, "request"));
  }

  /** The raw layer of compiled predicates: makes the call op names with a request as spec/foundation/wire.md describes it ("Calls on compiled predicates") and returns the response text. */
  public static String callJson(String op, String request) {
    return Calls.answered(Native.call(Objects.requireNonNull(op, "op"), Objects.requireNonNull(request, "request")));
  }

  /** Returns the releases response text. */
  public static String releasesJson() {
    return Calls.answered(Native.releases());
  }

  static String buildRequest(String format, PredicateOptions opts, boolean evaluate) {
    StringBuilder b = new StringBuilder();
    Calls.writeFormat(b, format, opts.arguments);
    if (evaluate) {
      Calls.writeObject(b, opts.object);
      if (opts.variables != null) {
        Calls.writeVariables(b, opts.variables);
      }
      Calls.writeRelease(b, opts.release);
      Calls.writeNow(b, opts.now);
      b.append(Calls.seed(opts.random, 0));
    }
    b.append('}');
    return b.toString();
  }

  /** Parses and evaluates a predicate format. A predicate that is wrong comes back as {@link PredicateResult#error()}; an exception is for what the library can't answer, such as a value Java can't encode (IllegalArgumentException) or a bug in the library (LibraryException). */
  public static PredicateResult evaluatePredicate(String format, PredicateOptions opts) {
    return Calls.readResult(Calls.read(evaluatePredicateJson(buildRequest(format, opts, true))));
  }

  /** Checks that a format parses, with {@link PredicateOptions#arguments} for its placeholders. The other options are ignored. */
  public static PredicateParseResult parsePredicate(String format, PredicateOptions opts) {
    JsonNode resp = Calls.read(parsePredicateJson(buildRequest(format, opts, false)));
    PredicateError err = Calls.readError(resp.get("error"));
    return new PredicateParseResult(err == null, err, Calls.readWarnings(resp));
  }

  /** Lists the recorded releases, oldest first. */
  public static List<Release> releases() {
    JsonNode resp = Calls.read(releasesJson());
    List<Release> out = new ArrayList<>();
    for (JsonNode r : resp) {
      out.add(new Release(
          r.path("name").asText(),
          r.path("macos").asText(),
          r.path("build").asText(),
          r.path("channel").asText(),
          r.path("sdk").asText(),
          r.path("deployment_target").asText(),
          r.path("arch").asText(),
          r.path("default").asBoolean(false)));
    }
    return List.copyOf(out);
  }
}
