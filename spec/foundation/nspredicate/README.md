# NSPredicate

These are the test cases for NSPredicate and NSExpression, the answers that were recorded from Apple's, and where the library differs from them. The Rust tests read these files directly, and the tests in every other language run the fixtures which are generated from them.

| File | What it holds |
| --- | --- |
| `parse.yml` | Predicates that have to parse, and ones that have to fail, with the code and position of the syntax error |
| `eval.yml` | Predicates with an object and variables, and the result or the code of the error |
| `apple-answers/` | Apple's answers to about 1,000 questions, with a file for each of 24 macOS builds |
| `apple-version-differences.yml` | Where macOS releases differ from each other |
| `apple-recordings/` | Apple's answers to about 45,000 questions on 16 releases of macOS and two of iOS: predicates with real objects, predicates built from their parts and expressions, with what each raised, how it prints and its tree |
| `recorded-differences.yml` | Where the library differs from `apple-recordings/`, and why |
| `recording-differences.yml` | Where the library differs from `apple-answers/`, and why |
| `built.yml` | Predicates made from their parts, and what they answer |
| `expressions.yml` | Expressions on their own, and their values |
| `view.yml` | The parts of a predicate that Apple's classes show, with their fields and enums |
| `view-differences.yml` | Where a predicate's tree isn't the same as the recorded one, and why: `trees` as it was parsed, and `substitutions` after filling in its variables |
| `text-differences.yml` | Where a predicate's `predicateFormat` isn't the same as the recorded one, and why: `texts` of the questions, `trees` for the recorded trees and `substitutions` for those with their variables filled in |
| `live-differences.yml` | Other known differences that `tools/compare-apple` finds, and why |
| `examples/` | About 1,500 predicates from documentation, other projects and the unified log, with a [README](examples/README.md) |
| `example-differences.yml` | Where the library doesn't do what the source of an example says, and why |
| `fixtures/` | Generated from the rest. Every language has to give exactly these responses. |

## Evidence

Nearly every case in `parse.yml` and `eval.yml` is also a question in one of the two sets of recordings, so Apple's answer is known. [How it's tested](../../../docs/testing.md) has what was recorded and what wasn't. If a case is different from Apple on purpose it says so, with a `known_difference` in `eval.yml` or `nspredicate: parses` in `parse.yml`.

## Positions

A position (`pos`) counts Unicode code points from the start of the predicate, from 0. Messages which say "at character N" count from 1.

## parse.yml

`parses` lists predicates that have to parse. `fails` lists predicates that can't, with the `code` and `pos` of the syntax error. If NSPredicate parses one of those, it is marked `nspredicate: parses` and has a `reason`.

## eval.yml

Each case has an `id`, a `format`, optional `arguments`, an `object` and `variables` (both in the encoding of `../wire.md`), and either a `result` or an `error` (a message code). If NSPredicate gives a different answer, the case has a `known_difference` with the reason, and its `result` or `error` is what this library gives.

The recordings in `apple-answers/` have no object, so everything in those questions is in variables.

## built.yml

These are predicates made from their parts instead of from a format. The `view` is written like the ones in `../wire.md`, but with the nodes inside of each other to make it readable, and a comparison can leave out its modifier, operator (`==`) and options. A case can have a `release`, an `object` and `variables`, and has either a `result` or an `error`. `keeps` is the options that the comparison still has where NSPredicate drops some. `canonical` and `arguments` are its canonical format, with `approximate: true` if that has the warning `canonical-approximate`. `equal_to` and `isnt_equal_to` are formats to compare it with using `isEqual:`, and `warnings` are the codes from making it.

`tools/compare-apple` asks NSPredicate about all of them, as the release of the Mac it runs on. If it answers something else, that is in `apple` with a `reason`.

## expressions.yml

These are expressions made from a `format`, with optional `arguments`, an `object`, `variables` and a `release`. Each case has either a `value` or an `error`, and an error of the format has the `position` if there is one. A `value` that is null can have `nsnull: true`, where Foundation gives NSNull and not nil. `warnings` are the codes from making it. As in `built.yml`, `apple` and `reason` say what is different on a Mac.

## apple-answers/

There is a file for each release, `<macos>-<build>.json`, with these members:

- `macos`, `build`, `channel` (`stable` or `rc`) and `arch`.
- `sdk` and `deployment_target`: what the recorder was linked against. Foundation behaves differently depending on this.
- `foundation`: `NSFoundationVersionNumber`, or null if it wasn't recorded.
- `recorded` and `recorder`: when and how it was recorded.
- `answers`: one for each question, on a line of its own.

An answer has the `format` that was asked, its `variables` if it has any, in the encoding of `../wire.md`, and then the `result` or the `error`:

```json
{"format": "$x == 1", "variables": {"x": 1}, "result": true}
```

There was no object to evaluate against in any of them. A question that was asked more than once is there once, since the answers were the same. An error starts with `parse:`, `evaluate:` or, for the legacy recorder, `crashed:` (the recorder died or timed out on it).

## apple-version-differences.yml

This is where macOS releases differ from each other. The library follows these, with one switch for each entry in `rust/core/src/foundation/behavior.rs` that has the same `id`.

`reference` at the top is the recording that the others are compared with, which isn't the same as the default release. Each entry has an `id`, its `about`, a `predicate` or a `shape` (a regular expression that matches formats), the `builds` that answer differently, and the `reference` answer and the `answer` of those builds, where `*` stands for any text. `subquery-keeps-variables` is about substitution, so it has the format that is `substituted` into and what that prints as afterward. The ones about `predicateFormat` have what is `printed` and its text. That is a format, which can have `arguments`, or a `view` for what no format makes.

## apple-recordings/

This was made with `tools/legacy-recorder` on Mac OS X 10.4.11, the last releases of 10.5 to 12, 27.0.1 and 27.3 RC, and in the simulators of iOS 17.5 and 26.5. `releases.json` has the releases, by Foundation's version, with that version and the architecture. An iOS one has the macOS release that it stands for as `as`, which is what the library behaves as in the tests.

The questions are in a file for each kind of them, named after the first word of their ids. `probe/` has one for each topic, which is the second word. Each line is a question, with its `id` and its `request` as in `../wire.md`. The request has a `format`, a `view` to build the predicate from or an `expression` to get the value of. Some have an `equal_to`, or an `other` or `other_format` in the request, which is another predicate to compare the first one with. A few have values that a request can't have otherwise, which are a 32-bit `float`, a `decimal` and `utf16` for half of a surrogate pair.

The answers are `result`, `value` (of an expression), `raises`, `parse` (why it doesn't parse), `refused` (the constructor raised), `missing` (the release doesn't have the constructor), `crash` (it ended the process, or had no answer after 30 seconds), `text` (how the predicate prints), `tree`, `substituted` and `equal` (`isEqual:` in both directions). Each has the first release that gave an answer, and then only the ones where it changed:

```json
{"id": "...", "request": {"format": "..."}, "result": {"10.4.11": true, "10.6.8": null, "10.7.5": false}, "raises": {"10.6.8": "...", "10.7.5": null}}
```

`null` means that there is no such answer from there on. So this one is true on 10.4.11 and 10.5.8, raises on 10.6.8, and is false on 10.7.5 and everything after it. If some releases weren't asked a question, they are in its `not_asked`.

In `value`, `tree` and `substituted` a constant has its `family`, such as `string` or `number`. Its `class` is only there for an `NSDecimalNumber`, an `NSCalendarDate` and what isn't in a family. The others are private classes of Foundation such as `__NSCFString`, and those have other names from release to release.

`rust/core/tests/recorded.rs` compares whether the predicate can be made, its result or its value, whether it raises or crashes, and which predicates are equal. `rust/core/tests/view.rs` compares `tree` and `substituted`, which is the tree after `predicateWithSubstitutionVariables:`. `rust/core/tests/apple_text.rs` compares `text`, and the one in `substituted`.

## recorded-differences.yml

Each entry has these members:

- `about`: the reason.
- `from` and `to`: the first and last release it applies to, such as `10.9.5` or `iOS 17.5`. Without them it is from the first or to the last recorded.
- `here`: what the library answers, which is `'true'`, `'false'`, `another value` (of an expression), `raises`, `parse` (it doesn't parse), `refused` (it can't be built) or `unsupported`. The last is an error which says that the library doesn't do something, so it doesn't count as the same as a release that raises.
- `questions`: their ids.

The test fails if a difference isn't listed, and if a listed one isn't different anymore on any of its releases.

## view.yml

This describes the parts of a predicate that Apple's classes show. `spec-tool types` generates `rust/core/src/foundation/view/types.rs`, Python's `_view.py` and JavaScript's `view.mjs` and `view.d.mts` from it, including what is needed to read and write them as JSON, and to compare and hash them.

Each kind under `predicates` and `expressions` has its `name`, Apple's `class` and `constructor`, the release it has been there `since`, and its `fields` with Apple's names. An expression also has the number of its type as `raw`. Anything without a `raw` has a `number` of our own instead, which is only used for its hash. The `unnamed` one has the private `classes` it stands for, with the type that each has. A field is an `expression`, a `predicate`, a list of either (`expressions`, `predicates`), a `value`, `text`, a `bool` or one of the `enums`, and a `?` means that it can be missing. A `text?` is left out of a view when it is missing, and isn't a part of equality or of the hash. The C name of an enum's value is `NS`, then the key, then the enum's `affix`.

## view-differences.yml

This is the same as `recorded-differences.yml`, but for trees. `here` is `another shape`, or `not read` when the library doesn't parse the format.

## text-differences.yml

This is the same again for the text. `here` is `another text`, or `not read` when the library doesn't parse the format. It can also be `another order`, if only the keys of a dictionary are in another order, and `nil for <null>`, if that is all that is different. There are four lists:

- `texts`: the predicate or expression made from the question. Most of the differences are only here, because the library has another tree and prints that.
- `trees`: the tree that was recorded for the question.
- `substitutions`: the tree that was recorded after substituting variables.
- `own_substitutions`: what the library makes when it substitutes them.

For `texts` and `own_substitutions` the library also has to warn about each different text, with `text-differs` or `text-unconfirmed`, and the test fails if it doesn't. The two entries where it can't have `warning: none`. The test fails too if the library says `text-differs` about a text that is the same.

## recording-differences.yml

`rust/core/tests/recordings.rs` evaluates every question in `apple-answers/` as the release it was recorded on. The answer has to be the same boolean, or an error in the same phase (`parse`, `evaluate` or `crashed`), but the wording isn't compared. `release-doesnt-parse` counts as `parse` and `release-crashes` as `crashed`.

If the answer is different, it has to be a `known_difference` in `eval.yml` or `nspredicate: parses` in `parse.yml`, which only covers the recordings that give the same answer as the reference recording. Otherwise it needs an entry here with its `format`, its `variables`, the `recordings` it differs on and its `reason`. The test also fails if an entry names a recording where the answers are the same.
