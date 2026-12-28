# Beyond Apple's API

This is what the library has that Foundation doesn't, apart from [choosing a release](releases.md) and [`evaluateDetailed`](predicates.md#warnings).

## Parsing and evaluating in one call

If you only need an answer once, you don't have to make a predicate first. `parsePredicate` tells you if a format is valid, `evaluatePredicate` gives you the same result as `evaluateDetailed`, and `releases` lists the macOS releases. These return errors instead of throwing them. `parse` also gives the [warnings](predicates.md#warnings) that the predicate would have, so a format such as `size == 10` is `ok` but has `bare-word`.

```python
from moof.foundation import evaluate_predicate, parse_predicate

print(parse_predicate("age >=").error.code)  # expected-value
print([w.code for w in parse_predicate("size == 10").warnings])  # ['bare-word']
print(evaluate_predicate("age > 18", object={"age": 34}).result)  # True
```

They are functions in Python and JavaScript, static methods of the class `Foundation` in Java, and methods of an [engine](#engines-in-go) in Go. Rust has `parse_predicate`, whose result has a `warnings` method, `releases` and `evaluate_predicate_json`. Swift only has `CompiledPredicate.releases`.

## Batches

Every evaluation from another language has to call into the Rust code. If you have a lot of objects to check, a batch is faster because it does it in a few large calls:

| Language | One predicate, many objects | Many predicates, one object |
| --- | --- | --- |
| Python | `p.evaluate_many(objects)` | `NSPredicate.evaluate_all(predicates, object)` |
| JavaScript | `p.evaluateMany(objects)` | `NSPredicate.evaluateAll(predicates, object)` |
| Go | `p.EvaluateMany(objects, opts)` | `engine.EvaluateAll(ctx, predicates, object, opts)` |
| Java | `p.evaluateMany(objects, options)` | `NSPredicate.evaluateAll(predicates, object, options)` |
| Swift | `p.evaluateMany(objects)` | `CompiledPredicate.evaluateAll(predicates, with: object)` |

```python
from moof.foundation import NSPredicate

p = NSPredicate.predicate_with_format("name BEGINSWITH 'A'")
results = p.evaluate_many([{"name": "Ana"}, {"name": 5}, {"name": "Ben"}])
print([(r.result, r.error and r.error.code) for r in results])
# [(True, None), (None, 'string-operator-types'), (False, None)]
```

The results are in order, and each one is what `evaluateDetailed` would return, so one object with an error doesn't affect the others. `now()` is the same for the whole batch. If something they all share is wrong, such as a variable, or if one of your values can't be converted, then the whole call fails.

Rust doesn't have these since there is nothing to save there. Use a loop.

## Storing a predicate

You can store a predicate and load it again later, or in another language:

| Language | Store | Load |
| --- | --- | --- |
| Python | `p.to_json()`, or `pickle` | `NSPredicate.from_json(text)`, or `pickle` |
| JavaScript | `p.toJSON()` | `NSPredicate.fromJSON(text)` |
| Go | `p.MarshalBinary()`, or `json.Marshal(p)` | `p.UnmarshalBinary(data)`, or `json.Unmarshal(data, p)` |
| Java | `p.toBytes()` | `NSPredicate.fromBytes(bytes)` |
| Swift | `p.json`, or `Codable` | `CompiledPredicate(json: text)`, or `Codable` |
| Ruby | `p.to_json` | `NSPredicate.from_json(text)` |
| Perl | `$p->to_json` | `NSPredicate->from_json($text)` |
| PHP | `$p->toJSON()` | `NSPredicate::fromJSON($text)` |
| Rust | `p.encode()` | `NSPredicate::decode(text)` |

The release is stored too, so the predicate keeps behaving as that release.

All of the languages write the same JSON text, but treat it as text and don't run it through `JSON.parse` and `JSON.stringify`, because that can round large integers. This also matters when a predicate is a field in some larger JSON. JavaScript and Swift write it there as a quoted string, while Go writes it as an object. To read the quoted string in Go, unmarshal the field into a `string` and pass that to `UnmarshalBinary`. To give one to JavaScript, use the text from `MarshalBinary`.

It is safe to load text you don't trust with any of these except `pickle`, which is never safe for that. You will get one of these errors if it isn't usable:

| Code | What it means |
| --- | --- |
| `compiled-invalid` | This library didn't write it, or a newer version did and the predicate has something in it that this version doesn't know, such as a `TERNARY`. |
| `compiled-source-mismatch` | The format and the parsed predicate stored with it don't agree. Somebody changed one of them, or another version of this library read the format in another way. |
| `compiled-too-new` | A newer version of this library wrote it, or it is for a macOS release which this version doesn't know. |
| `compiled-too-large` | It is over the [size limit](limits.md#compiled-predicates). |

Go and Java only do a quick check when loading, and find most problems the first time you use the predicate. In those two a failed quick check is a plain `error` or an `IllegalArgumentException` with no code, except for `compiled-too-new`.

## Comparing predicates

There are three ways to compare two predicates, depending on what you mean by the same:

| | Python | JavaScript | Go | Java | Swift | Rust |
| --- | --- | --- | --- | --- | --- | --- |
| Everything is the same, including the text of the format and the release | `==` | `equals` | `Equal` | `equals` | `==` | `==` |
| They parse to the same thing | `same_tree` | `sameTree` | `SameTree` | `sameTree` | `hasSameTree(as:)` | `same_tree` |
| Apple's `isEqual:` would say yes | `is_equal` | `isEqual` | `IsEqual` | `isEqual` | `isEqual(to:)` | `is_equal` |

For example:

| | Everything | Parse to the same | `isEqual:` |
| --- | --- | --- | --- |
| `a == 1` and `a==1` | no | yes | yes |
| `a == 1` and `a == 1.0` | no | no | yes |
| `NONE x == 1` and `NOT ANY x == 1` | no | no | yes |

`isEqual` compares two predicates the way that each one's own release reads them, so the same format string on two releases isn't always equal.

A predicate that you [built from parts](predicates.md#predicates-from-parts) has no format, so outside of Rust the first kind compares its parts and the release you gave it. It is never the same as one from a format string, but `is_equal` and `same_tree` can be. You can compare the expressions in it the same way, with `==`, `equals` or `Equal`. There 1, 1.0 and true are three different constants.

There is a hash which goes with the first kind: `strict_hash` in Rust, `Hash()` in Go, `hash` in JavaScript, `hash()` in Java and `p.__hash__()` in Python. The number is the same in all of these, though Java's is signed and Python's own `hash(p)` shortens it. Swift uses `Hashable`, which is different on every run. Expressions have one too.

## Printing a predicate

There are two texts for a predicate. [`predicateFormat`](predicates.md#the-text-of-a-predicate) is Apple's, gives you the text that a Mac has, and is what printing a predicate gives. You can't always parse that back: a date in a list is written `2001-01-01 00:00:00 +0000`, and the real 1.0 is `1`, which reads as an integer.

`canonicalFormat` is the one you can always parse back. It gives you the format string in a standard form, along with any arguments it needs. Dates and data have no way to be written in a format string, so those are always arguments. It isn't the same text as `predicateFormat`.

```python
from moof.foundation import NSPredicate

p = NSPredicate.predicate_with_format("SELF.a==1 && b IN {1,2}", release="14.8.7")
format, arguments = p.canonical_format
print(format, arguments)  # SELF.a == 1 AND b IN {1, 2} []

q = NSPredicate.from_canonical(format, *arguments, release=p.release)
print(q.same_tree(p), q == p)  # True False
```

If you make a predicate from it again, pass the arguments and the release as well as the format, since another release may read it differently:

| Language | Make it again |
| --- | --- |
| Python | `NSPredicate.from_canonical(format, *arguments, release=p.release)` |
| JavaScript | `NSPredicate.fromCanonical(format, args, { release: p.release })` |
| Go | `engine.PredicateFromCanonical(ctx, format, args, foundation.ForRelease(p.Release()))` |
| Java | `NSPredicate.fromCanonical(c.format(), c.arguments(), p.release())` |
| Swift | `CompiledPredicate(canonicalFormat: format, argumentArray: arguments, release: p.release)` |
| Rust | `NSPredicate::from_canonical(&c.format, &c.arguments, &ReleaseRequest::Named(p.release().name()))` |

## Engines in Go

In Go the Rust code is translated to Go and runs inside of an `Engine`. You don't have to deal with it for the basics, since there is a shared one which is made the first time you need it and never closed. You can get at it with `foundation.SharedEngine()`.

There are two reasons to make your own, with `foundation.NewEngine(ctx)`: to choose [how much memory it can use](limits.md#memory), or to close it and get the memory back.

The engine's methods also take a context, so that you can stop a predicate which takes too long, and they are how you choose a release:

```go
engine, err := foundation.SharedEngine()
if err != nil {
	log.Fatal(err)
}
p, err := engine.PredicateWithFormat(ctx, "name ==[c] %@", []any{"ana"}, foundation.ForRelease("14.8.7"))
if err != nil {
	log.Fatal(err)
}
ok, err := engine.EvaluateWithObject(ctx, p, map[string]any{"name": "Ana"}, foundation.EvalOptions{Now: now})
```

## Watching an evaluation in Rust

`evaluate_observed` calls your `PredicateObserver` for each part of the predicate, with the values on both sides and the result, so you can show why a predicate was true or false. It also takes a `PredicateHost`, which can answer key paths and functions in place of the library. Both are only in Rust, and the crate's documentation (`cargo doc --open` in `rust/core`) describes them.

## C and raw JSON

The C library has four functions which take and return JSON, and one to free the result. The header is [`rust/ffi-c/include/moof.h`](../rust/ffi-c/include/moof.h) and the JSON is described in [`spec/foundation/wire.md`](../spec/foundation/wire.md). Build it with:

```sh
cd rust
cargo build --release -p moof-ffi-c
```

This makes `rust/target/release/libmoof_c.a` (`moof_c.lib` on Windows).

```c
#include <moof.h>
#include <stdio.h>
#include <string.h>

int main(void) {
  const char *request = "{\"format\":\"age > 18\",\"object\":{\"dictionary\":{\"age\":34}}}";
  size_t length = 0;
  uint8_t *answer = moof_evaluate_json((const uint8_t *)request, strlen(request), &length);
  if (answer) printf("%.*s\n", (int)length, (const char *)answer);
  moof_free(answer, length);
}
```

This prints:

```
{"result":true,"warnings":[],"release":"27.2.1-26B131"}
```

In this JSON a list is an array and a set is `{"set": [1, 2]}`, in an object, an argument, a variable or a result, with the items in any order. A set is never equal to a list.

If you are adding another language, this or the WebAssembly module is where to start. JavaScript, Go, Java and Rust also have the same JSON functions, for when your data is already in that form: `evaluatePredicateJson` and `callJson` in JavaScript and Java, `EvaluatePredicateJSON` and `CallJSON` in Go, and `foundation::evaluate_predicate_json` and `call_json` in Rust.
