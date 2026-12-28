# How it's tested

Apple's documentation doesn't say what NSPredicate does in most of the odd cases, and it changes between releases. So this library is written against recordings: predicates and objects were given to the real NSPredicate, and its answers were saved. Most of that was done on real macOS releases, and for a few of them on the iOS release that goes with it. The tests check that the library gives the same answer when it behaves as that release.

## What was recorded

| | Questions | Releases | What they cover |
| --- | --- | --- | --- |
| [`spec/foundation/nspredicate/apple-recordings/`](../spec/foundation/nspredicate/apple-recordings) | about 45,000 | 18: the last of each from 10.4 to 12, then iOS 17.5, iOS 26.5, 27.0.1 and 27.3 RC | Objects, regular expressions, accents and letter case, properties, casts, functions, sets, predicates and expressions built from parts, how all of them print, and thousands of random ones |
| [`spec/foundation/nspredicate/apple-answers/`](../spec/foundation/nspredicate/apple-answers) | about 1,000 | [all 24](releases.md#releases-you-can-name) | Predicates with only variables and no object |

There are two gaps in this which you should know about:

- On macOS 13 through 26, only the smaller set was recorded. The larger one was asked on iOS 17.5 and iOS 26.5 instead, in simulators, because those have the Foundation of macOS 14.5 and macOS 26.5. The tests compare them with the library behaving as 14.8.7 and 26.6.2. To see if an iOS release can stand in for a Mac, iOS 27.0 was asked everything too and compared with macOS 27.0.1. All of the answers and texts were the same, and the only difference was the name of a private class. For macOS 13 and 15 there is nothing like that, so the library does what the releases around them do.
- About 260 of the hand-written cases in the tests aren't in either set, and were only checked on macOS 27.3. 34 of them have an object of your own class in them, which the recorders can't make. The others are nearly all newer than the recordings, and most of those have questions of the same kind there.

## How often it is different

About 9,800 of the 45,000 questions are about sets and the less common expressions: `UNION`, `INTERSECT` and `MINUS`, `TERNARY`, `@unionOfObjects` and the operators like it, `ANYKEY`, `distinct:`, `:=`, subscripts which are expressions, and `&`, `|` and the other bitwise operators between numbers. This library has all of them. On macOS 14 and newer about 30 answers are different, or 0.3%, and most of those are about the order of the items of a set. On older releases it is about 40 to 130. That is mostly because an Intel Mac converts numbers past 64 bits in another way, and because `ANYKEY` and `TERNARY` can be built from parts here on releases which only have them in formats. All of them are in [`spec/foundation/nspredicate/recorded-differences.yml`](../spec/foundation/nspredicate/recorded-differences.yml).

Out of the 35,200 other questions:

| Release | Different |
| --- | --- |
| 10.4.11 | about 670, or 1.9% |
| 10.5.8 | about 670, or 1.9% |
| 10.6.8 to 12.7.6, iOS 17.5 and 26.5, 27.0.1 and 27.3 | 350 to 400 each, or about 1.1% |

On macOS 14 and newer about three out of four of those are things that the library [doesn't support](differences.md) and gives an error for. Most of them are functions that it doesn't have, and predicates built from parts with a variable or an operator that no format can have. These were chosen to be hard questions, so with ordinary predicates you should see far fewer.

Of all 45,000 questions, some answers aren't compared, so they aren't in the numbers above:

- 634 questions have a value which you can't pass to this library, such as an `NSDecimalNumber`, a 32-bit float or half of a surrogate pair. They are only a record of what Apple does.
- 10.4 has no way to build a list or a `SUBQUERY` from parts, though its parser makes both. This library builds them there too, which is 363 answers without anything to compare them with.
- 97 expressions have the value `NSNull` on some release. You get the same null for that as for nil here.

The tests check these counts, so nothing else can go missing without a test failing.

## Known differences

Every difference is listed in a file with the reason for it. The tests fail if there is one that isn't listed, and also if one is listed which has been fixed.

| File | What it lists |
| --- | --- |
| [`spec/foundation/nspredicate/recorded-differences.yml`](../spec/foundation/nspredicate/recorded-differences.yml) | Differences from the larger set of recordings |
| [`spec/foundation/nspredicate/text-differences.yml`](../spec/foundation/nspredicate/text-differences.yml) | Predicates whose `predicateFormat` isn't Apple's. That is 2,297 of the 762,000 or so recorded texts, or about 1 in 330. |
| [`spec/foundation/nspredicate/view-differences.yml`](../spec/foundation/nspredicate/view-differences.yml) | Predicates and expressions which have a different tree than the recorded one, as made or after filling in variables |
| [`spec/foundation/nspredicate/recording-differences.yml`](../spec/foundation/nspredicate/recording-differences.yml) | Differences from the smaller set |
| [`spec/foundation/nspredicate/eval.yml`](../spec/foundation/nspredicate/eval.yml) | The hand-written cases. The ones with a `known_difference` have Apple's answer in it. |
| [`spec/foundation/nspredicate/built.yml`](../spec/foundation/nspredicate/built.yml) | The hand-written cases of predicates that are built from parts. The ones with an `apple` have Apple's answer in it. |
| [`spec/foundation/nspredicate/expressions.yml`](../spec/foundation/nspredicate/expressions.yml) | The hand-written cases of expressions on their own, marked in the same way |
| [`spec/foundation/nspredicate/parse.yml`](../spec/foundation/nspredicate/parse.yml) | Formats which fail to parse here, with a mark on the ones that Apple parses |
| [`spec/foundation/nspredicate/live-differences.yml`](../spec/foundation/nspredicate/live-differences.yml) | Anything else that comparing with a Mac finds |
| [`spec/foundation/nspredicate/example-differences.yml`](../spec/foundation/nspredicate/example-differences.yml) | Predicates found in other projects and documentation, where the library doesn't do what the author said. Sometimes the author is wrong. |

[`spec/foundation/nspredicate/apple-version-differences.yml`](../spec/foundation/nspredicate/apple-version-differences.yml) is something else. It lists where macOS releases differ from each other, and the library follows those.

## The other languages

All of the languages run the same Rust code, so they can't disagree about what a predicate means. What could go wrong is converting values, so each of them also runs the same set of about 35,800 calls (`spec/foundation/nspredicate/fixtures/`) and has to give exactly the same output. CI does this on Linux (x86_64 and arm64), macOS and Windows.

## Comparing with your own Mac

If you have a Mac you can check it yourself. This asks your Mac's NSPredicate and the library the same 3,800 or so questions and shows where they differ:

```sh
tools/compare-apple/run.sh
```

It needs Rust and `clang`. The library behaves as the macOS version you are on, or as another one if you add `--release 14.8.7`. It fails if there is a difference that isn't listed. If your version isn't one of [the recorded ones](releases.md#releases-you-can-name), such as 26.7.3, up to 1 of 1,000 questions can be different before it does.

You can also have it make up random predicates, or random regular expressions:

```sh
tools/compare-apple/run.sh --random 20000 --seed 1
tools/compare-apple/run.sh --patterns 10000
```

`--built 20000` makes that many random predicates out of `NSExpression`, `NSComparisonPredicate` and `NSCompoundPredicate` instead of format strings, on both sides, and also checks that the library agrees with your Mac about which ones are equal.

`--expressions 20000` makes up that many expressions and compares their values, including whether a number is an integer, a real or a boolean.

`--sets 20000` is for sets. It makes up predicates and expressions about an object, variables and arguments that have sets in them, and evaluates each predicate with a small object, a large one and the small one again. Every fifth question has sets, lists and dictionaries inside of each other, made from a few numbers that are easy to mix up, such as 1, 1.0 and `true`, or 2^53 and its neighbors. Where a set's order can be seen, NSPredicate also gets a set which gives its items in the order of this library, and the last line says how often that was needed.

`--regex 20000` and `--strings 100000` do the same for NSRegularExpression and for NSString's `compare:options:range:`, with random patterns, options, ranges, templates and strings. Questions that take a Mac too long are left out, and so are the ones where its search ends without telling. The last line says how many.

`--timing` measures how long both take instead of comparing the answers. There are [results](limits.md#timed-against-a-mac) for one Mac.

Set `COMPARE_EXAMPLES=20` to see more examples of each difference. A difference which isn't listed makes it fail, and is worth [reporting](contributing.md) along with your macOS version.
