package net.keeley.moof.internal;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.io.File;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class NativeTest {
  @Test
  void aPlatformIsNamedAsTheBuildScriptNamesIt() {
    assertEquals("macos-aarch64", Native.platform("Mac OS X", "aarch64"));
    assertEquals("macos-x86_64", Native.platform("Mac OS X", "x86_64"));
    assertEquals("linux-x86_64", Native.platform("Linux", "amd64"));
    assertEquals("linux-aarch64", Native.platform("Linux", "aarch64"));
    assertEquals("windows-x86_64", Native.platform("Windows 11", "amd64"));
    assertEquals("windows-aarch64", Native.platform("Windows Server 2025", "aarch64"));
    assertEquals("freebsd-x86_64", Native.platform("FreeBSD", "amd64"));
  }

  @Test
  void textGoesThereAndBack() {
    String answer = Native.evaluate("{\"format\":\"'h\u00e9 \uD83D\uDE00' == %@\",\"arguments\":[{\"value\":\"h\u00e9 \uD83D\uDE00\"}]}");
    assertTrue(answer.contains("\"result\":true"), answer);
    assertTrue(Native.parse("").contains("request-invalid"));
    assertTrue(Native.call("", "").contains("\"error\""));
  }

  /** Runs this class in a new JVM and gives its output. */
  private static String run(String... options) throws Exception {
    List<String> command = new ArrayList<>(List.of(Path.of(System.getProperty("java.home"), "bin", "java").toString(), "--enable-native-access=ALL-UNNAMED"));
    command.addAll(List.of(options));
    command.addAll(List.of("-cp", System.getProperty("java.class.path"), NativeTest.class.getName()));
    Process process = new ProcessBuilder(command).redirectErrorStream(true).start();
    String output = new String(process.getInputStream().readAllBytes());
    process.waitFor();
    return output;
  }

  public static void main(String[] args) {
    for (int i = 0; i < 2; i++) {
      try {
        System.out.println(Native.releases().startsWith("[") ? "works" : "answers something else");
      } catch (LinkageError e) {
        System.out.println(e.getClass().getSimpleName() + ": " + e.getMessage());
      }
    }
  }

  @Test
  void theLibraryIsLoadedFromTheJarAndNothingStaysBehind(@TempDir Path temporary) throws Exception {
    String output = run("-Djava.io.tmpdir=" + temporary);
    assertTrue(output.startsWith("works"), output);
    try (var left = Files.list(temporary)) {
      // Windows can't delete a library that is loaded, so a later program does it.
      assertEquals(File.separatorChar == '\\' ? 1 : 0, left.filter(p -> p.getFileName().toString().startsWith("moof-java-")).count());
    }
  }

  @Test
  void aPlatformWithoutALibrarySaysHowToGetOne() throws Exception {
    String output = run("-Dos.arch=pdp11");
    assertTrue(output.contains("-pdp11. Build one with tools/build-shared-library.sh bindings/java/native"), output);
  }

  @Test
  void aLibraryOfOnesOwnIsLoaded(@TempDir Path temporary) throws Exception {
    // without a temporary directory, the one in the jar can't be used
    String output = run("-Djava.io.tmpdir=" + temporary.resolve("missing"), "-Dmoof.library=" + Path.of("native").toAbsolutePath().resolve(library()));
    assertTrue(output.contains("works"), output);
  }

  private static Path library() {
    String platform = Native.platform(System.getProperty("os.name"), System.getProperty("os.arch"));
    return Path.of(platform, platform.startsWith("windows") ? "moof_c.dll" : platform.startsWith("macos") ? "libmoof_c.dylib" : "libmoof_c.so");
  }
}
