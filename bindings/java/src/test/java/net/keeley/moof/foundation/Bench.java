package net.keeley.moof.foundation;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.atomic.AtomicLong;

/** The Java half of tools/bench/run.sh, which takes the path of cases.json. It is no test: nothing runs it but that script. */
public final class Bench {
  private static final int WARM_UPS = 2;
  private static final int RUNS = 4;
  private static final long RUN_NANOS = 80_000_000;
  private static final int THREADS = 8;
  private static final int BATCH = 100;

  private record Case(String name, Runnable oneShot, Runnable compiled, Runnable many, double[] best) {}

  private Bench() {}

  private static void check(boolean ok) {
    if (!ok) {
      throw new IllegalStateException("wrong answer");
    }
  }

  // The time one call of f takes in microseconds, over one run.
  private static double microseconds(Runnable f) {
    long start = System.nanoTime();
    long calls = 0;
    long elapsed;
    do {
      for (int i = 0; i < 16; i++) {
        f.run();
      }
      calls += 16;
      elapsed = System.nanoTime() - start;
    } while (elapsed < RUN_NANOS);
    return elapsed / 1e3 / calls;
  }

  // The calls of f that THREADS threads make together in a second, over one run.
  private static double throughput(Runnable f) throws InterruptedException {
    AtomicLong calls = new AtomicLong();
    AtomicLong failures = new AtomicLong();
    List<Thread> threads = new ArrayList<>();
    long start = System.nanoTime();
    for (int t = 0; t < THREADS; t++) {
      Thread thread =
          new Thread(
              () -> {
                while (System.nanoTime() - start < RUN_NANOS) {
                  for (int i = 0; i < 16; i++) {
                    f.run();
                  }
                  calls.addAndGet(16);
                }
              });
      thread.setUncaughtExceptionHandler((failed, e) -> failures.incrementAndGet());
      threads.add(thread);
      thread.start();
    }
    for (Thread thread : threads) {
      thread.join();
    }
    check(failures.get() == 0);
    return calls.get() * 1e9 / (System.nanoTime() - start);
  }

  public static void main(String[] args) throws IOException, InterruptedException {
    ObjectMapper mapper = new ObjectMapper();
    List<Case> cases = new ArrayList<>();
    for (JsonNode c : mapper.readTree(new File(args[0]))) {
      String format = c.get("format").asText();
      Object object = mapper.treeToValue(c.get("object"), Object.class);
      NSPredicate predicate = NSPredicate.predicateWithFormat(format, List.of());
      List<Object> objects = Collections.nCopies(BATCH, object);
      cases.add(
          new Case(
              c.get("name").asText(),
              () -> check(Foundation.evaluatePredicate(format, new PredicateOptions().object(object)).value()),
              () -> check(predicate.evaluateWithObject(object)),
              () -> {
                List<PredicateResult> results = predicate.evaluateMany(objects);
                check(results.size() == BATCH && results.stream().allMatch(PredicateResult::value));
              },
              new double[] {Double.MAX_VALUE, Double.MAX_VALUE, Double.MAX_VALUE, 0}));
    }
    // The first rounds aren't counted: by the end of them the JIT has compiled the binding.
    for (int run = -WARM_UPS; run < RUNS; run++) {
      if (run == 0) {
        for (Case c : cases) {
          Arrays.fill(c.best(), 0, 3, Double.MAX_VALUE);
          c.best()[3] = 0;
        }
      }
      for (Case c : cases) {
        c.best()[0] = Math.min(c.best()[0], microseconds(c.oneShot()));
        c.best()[1] = Math.min(c.best()[1], microseconds(c.compiled()));
        c.best()[2] = Math.min(c.best()[2], microseconds(c.many()));
        c.best()[3] = Math.max(c.best()[3], throughput(c.compiled()));
      }
    }
    for (Case c : cases) {
      double[] best = c.best();
      System.out.println(c.name() + "\t" + best[0] + "\t" + best[1] + "\t" + best[2] / BATCH + "\t" + best[3]);
    }
  }
}
