package net.keeley.moof.foundation;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.stream.Stream;
import org.junit.jupiter.api.Test;

class FixturesTest {
  private static final ObjectMapper MAPPER = new ObjectMapper();

  @Test
  void everyFixtureLineMatchesExactly() throws Exception {
    Path dir = Path.of("..", "..", "spec", "foundation", "nspredicate", "fixtures");
    List<Path> files = new ArrayList<>();
    try (Stream<Path> s = Files.list(dir)) {
      s.filter(p -> p.getFileName().toString().endsWith(".ndjson")).sorted().forEach(files::add);
    }
    assertFalse(files.isEmpty(), "no fixture files");
    long start = System.nanoTime();
    List<String> lines = new ArrayList<>();
    for (Path file : files) {
      try (Stream<String> s = Files.lines(file, StandardCharsets.UTF_8)) {
        s.filter(line -> !line.isEmpty()).forEach(lines::add);
      }
    }
    Set<String> calls = ConcurrentHashMap.newKeySet();
    // No line depends on those before it, so they run on several threads at once.
    int threads = Math.min(Runtime.getRuntime().availableProcessors(), 8);
    ExecutorService executor = Executors.newFixedThreadPool(threads);
    try {
      List<Future<?>> results = new ArrayList<>();
      for (String line : lines) {
        results.add(executor.submit(() -> {
          calls.add(check(line));
          return null;
        }));
      }
      for (Future<?> f : results) {
        f.get();
      }
    } finally {
      executor.shutdownNow();
    }
    assertTrue(lines.size() > 23000, "only " + lines.size() + " fixtures");
    assertEquals(Set.of("parse", "evaluate", "call", "releases"), calls);
    System.out.printf("FIXTURES: %d fixtures in %.1f s%n", lines.size(), (System.nanoTime() - start) / 1e9);
  }

  /** Runs one line and returns the name of its call. */
  private static String check(String line) throws Exception {
    // Only the two strings are pulled out; the request is never re-serialized.
    JsonNode fx = MAPPER.readTree(line);
    String id = fx.get("id").asText();
    String request = fx.get("request").asText();
    String want = fx.get("response").asText();
    String got;
    String name = fx.get("call").asText();
    switch (name) {
      case "parse" -> got = Foundation.parsePredicateJson(request);
      case "evaluate" -> got = Foundation.evaluatePredicateJson(request);
      case "call" -> {
        // the request of this call names the op, and holds its request as text
        JsonNode call = MAPPER.readTree(request);
        got = Foundation.callJson(call.get("op").asText(), call.get("request").asText());
      }
      case "releases" -> got = Foundation.releasesJson();
      default -> throw new AssertionError(id + ": unknown call");
    }
    assertEquals(want, got, id);
    return name;
  }
}
