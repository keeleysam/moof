package net.keeley.moof.installerjs;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Test;

class InstallerJSTest {
  @Test
  void everyVersionOfTheSpec() throws Exception {
    JsonNode cases = new ObjectMapper().readTree(Path.of("..", "..", "spec", "installerjs", "versions.json").toFile());
    assertTrue(cases.size() > 1000, "only " + cases.size());
    List<String> wrong = new ArrayList<>();
    for (JsonNode c : cases) {
      int got = InstallerJS.compareVersions(c.get(0).asText(), c.get(1).asText());
      if (got != c.get(2).asInt()) {
        wrong.add(c + " got " + got);
      }
    }
    assertEquals(List.of(), wrong.subList(0, Math.min(wrong.size(), 5)));
  }

  @Test
  void whatIsNotAVersion() {
    assertThrows(IllegalArgumentException.class, () -> InstallerJS.compareVersions("\uD800", "1"));
    assertThrows(NullPointerException.class, () -> InstallerJS.compareVersions(null, "1"));
  }
}
