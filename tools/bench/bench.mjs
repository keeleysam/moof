// The JavaScript half of run.sh: `node bench.mjs cases.json`, once bindings/js/build.sh has run.

import { readFileSync } from "node:fs";
import { evaluatePredicate, NSPredicate } from "../../bindings/js/foundation.mjs";

const RUNS = 5;
const RUN_MS = 60;
const BATCH = 100;

function check(ok) {
  if (ok !== true) throw new Error("wrong answer");
}

// microseconds is the time one call of f takes, over one run.
function microseconds(f) {
  const start = performance.now();
  let calls = 0;
  let elapsed;
  do {
    for (let i = 0; i < 16; i++) f();
    calls += 16;
    elapsed = performance.now() - start;
  } while (elapsed < RUN_MS);
  return (elapsed * 1000) / calls;
}

const cases = JSON.parse(readFileSync(process.argv[2], "utf8")).map(({ name, format, object }) => {
  const predicate = NSPredicate.predicateWithFormat(format);
  const objects = Array(BATCH).fill(object);
  return {
    name,
    calls: [
      () => check(evaluatePredicate(format, { object }).result),
      () => check(predicate.evaluateWithObject(object)),
      () => {
        const results = predicate.evaluateMany(objects);
        check(results.length === BATCH && results.every((r) => r.result));
      },
    ],
    best: [Infinity, Infinity, Infinity],
  };
});

// A round that isn't counted, so that the engine has optimized every path before the first that is.
for (let run = -1; run < RUNS; run++) {
  for (const { calls, best } of cases) {
    calls.forEach((f, i) => {
      const time = microseconds(f);
      if (run >= 0) best[i] = Math.min(best[i], time);
    });
  }
}
for (const { name, best } of cases) console.log([name, best[0], best[1], best[2] / BATCH, ""].join("\t"));
