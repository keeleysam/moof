package net.keeley.moof.internal;

import static java.lang.foreign.ValueLayout.ADDRESS;
import static java.lang.foreign.ValueLayout.JAVA_BYTE;
import static java.lang.foreign.ValueLayout.JAVA_LONG;

import java.io.IOException;
import java.io.InputStream;
import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemoryLayout;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.invoke.MethodHandle;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Duration;
import java.time.Instant;
import java.util.Locale;

/**
The Rust library, called through its C functions (rust/ffi-c). It isn't part of the API: everything here can change.

The jar has the library for each platform in it. The one for this machine is written to a temporary directory and loaded from there when the first call is made, unless the system property {@code moof.library} names a file to load instead.

Each call runs on the caller's thread, or on a stack that the library makes for it where the thread has little left, so the deepest predicate works from any thread. Any number of calls run at once.
*/
public final class Native {
  private static final String PREFIX = "moof-java-";

  private Native() {}

  /** The functions, which are looked up when the first call is made. If that fails, each later call fails as well. */
  private static final class Functions {
    static final MethodHandle PARSE;
    static final MethodHandle EVALUATE;
    static final MethodHandle CALL;
    static final MethodHandle RELEASES;
    static final MethodHandle FREE;

    static {
      SymbolLookup library = load();
      PARSE = find(library, "moof_parse_json", FunctionDescriptor.of(ADDRESS, ADDRESS, JAVA_LONG, ADDRESS));
      EVALUATE = find(library, "moof_evaluate_json", FunctionDescriptor.of(ADDRESS, ADDRESS, JAVA_LONG, ADDRESS));
      CALL = find(library, "moof_call_json", FunctionDescriptor.of(ADDRESS, ADDRESS, JAVA_LONG, ADDRESS, JAVA_LONG, ADDRESS));
      RELEASES = find(library, "moof_releases_json", FunctionDescriptor.of(ADDRESS, ADDRESS));
      FREE = find(library, "moof_free", FunctionDescriptor.ofVoid(ADDRESS, JAVA_LONG));
    }

    private static MethodHandle find(SymbolLookup library, String name, FunctionDescriptor type) {
      return Linker.nativeLinker().downcallHandle(library.findOrThrow(name), type);
    }
  }

  /** The directory of this platform's library in the jar, such as linux-x86_64. */
  static String platform(String os, String arch) {
    String system = os.toLowerCase(Locale.ROOT);
    String name = system.startsWith("mac") ? "macos" : system.startsWith("windows") ? "windows" : system.replace(' ', '-');
    String machine = arch.toLowerCase(Locale.ROOT);
    return name + "-" + switch (machine) {
      case "amd64", "x64" -> "x86_64";
      case "arm64" -> "aarch64";
      default -> machine;
    };
  }

  private static SymbolLookup load() {
    String own = System.getProperty("moof.library");
    if (own != null) {
      return SymbolLookup.libraryLookup(Path.of(own).toAbsolutePath(), Arena.global());
    }
    String platform = platform(System.getProperty("os.name"), System.getProperty("os.arch"));
    boolean windows = platform.startsWith("windows");
    String file = windows ? "moof_c.dll" : platform.startsWith("macos") ? "libmoof_c.dylib" : "libmoof_c.so";
    try (InputStream in = Native.class.getResourceAsStream("/net/keeley/moof/native/" + platform + "/" + file)) {
      if (in == null) {
        throw new UnsatisfiedLinkError("moof: the jar has no library for " + platform + ". Build one with tools/build-shared-library.sh bindings/java/native, and name it with -Dmoof.library=FILE");
      }
      if (windows) {
        sweep();
      }
      // The directory is new and only for this user, so nobody else can put a file there.
      Path directory = Files.createTempDirectory(PREFIX);
      Path library = directory.resolve(file);
      try {
        Files.copy(in, library);
        return SymbolLookup.libraryLookup(library, Arena.global());
      } finally {
        // A library that is loaded doesn't need its file, except on Windows, which keeps it from being deleted. There a later program sweeps it up.
        if (!windows) {
          Files.deleteIfExists(library);
          Files.deleteIfExists(directory);
        }
      }
    } catch (IOException | IllegalArgumentException e) {
      UnsatisfiedLinkError error = new UnsatisfiedLinkError("moof: loading the library for " + platform + ": " + e.getMessage());
      error.initCause(e);
      throw error;
    }
  }

  /** Deletes what programs that have ended left in the temporary directory. One that is still in use can't be deleted, and one from the last day may be about to be used. */
  private static void sweep() {
    Instant old = Instant.now().minus(Duration.ofDays(1));
    try (DirectoryStream<Path> left = Files.newDirectoryStream(Path.of(System.getProperty("java.io.tmpdir")), PREFIX + "*")) {
      for (Path directory : left) {
        try {
          if (Files.getLastModifiedTime(directory).toInstant().isBefore(old)) {
            Files.deleteIfExists(directory.resolve("moof_c.dll"));
            Files.deleteIfExists(directory);
          }
        } catch (IOException e) {
          // in use, or somebody else's
        }
      }
    } catch (IOException e) {
      // it is only about tidiness
    }
  }

  /** A call of the library, with the texts already in native memory. */
  private interface Call {
    MemorySegment make(MemorySegment length) throws Throwable;
  }

  private static MemorySegment text(Arena arena, byte[] utf8) {
    return utf8.length == 0 ? MemorySegment.NULL : arena.allocateFrom(JAVA_BYTE, utf8);
  }

  /** Gives the answer of a call, or null if the library has a bug and stopped. */
  private static String answer(Arena arena, Call call) {
    try {
      MemorySegment length = arena.allocate((MemoryLayout) JAVA_LONG);
      MemorySegment answer = call.make(length);
      if (answer.equals(MemorySegment.NULL)) {
        return null;
      }
      long n = length.get(JAVA_LONG, 0);
      try {
        return new String(answer.reinterpret(n).toArray(JAVA_BYTE), StandardCharsets.UTF_8);
      } finally {
        Functions.FREE.invokeExact(answer, n);
      }
    } catch (RuntimeException | Error e) {
      throw e;
    } catch (Throwable e) {
      throw new IllegalStateException(e);
    }
  }

  private static byte[] utf8(String text) {
    return text.getBytes(StandardCharsets.UTF_8);
  }

  /** The call {@code op} of spec/foundation/wire.md. Null is a bug in the library, as for the others. */
  public static String call(String op, String request) {
    byte[] name = utf8(op);
    byte[] text = utf8(request);
    try (Arena arena = Arena.ofConfined()) {
      return answer(arena, length -> (MemorySegment) Functions.CALL.invokeExact(text(arena, name), (long) name.length, text(arena, text), (long) text.length, length));
    }
  }

  /** Parses a predicate. */
  public static String parse(String request) {
    byte[] text = utf8(request);
    try (Arena arena = Arena.ofConfined()) {
      return answer(arena, length -> (MemorySegment) Functions.PARSE.invokeExact(text(arena, text), (long) text.length, length));
    }
  }

  /** Parses and evaluates a predicate. */
  public static String evaluate(String request) {
    byte[] text = utf8(request);
    try (Arena arena = Arena.ofConfined()) {
      return answer(arena, length -> (MemorySegment) Functions.EVALUATE.invokeExact(text(arena, text), (long) text.length, length));
    }
  }

  /** The recorded releases. */
  public static String releases() {
    try (Arena arena = Arena.ofConfined()) {
      return answer(arena, length -> (MemorySegment) Functions.RELEASES.invokeExact(length));
    }
  }
}
