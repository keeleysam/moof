# legacy-recorder

This asks NSPredicate the same questions on every release from Mac OS X 10.4 on. A question has a format, the parts to build a predicate from, or an expression. For each one it saves whether that can be made, its result or its value, what it raises, how it prints, its tree, what is left after substituting variables, and whether two predicates are equal. The answers are in `spec/foundation/nspredicate/apple-recordings/`, and `rust/core/tests/recorded.rs` compares the library with all of them.

It also made the recordings in `spec/foundation/nspredicate/apple-answers/` for releases up to 11, with fewer questions and no object.

```mermaid
flowchart LR
  Q["questions"] --> M["make_requests.py"]
  M --> P["requests.plist"]
  P --> G["recorder, on each release"]
  G --> T["results.ndjson, info.txt"]
  T --> J["merge.py"]
  J --> A["spec/foundation/nspredicate/apple-recordings/"]
```

## Making a recording

You need a recorder which runs on the release you want to record. On a current Mac you can build it with:

```sh
clang -fno-objc-arc -framework Foundation -o recorder tools/legacy-recorder/recorder.m
```

[BUILD.md](BUILD.md) has what older releases need.

First write the questions, from the top of the repository. They go in as a property list because that is something every release can read:

```sh
cd rust
cargo run --release -p spec-tool -- questions > fixtures.ndjson
cargo run --release -p spec-tool -- questions --random 3000 --seed 101 > random.ndjson
cargo run --release -p spec-tool -- questions --patterns 2400 --seed 101 > patterns.ndjson
cargo run --release -p spec-tool -- questions --built 1500 --seed 101 > built.ndjson
cargo run --release -p spec-tool -- questions --expressions 1500 --seed 101 > expressions.ndjson
python3 -I ../tools/legacy-recorder/make_extra.py > extra.ndjson
python3 -I ../tools/legacy-recorder/make_probes.py > probes.ndjson
python3 -I ../tools/legacy-recorder/make_texts.py > texts.ndjson
python3 -I ../tools/legacy-recorder/make_expressions.py > less-common.ndjson
python3 -I ../tools/legacy-recorder/make_requests.py requests.plist *.ndjson
```

Then copy `recorder` and `requests.plist` to the Mac you are recording, and run this there:

```sh
until ./recorder requests.plist results.ndjson info.txt; do :; done
```

It has to be in a loop because some questions make NSPredicate end the process, mostly on old releases. Each time it carries on from where it stopped, and records that question as a `crash`. It does the same if there is no answer after 30 seconds.

When you have the results from every release, put the `results.ndjson` and `info.txt` of each in a directory and merge them. The same answers always give the same file:

```sh
python3 -I ../tools/legacy-recorder/merge.py ../spec/foundation/nspredicate/apple-recordings *.ndjson -- 10.6.8-10K549=DIR 27.3-26C60=DIR ...
```

To add a release you don't need the results of the others. Give the recordings that are there as the questions, as in `merge.py ../spec/foundation/nspredicate/apple-recordings ../spec/foundation/nspredicate/apple-recordings -- 27.4-26E100=DIR`. A line only changes where the new release has another answer than the one before it. You can add questions in the same way without asking the old ones again: record the new ones, and put their file after the directory, as in `merge.py ../spec/foundation/nspredicate/apple-recordings ../spec/foundation/nspredicate/apple-recordings new.ndjson -- ...`. A release can have more than one directory, with commas between them.

`cargo test -p moof --test recorded` then shows every answer where the library is different. Each of those needs either a fix, usually with a switch in `rust/core/src/foundation/behavior.rs` that is described in `spec/foundation/nspredicate/apple-version-differences.yml`, or an entry in `spec/foundation/nspredicate/recorded-differences.yml` with the reason. `--test view` does the same for the trees, with `spec/foundation/nspredicate/view-differences.yml`.

## iOS

The recorder also runs in the simulators of Xcode, which is a way to get answers from the Foundation of a macOS release that you don't have. [BUILD.md](BUILD.md#recording-an-ios-simulator) has how. Give `merge.py` the name of the iOS release and the macOS release with the same Foundation, as in `"iOS 17.5-21F79@14.8.7-23J520=DIR"`.

## The questions

- `spec-tool questions` gives the ones in the fixtures, or makes up random predicates, regular expressions, predicates built from parts and expressions.
- `make_extra.py` has equality, grouping, printing, substitution, and keys read from real objects.
- `make_probes.py` is for finding out where releases differ. It has every operator, cast and function with every kind of value, the properties of each kind of value, each feature of regular expressions, accents and letter case, searches inside of a character, keys with a dot in them, a byte order mark in a quoted string, words that only some releases reserve, and casts of numbers which the class can't hold. It also has what only came with some releases or isn't in Apple's documentation: the characters from U+F7F0 to U+F8FF that Apple gave a meaning, `canonical:`, `UTI-EQUALS`, `FUNCTION`, spaces in the name of a function, the text and the number that a cast makes of a list or a date, `@allKeys` and the others that give all items, numbers of each size in arithmetic, wide letters and digits, where a word ends, how long a list is on one line on 10.4, how a set in a set is printed, what `canonical:` leaves at the end of a text that gets shorter, and signed and unsigned values of numbers that are too large for them. For many characters at once it asks for a `SUBQUERY` over a list, and the value is the ones that match.
- `make_texts.py` is mostly about how NSPredicate prints: values, strings, numbers, parentheses, keys which are reserved words, and predicates that no format makes. It also has comparing with NaN, subscripts which are read from the object, and numbers of the same value in two collections. The formats and expressions in `words.txt` are for what `size`, `first`, `true`, `nil` and the others are where a key could be, with an object that has all of them as keys.
- `make_expressions.py` has sets and what they are compared with, `UNION`, `INTERSECT` and `MINUS`, `@unionOfObjects` and the operators like it, `distinct:`, `TERNARY`, subscripts which are expressions, the bitwise operators between numbers, `ANYKEY`, `:=`, and casts of numbers in octal. A question only has the parts of its object that it reads. It leaves out what has no answer: a method that gives a number where an object is expected, a random number, and two lists whose order depends on where in memory a null is. A set with a null in it has no fixed order either, so if you record those questions again, the set can be in another order in a text, a tree or an exception.

Some answers are about more than the release:

- The description of a set on 10.4 has its address in memory. So how long a list with a set in it can be on one line depends on the address too, and isn't asked.
- `randomn:` is only asked what is true of every number it can give. With 0 or nil it divides by zero, which ends the process on Intel and gives any number on Apple silicon.
- `FUNCTION` with a method that gives a number, such as `length`, reads memory which isn't an object, so it is only asked for nil.

## Files

| Path | What it is |
| --- | --- |
| `recorder.m` | The recorder. It doesn't use ARC, so that it can be built with gcc 4.0. |
| `make_extra.py`, `make_probes.py`, `make_texts.py`, `make_expressions.py`, `words.txt` | Make questions |
| `make_requests.py`, `merge.py` | Turn the questions into the recorder's input, and the results into the recording |

The recorder binaries and the raw results aren't in the repository, and `.gitignore` keeps them out.
