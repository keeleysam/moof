package net.keeley.moof.installerjs;

import com.fasterxml.jackson.core.JsonProcessingException;
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.Objects;
import net.keeley.moof.foundation.Foundation;
import net.keeley.moof.foundation.LibraryException;

/** system.compareVersions of Installer JS, the JavaScript in a distribution package of macOS. */
public final class InstallerJS {
  private static final ObjectMapper MAPPER = new ObjectMapper();

  private InstallerJS() {}

  /**
  Compares two version strings as system.compareVersions does: -1 if a comes before b, 0 if they are the same and 1 if a comes after b. The rules are not those of NSNumericSearch.

  @throws IllegalArgumentException for a string with half of a surrogate pair
  @throws LibraryException when the library itself fails
  */
  public static int compareVersions(String a, String b) {
    for (String version : new String[] {Objects.requireNonNull(a, "a"), Objects.requireNonNull(b, "b")}) {
      if (!StandardCharsets.UTF_8.newEncoder().canEncode(version)) {
        throw new IllegalArgumentException("moof: a version is not valid UTF-16 (lone surrogate)");
      }
    }
    JsonNode response;
    try {
      response = MAPPER.readTree(Foundation.callJson("installerjs_compare_versions", MAPPER.writeValueAsString(Map.of("a", a, "b", b))));
    } catch (JsonProcessingException e) {
      throw new LibraryException("moof: " + e.getMessage(), e);
    }
    if (!response.has("result")) {
      throw new LibraryException("moof: " + response.path("error").path("message").asText("a response without a result"));
    }
    return response.get("result").asInt();
  }
}
