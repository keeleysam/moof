# Benchmarks

This measures how much time you save by making a predicate once instead of parsing it every time, in each language and with the same predicates (`cases.json`).

```sh
tools/bench/run.sh
```

It runs on Linux and macOS, and takes about a minute once everything is built. Languages that you don't have the tools for are skipped. Try to run it when the machine isn't doing anything else. Each result is the best of several short runs, using release builds, with a warmup first for languages which have a JIT.

It fails if a compiled predicate isn't enough faster than parsing each time ([more below](#why-the-limit-is-a-ratio)), or if a benchmark fails or leaves out a case. With `--report` it prints the table and never fails, and with `--require-all` it fails if a language is skipped.

## Columns

Times are in microseconds of wall clock time for one call.

| column | meaning |
| --- | --- |
| one-shot | Parsing and evaluating in one call: `evaluate_predicate_json` in Rust, `evaluate_predicate` or the like elsewhere. |
| compiled | Evaluating a predicate which was already made, on the same object. In Rust this is `call_json`, so that it reads the object from JSON the same as `evaluate_predicate_json` does. `NSPredicate::evaluate_with_object` is faster than this, since it takes a `Value`. |
| many | A batch call over 100 copies of the object, divided by 100. |
| ratio | compiled / one-shot. |
| 1 thread | Compiled calls per second on one thread |
| 8 threads | Compiled calls per second from 8 threads (goroutines in Go) together, all using one predicate. In Go they use one engine with 8 instances. This isn't measured for JavaScript. |
| allocs | Go only: heap allocations of a one-shot call and of a compiled one. |

## Why the limit is a ratio

A limit in microseconds would fail on a slow or busy machine, and wouldn't notice a problem on a fast one. The two kinds of calls take turns in the same process, so if something slows down the machine it slows down both of them, and the ratio stays about the same. The limit is 0.60, or 0.70 for Python, where a one-shot call has most of its cost in common with a compiled one.

This is only checked for the case with three clauses. With something as short as `a == 1` there isn't much parsing to save, so the ratio is mostly the cost of making a call at all.

## Results

Apple M4 Pro (14 cores), macOS 27.3, 2026-12-25. Rust 1.94.0, Go 1.27.5, Node 22.24.0, Java 25.0.5, CPython 3.13.18.

```
language case             one-shot   compiled       many  ratio  1 thread 8 threads  allocs
rust     three clauses        2.30       0.45       0.34   0.19    2,244k    1,845k
rust     a == 1               0.80       0.23       0.13   0.28    4,383k    2,176k
rust     50 clauses          51.80      18.90      18.47   0.36       53k      274k
rust     IN 1,000           197.14       3.23       3.08   0.02      309k    1,614k
js       three clauses        5.98       2.72       1.48   0.45         -         -
js       a == 1               2.95       1.86       0.70   0.63         -         -
js       50 clauses         109.51      52.84      52.05   0.48         -         -
js       IN 1,000           394.82       8.83       7.50   0.02         -         -
go       three clauses        5.60       2.28       1.36   0.41      439k      948k  13 / 15
go       a == 1               2.37       1.40       0.64   0.59      716k    1,070k  10 / 11
go       50 clauses          93.01      43.97      41.56   0.47       23k      156k  46 / 47
go       IN 1,000           344.16       7.77       6.91   0.02      129k      766k  21 / 10
java     three clauses        3.64       1.48       0.97   0.41      675k    1,711k
java     a == 1               1.48       0.95       0.42   0.64    1,054k    1,749k
java     50 clauses          64.60      28.54      29.53   0.44       35k      217k
java     IN 1,000           230.27       4.16       3.56   0.02      241k    1,350k
python   three clauses        5.93       3.76       2.01   0.63      266k      111k
python   a == 1               3.63       2.94       1.34   0.81      340k      137k
python   50 clauses          84.94      50.09      45.65   0.59       20k       21k
python   IN 1,000           232.38       6.18       4.42   0.03      162k       95k
```
