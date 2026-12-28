"""The Python half of run.sh: `python bench.py cases.json`, with the package installed."""

import json
import sys
import threading
import time

import moof.foundation as moof

RUNS = 5
RUN = 0.04
THREADS = 8
BATCH = 100


def check(ok):
    if ok is not True:
        raise RuntimeError("wrong answer")


def count(f, start):
    calls = 0
    while time.perf_counter() - start < RUN:
        for _ in range(8):
            f()
        calls += 8
    return calls


def microseconds(f):
    """The time one call of f takes, over one run."""
    start = time.perf_counter()
    calls = count(f, start)
    return (time.perf_counter() - start) * 1e6 / calls


def throughput(f):
    """The calls of f that THREADS threads make together in a second, over one run."""
    calls = []
    start = time.perf_counter()
    threads = [threading.Thread(target=lambda: calls.append(count(f, start))) for _ in range(THREADS)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    if len(calls) != THREADS:
        raise RuntimeError("a thread failed")
    return sum(calls) / (time.perf_counter() - start)


def measure(case):
    format, obj = case["format"], case["object"]
    predicate = moof.NSPredicate.predicate_with_format(format)
    objects = [obj] * BATCH

    def one_shot():
        check(moof.evaluate_predicate(format, obj).result)

    def compiled():
        check(predicate.evaluate_with_object(obj))

    def many():
        results = predicate.evaluate_many(objects)
        check(len(results) == BATCH and all(r.result for r in results))

    best = [float("inf")] * 3
    together = 0.0
    for _ in range(RUNS):
        for i, f in enumerate((one_shot, compiled, many)):
            best[i] = min(best[i], microseconds(f))
        together = max(together, throughput(compiled))
    print(case["name"], best[0], best[1], best[2] / BATCH, together, sep="\t")


with open(sys.argv[1], encoding="utf-8") as file:
    for case in json.load(file):
        measure(case)
