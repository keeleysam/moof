package net.keeley.moof.foundation;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import java.io.BufferedReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicReference;
import org.junit.jupiter.api.Test;

/** How deep a predicate can go would depend on the caller's thread if the library only used its stack. The library makes a stack of its own where little is left, so this runs the deepest predicates the parser accepts from a thread with a small one. */
class DeepTest {
  private static final ObjectMapper MAPPER = new ObjectMapper();

  private static List<JsonNode> deepestFixtures() throws Exception {
    List<JsonNode> out = new ArrayList<>();
    for (String file : new String[] {"parse.ndjson", "eval.ndjson"}) {
      try (BufferedReader r = Files.newBufferedReader(Path.of("..", "..", "spec", "foundation", "nspredicate", "fixtures", file), StandardCharsets.UTF_8)) {
        String line;
        while ((line = r.readLine()) != null) {
          JsonNode fx = MAPPER.readTree(line);
          if (fx.get("id").asText().contains(":deepest-")) {
            out.add(fx);
          }
        }
      }
    }
    return out;
  }

  @Test
  void theDeepestPredicatesWorkFromASmallCallerStack() throws Throwable {
    List<JsonNode> fixtures = deepestFixtures();
    assertTrue(fixtures.size() >= 28, "deepest fixtures: " + fixtures.size());
    AtomicReference<Throwable> failure = new AtomicReference<>();
    Runnable run = () -> {
      try {
        for (JsonNode fx : fixtures) {
          String id = fx.get("id").asText();
          String request = fx.get("request").asText();
          String got = fx.get("call").asText().equals("parse") ? Foundation.parsePredicateJson(request) : Foundation.evaluatePredicateJson(request);
          assertEquals(fx.get("response").asText(), got, id);
        }
      } catch (Throwable t) {
        failure.set(t);
      }
    };
    Thread t = new Thread(null, run, "small-stack", 256 << 10);
    t.start();
    t.join();
    if (failure.get() != null) {
      throw failure.get();
    }
  }
}
