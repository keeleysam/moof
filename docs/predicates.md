# Predicates

This assumes you have the library installed for your language, which [Installing](installing.md) covers.

Parsing is the slow part, so make a predicate once and evaluate it as many times as you need. A predicate never changes after you make it and can be shared between threads.

## What works

- Comparisons, `AND`, `OR` and `NOT`, `ANY`, `ALL` and `NONE`, `BETWEEN`, `IN`, `LIKE` and `MATCHES`, with the `[c]`, `[d]` and `[n]` options.
- Key paths, including `@count`, `@sum`, `@avg`, `@min` and `@max`, `@unionOfObjects` and the operators like it, subscripts such as `list[$i + 1]`, [keys that are only known later](#keys-from-an-expression) such as `settings.$name`, and `SUBQUERY`.
- Sets, with `UNION`, `INTERSECT` and `MINUS`, `TERNARY(predicate, a, b)`, and variables that a predicate sets with `:=`.
- Arithmetic, the operators between bits such as `&` and `<<`, `CAST`, `now()`, `random()` and nearly all of the other built-in functions.
- `%K`, `%@` and `%d` style arguments, and `$variables`.
- Regular expressions which behave like ICU's, since that is what `MATCHES` uses.
- [Taking a predicate apart or building one from parts](#predicates-from-parts), with `NSComparisonPredicate`, `NSCompoundPredicate` and `NSExpression`.
- Storing a predicate in one language and loading it in another.

## What doesn't

- The data has to look like a plist or JSON: strings, numbers, booleans, dates, data, arrays, sets and dictionaries. It can't read properties from arbitrary objects.
- `UTI-CONFORMS-TO` doesn't parse. `UTI-EQUALS` does.
- `FUNCTION` works with `valueForKeyPath:`, `valueForKey:` and [19 methods](#calling-a-method). Anything else would call an Objective-C method.

[Differences from Apple](differences.md) has the full list.

## Arguments and variables

A format string can have placeholders which are filled in when you make the predicate, and `$variables` which you give each time you evaluate it. Here is the same program in each language. It prints `Ana true`, `amir false` and `Ben false`, on a line each (Python prints `True` and `False`).

Python:

```python
from moof.foundation import KeyPath, NSPredicate

adults = NSPredicate.predicate_with_format("%K >= %@ AND name BEGINSWITH[c] $prefix", KeyPath("age"), 18)

people = [{"name": "Ana", "age": 34}, {"name": "amir", "age": 12}, {"name": "Ben", "age": 51}]
for person in people:
    print(person["name"], adults.evaluate_with_object(person, {"prefix": "a"}))
```

JavaScript:

```js
import { NSPredicate, keyPath } from "@keeleysam/moof/foundation";

const adults = NSPredicate.predicateWithFormat("%K >= %@ AND name BEGINSWITH[c] $prefix", [keyPath("age"), 18]);

const people = [{ name: "Ana", age: 34 }, { name: "amir", age: 12 }, { name: "Ben", age: 51 }];
for (const person of people) {
  console.log(person.name, adults.evaluateWithObject(person, { prefix: "a" }));
}
```

Go:

```go
adults, err := foundation.PredicateWithFormat("%K >= %@ AND name BEGINSWITH[c] $prefix", foundation.KeyPath("age"), 18)
if err != nil {
	log.Fatal(err)
}

people := []map[string]any{{"name": "Ana", "age": 34}, {"name": "amir", "age": 12}, {"name": "Ben", "age": 51}}
for _, person := range people {
	ok, err := adults.EvaluateWithObject(person, map[string]any{"prefix": "a"})
	if err != nil {
		log.Fatal(err)
	}
	fmt.Println(person["name"], ok)
}
```

Java:

```java
NSPredicate adults = NSPredicate.predicateWithFormat("%K >= %@ AND name BEGINSWITH[c] $prefix", List.of(new KeyPath("age"), 18));

List<Map<String, Object>> people = List.of(Map.of("name", "Ana", "age", 34), Map.of("name", "amir", "age", 12), Map.of("name", "Ben", "age", 51));
for (Map<String, Object> person : people) {
  System.out.println(person.get("name") + " " + adults.evaluateWithObject(person, Map.of("prefix", "a")));
}
```

Swift:

```swift
import NSPredicateFormat

let adults = try CompiledPredicate(format: "%K >= %@ AND name BEGINSWITH[c] $prefix", "age", 18)

let people: [[String: Any]] = [["name": "Ana", "age": 34], ["name": "amir", "age": 12], ["name": "Ben", "age": 51]]
for person in people {
    print(person["name"]!, try adults.evaluate(with: person, substitutionVariables: ["prefix": "a"]))
}
```

Rust:

```rust
use moof::foundation::{NSPredicate, PredicateArgument, ReleaseRequest, Value, Variables};

let adults = NSPredicate::predicate_with_format(
    "%K >= %@ AND name BEGINSWITH[c] $prefix",
    &[PredicateArgument::KeyPath("age".into()), PredicateArgument::Value(Value::Int(18))],
    &ReleaseRequest::LatestStable,
)?;
let variables = Variables::from([("prefix".into(), Value::String("a".into()))]);

for (name, age) in [("Ana", 34), ("amir", 12), ("Ben", 51)] {
    let person = Value::Dictionary([("name".into(), Value::String(name.into())), ("age".into(), Value::Int(age))].into());
    println!("{name} {}", adults.evaluate_with_object(&person, &variables)?);
}
```

`%K` is a key path and `%@` is any value. The printf specifiers such as `%d`, `%ld`, `%f` and `%s` work too, but they are the same as `%@`: the value is used as it is, whatever type the letter says. A width or precision such as `%.1f` is a syntax error. For `%K` you can pass either your language's key path type or a plain string.

You can also use a predicate directly as a filter: `filter(adults, people)` in Python, or `people.filter(adults.evaluateWithObject)` in JavaScript. This only works for predicates without variables.

## Method names

Everything Apple's API has keeps Apple's name, written the way your language writes names. In Swift the class is `CompiledPredicate`, since `NSPredicate` is already taken by Foundation.

| NSPredicate | Python, Ruby, Perl, Rust | JavaScript, Java, PHP | Go | Swift `CompiledPredicate` |
| --- | --- | --- | --- | --- |
| `predicateWithFormat:argumentArray:` | `predicate_with_format` | `predicateWithFormat` | `PredicateWithFormat` | `init(format:_:)`, `init(format:argumentArray:)` |
| `predicateWithValue:` | `predicate_with_value` | `predicateWithValue` | `PredicateWithValue` | `init(value:)` |
| `evaluateWithObject:substitutionVariables:` | `evaluate_with_object` | `evaluateWithObject` | `EvaluateWithObject` | `evaluate(with:substitutionVariables:)` |
| `predicateWithSubstitutionVariables:` | `predicate_with_substitution_variables` | `predicateWithSubstitutionVariables` | `PredicateWithSubstitutionVariables` | `withSubstitutionVariables(_:)` |
| `isEqual:` | `is_equal` | `isEqual` | `IsEqual` | `isEqual(to:)` |
| [`predicateFormat`](#the-text-of-a-predicate) | `predicate_format` | `predicateFormat`, `predicateFormat()` | `PredicateFormat()` | `predicateFormat` |
| `description` of an `NSPredicate`, which is what printing one gives | `str(p)`, Rust `p.predicate_format()` | `String(p)`, `p.toString()` | `p.String()` | `description` in [the drop-in](swift.md#nspredicate-on-linux-and-windows) |
| `description` of an `NSExpression` | `str(e)`, Rust `e.description()` | `String(e)`, `e.toString()` | `e.String()` | none, but [the drop-in](swift.md#nspredicate-on-linux-and-windows) has `description` |

What Apple doesn't have, such as batches and storing predicates, is in [Beyond Apple's API](beyond-apple.md).

## Values

NSPredicate treats whole numbers and reals differently, so `7 / 2` is 3 and `7.0 / 2` is 3.5. How your number types map to those depends on the language:

- **Python and Java**: integer types are whole numbers and floating point types are reals. Dates are a `datetime` with a time zone in Python and an `Instant` in Java.
- **JavaScript**: 7 and 7.0 are the same number, so whole numbers are always integers. Use `real(7)` if you need a real, and a `bigint` for integers beyond 2^53.
- **Go**: integer and float types are what they look like. `json.Unmarshal` makes every number a `float64` though, so if your object comes from JSON either use `json.Decoder.UseNumber` or pass the text as a `json.RawMessage`. A `json.Number` with no fraction or exponent is an integer, unless it doesn't fit an `int64`, in which case it becomes a real. A slice of bytes, or of a named byte type such as `[]Level`, is data. Structs other than `time.Time` are an error.
- **Swift**: integer types are whole numbers, and floating point types and `Decimal` are reals. Foundation's classes such as `NSNumber` and `NSDictionary` work as well. [Swift](swift.md) covers using your own types.
- **Rust**: you build a `Value`, where `Int` and `Real` are separate.

An integer from 2^63 up, or below -2^63, can't be passed in as an argument, a variable or part of an object. It is an error in Python, Go and Java, and so is a `bigint` like that in JavaScript (a plain number that large is a real there). A Mac takes the ones up to 2^64-1 as unsigned integers, so if a real is close enough, pass that.

A key which isn't in a dictionary is nil, so `missing == nil` is true and `missing > 3` is false.

Dates can be in the years 0000 to 9999, and are kept to the nanosecond. A Python `datetime` has no year 0, so you get a `ValueError` if you read a constant like that, but the predicate still works. When they are compared or added to they are treated as a double of seconds, the same as `NSDate` does.

### Sets

A set is a value of its own, as in NSPredicate. `ANY`, `IN` and `@count` work on it, and `s.k` is the set of what the items have under `k`. It is never equal to a list, and braces in a format make a list, so `s == {1, 2}` is false for a set. Pass a set as an argument instead: `s == %@`.

```python
from moof.foundation import NSExpression, NSPredicate

p = NSPredicate.predicate_with_format("ANY tags == 'lab' AND tags.@count == 2")
print(p({"tags": {"lab", "test"}}))  # True

p = NSPredicate.predicate_with_format("tags == %@", {"test", "lab"})
print(p({"tags": {"lab", "test"}}), p({"tags": ["lab", "test"]}))  # True False

tags = NSExpression.expression_with_format("tags")
print(tags.expression_value_with_object({"tags": {"test", "lab"}}))  # NSSet(['lab', 'test'])
```

| Language | Is read as a set | A set comes back as |
| --- | --- | --- |
| Python | `set`, `frozenset` and any other `collections.abc.Set`, such as `dict.keys()` | `NSSet` |
| JavaScript | `Set` | `Set` |
| Java | `java.util.Set`, such as `map.keySet()` | an unmodifiable `Set` |
| Go | `NSSet`, and a map with `struct{}` values, such as `map[string]struct{}` | `NSSet` |
| Ruby | `Set` | |
| Perl, PHP | `NSSet` | |
| Rust | `Value::Set` | `Value::Set` |
| [Swift](swift.md#sets) | `Set`, `NSSet` and `NSCountedSet` | `Set<AnyHashable>`, and `NSSet` from an `NSExpression` |
| [C and JSON](beyond-apple.md#c-and-raw-json) | `{"set": [1, 2]}` | the same |

`UNION`, `INTERSECT` and `MINUS` make a new set of what is on their two sides. Either side can be a set or a list, and a dictionary on the right stands for its values. They need macOS 10.5. `(wanted MINUS tags).@count == 0` says that nothing you want is missing. The parentheses matter, because `wanted MINUS tags.@count` counts `tags` first, and that raises an exception.

The order of the items you give makes no difference, and predicates and expressions with the same sets are equal, with the same hash. A set that an evaluation gives back has its items in the library's order, which [isn't a Mac's](differences.md). A constant of an expression that you made has them as you gave them. Don't rely on the order of either.

- **Python:** `NSSet` is read-only, and is equal to a `set` with the same items. Unlike a `set` it can hold dictionaries and lists, so every set comes back as one. The keys of a dictionary have Python's own operators, so `d.keys() - n`, `|`, `&` and `^` raise `TypeError` where `n` holds a dictionary or a list. Write `NSSet(d.keys()) - n`. 1, 1.0 and `True` are one item to Python, also in an `NSSet` that you make, so on 10.4 to 10.6, which tell some of them apart, `@count` can be lower than on a Mac.
- **JavaScript:** `has` compares objects by identity, and a real, a date, data, a list, a dictionary and a set are objects. So for a real 1.5 that came back, `s.has(1.5)` is false. Write `[...s].some((x) => x instanceof Real && x.value === 1.5)`.
- **Java:** an integer comes back as a `Long`, so write `s.contains(1L)`, as `s.contains(1)` is false. A `byte[]` is compared by identity, so write `s.stream().anyMatch(x -> x instanceof byte[] b && Arrays.equals(b, data))`.
- **Swift:** a `Set<AnyHashable>` has only one of 1 and 1.0. An `NSOrderedSet` is an array to the library, and [some questions about one](swift.md#nsorderedset) end with a message.
- **Go:** an `NSSet` is a slice, so `reflect.DeepEqual` goes by the order. Compare two with `a.Equal(b)`, which goes by the rule for constants, so 1 and 1.0 are two different items. `==` in a predicate goes by Apple's rule, which has them as equal. A `map[string]bool` is a dictionary, not a set, so `'a' IN s` is false for `{"a": true}`. A named slice type of your own, such as `type Tags []string`, is a list. Convert it to `NSSet` or use a map with `struct{}` values.

### Keys from an expression

If you only know which key to read when you evaluate the predicate, put a variable after the dot: `settings.$name == 1` reads the key that `$name` has. It can be any expression, such as `settings.(names[0])` or `settings.lowercase(name)`, and its value can also be a whole key path like `wifi.enabled`. A value that isn't a string is the error `key-path-not-text`.

Two things to know, which are the same on a Mac:

- `a.(b)` and `a.(b.c)` are `a.b` and `a.b.c`, and don't read the key from `b`. If that is what you want, write `FUNCTION(a, 'valueForKeyPath:', b)`.
- The text of `a.(1 + 1)` is `a.1 + 1`, without the parentheses, so don't parse a `predicateFormat` with one of these again. `canonicalFormat` has them.

### Items of a list

`apps[0]` is the first item of a list. `[FIRST]` and `[LAST]` are the first and the last one, and `[SIZE]` is how many there are. The brackets can have any expression in them, such as `versions[$i + 1]`. The fraction of a number is cut off, and a number that is negative or past the end is an error. On a dictionary it is a key, so `disk[$name]` reads the key that `$name` has, and `[FIRST]` and `[LAST]` are values, in the order of the keys. A set has no first item, so `tags[0]` is nil.

### Joining what the items have

| Key path | What it gives |
| --- | --- |
| `apps.@unionOfObjects.version` | The `version` of each app, as a list |
| `apps.@unionOfArrays.tags` | What is in the `tags` of all apps, as one list |
| `apps.@unionOfSets.tags` | The same if `tags` is a set |

`@distinctUnionOfObjects`, `@distinctUnionOfArrays` and `@distinctUnionOfSets` leave out what is there twice. Everything after the operator is the key it reads, so `apps.@distinctUnionOfArrays.tags.@count` is an error. Write `count:(apps.@distinctUnionOfArrays.tags)`. If one of the `tags` is a dictionary, `@unionOfArrays` and `@distinctUnionOfArrays` take its keys and `@unionOfSets` takes its values.

This uses a subscript and one of these operators, and prints `true` (`True` in Python).

Python:

```python
from moof.foundation import NSPredicate

p = NSPredicate.predicate_with_format("apps[$i + 1].name == 'Slack' AND count:(apps.@distinctUnionOfArrays.tags) == 3")
mac = {"apps": [{"name": "Zoom", "tags": ["work", "video"]}, {"name": "Slack", "tags": ["work", "chat"]}]}
print(p.evaluate_with_object(mac, {"i": 0}))  # True
```

JavaScript:

```js
import { NSPredicate } from "@keeleysam/moof/foundation";

const p = NSPredicate.predicateWithFormat("apps[$i + 1].name == 'Slack' AND count:(apps.@distinctUnionOfArrays.tags) == 3");
const mac = { apps: [{ name: "Zoom", tags: ["work", "video"] }, { name: "Slack", tags: ["work", "chat"] }] };
console.log(p.evaluateWithObject(mac, { i: 0 }));  // true
```

Go:

```go
package main

import (
	"fmt"
	"log"

	"github.com/keeleysam/moof/foundation"
)

func main() {
	p, err := foundation.PredicateWithFormat("apps[$i + 1].name == 'Slack' AND count:(apps.@distinctUnionOfArrays.tags) == 3")
	if err != nil {
		log.Fatal(err)
	}
	mac := map[string]any{"apps": []map[string]any{{"name": "Zoom", "tags": []string{"work", "video"}}, {"name": "Slack", "tags": []string{"work", "chat"}}}}
	ok, err := p.EvaluateWithObject(mac, map[string]any{"i": 0})
	if err != nil {
		log.Fatal(err)
	}
	fmt.Println(ok) // true
}
```

Java:

```java
import java.util.List;
import java.util.Map;
import net.keeley.moof.foundation.NSPredicate;

public class Demo {
  public static void main(String[] args) {
    NSPredicate p = NSPredicate.predicateWithFormat("apps[$i + 1].name == 'Slack' AND count:(apps.@distinctUnionOfArrays.tags) == 3");
    Map<String, Object> mac = Map.of("apps", List.of(Map.of("name", "Zoom", "tags", List.of("work", "video")), Map.of("name", "Slack", "tags", List.of("work", "chat"))));
    System.out.println(p.evaluateWithObject(mac, Map.of("i", 0)));  // true
  }
}
```

Swift:

```swift
import NSPredicateFormat

let p = try CompiledPredicate(format: "apps[$i + 1].name == 'Slack' AND count:(apps.@distinctUnionOfArrays.tags) == 3")
let mac: [String: Any] = ["apps": [["name": "Zoom", "tags": ["work", "video"]], ["name": "Slack", "tags": ["work", "chat"]]]]
print(try p.evaluate(with: mac, substitutionVariables: ["i": 0]))  // true
```

Rust:

```rust
use moof::foundation::{NSPredicate, ReleaseRequest, Value, Variables};

let p = NSPredicate::predicate_with_format(
    "apps[$i + 1].name == 'Slack' AND count:(apps.@distinctUnionOfArrays.tags) == 3",
    &[],
    &ReleaseRequest::LatestStable,
)?;
let text = |s: &str| Value::String(s.into());
let app = |name: &str, tags: [&str; 2]| Value::Dictionary([("name".into(), text(name)), ("tags".into(), Value::Array(tags.map(text).into()))].into());
let mac = Value::Dictionary([("apps".into(), Value::Array(vec![app("Zoom", ["work", "video"]), app("Slack", ["work", "chat"])]))].into());
println!("{}", p.evaluate_with_object(&mac, &Variables::from([("i".into(), Value::Int(0))]))?); // true
```

### Keys which are words of the format

`size`, `first` and `last` aren't keys in a format string. NSPredicate reads each of them as a symbol, the one in `list[SIZE]`, in any case. So if your objects have a key `size`, `size == 10` is false for all of them, and `size > 5` raises an exception. To read the key, put a `#` before it:

```python
from moof.foundation import PredicateEvaluationError, KeyPath, NSPredicate

disk = {"size": 10, "volume": {"size": 4}}
print(NSPredicate.predicate_with_format("size == 10").evaluate_with_object(disk))  # False
print(NSPredicate.predicate_with_format("#size == 10 AND volume.#size == 4").evaluate_with_object(disk))  # True
print(NSPredicate.predicate_with_format("%K > 5", KeyPath("size")).evaluate_with_object(disk))  # True
try:
    NSPredicate.predicate_with_format("size > 5").evaluate_with_object(disk)
except PredicateEvaluationError as e:
    print(e.code)  # word-not-a-key
```

`%K` and `volume['size']` work too, and so does a key path in a predicate that you [build from parts](#predicates-from-parts).

After a dot the same is true of `true`, `yes`, `false`, `no`, `nil` and `null`, which are constants there. So `volume.size == 4` and `settings.yes == 1` are errors, though both are nil if `volume` or `settings` isn't there. `volume.nil` is nil, whatever is in the dictionary.

A predicate that has one of these words where a key could be has the [warning](#warnings) `bare-word`.

Other reserved words, such as `in` or `any`, are a syntax error unless they have a `#`.

### A value that depends on a predicate

`TERNARY(ram > 8, 'big', 'small')` is `'big'` where `ram > 8` is true, and `'small'` otherwise. The first part is any predicate, and the other two are any expressions. Only the one which is picked is evaluated, so `TERNARY(count == 0, 0, total / count)` never divides by zero. It needs macOS 10.6. Before that `TERNARY` was a key like any other.

### The bits of a number

`flags & 4 == 4` is true where that bit of `flags` is set, and `|`, `^`, `<<`, `>>` and `~` work too. They come before `==`, unlike in C, and after `+` and `-`. The ones between two numbers go from left to right without one coming before another, so `a | b & c` is `(a | b) & c`. They need macOS 10.6, and are another way to write functions such as `bitwiseAnd:with:`. A fraction is cut off, and a number past 64 bits becomes the largest or the smallest whole number, as on Apple silicon. On an Intel Mac it is always the smallest.

### Types of files

`type UTI-EQUALS 'public.jpeg'` is true if both are the same type, whatever the case of the letters is. Accents and full-width letters do count. It needs macOS 10.10, and takes no options in brackets. If one side is nil or null it's false, and anything else that isn't a string is an error. `UTI-CONFORMS-TO` needs Apple's list of all types, so it doesn't parse.

Apple's headers have no name for this operator. When you [take a predicate apart](#predicates-from-parts), its `predicateOperatorType` is the number 1100, which is what an archive on a Mac has, and you can build one with that number too. On a Mac asking for it, or building one, raises an exception.

### Text without case, accents and width

`canonical:(name) == 'ete a'` is true for `Été a` and for `ＥＴＥ　a`. The function needs macOS 10.15 and a string, and Apple doesn't document it. Letters that stand for several are written out, so `ß` is `ss` and `ﬁ` is `fi`.

### Setting a variable

`$x := a + 1` has the value of `a + 1`, and what is evaluated after it can read that as `$x`. So `($t := price * count) > 100 AND $t < 200` only multiplies once. A predicate is evaluated from left to right, and `AND`, `OR` and `TERNARY` skip what doesn't matter for the answer. A variable that is set in a part that was skipped isn't set, and if you didn't pass in a value for it either, reading it is an error. So is setting one to nil. A variable you passed in has your value again the next time you evaluate. On 10.4 `:=` has a value but doesn't set anything. There is [a limit](limits.md#memory) on how large the values can be.

### Properties

Key paths can read some of the properties that Foundation's own classes have, such as `name.length > 3` or `version.intValue >= 14`. They give what Foundation gives, including the odd parts: `length` counts UTF-16 units, and the `intValue` of `'12 GB'` is 12.

| Value | Properties |
| --- | --- |
| String | `length`, `uppercaseString`, `lowercaseString`, `capitalizedString`, `intValue`, `integerValue`, `longLongValue`, `floatValue`, `doubleValue`, `boolValue`, `description`, `stringByRemovingPercentEncoding` |
| String with a path in it | `lastPathComponent`, `pathExtension`, `stringByDeletingLastPathComponent`, `stringByDeletingPathExtension`, `pathComponents`, `isAbsolutePath` |
| Number or boolean | `charValue`, `shortValue`, `intValue`, `longValue`, `longLongValue`, `integerValue`, the unsigned version of each such as `unsignedIntValue`, `floatValue`, `doubleValue`, `boolValue`, `stringValue`, `description` |
| Date | `timeIntervalSinceReferenceDate`, `timeIntervalSince1970`, `timeIntervalSinceNow`, `description` |
| Data | `length`, `base64Encoding`, `description` |

`path.lastPathComponent == 'Slack.app'` compares the name of a file, and `lastSeen.timeIntervalSinceNow > -3600` is true for the last hour. The ones for paths only look at the text and never at the disk.

On an array you get the property of each item, and on nil you get nil. The first and the last item of an array are `apps.@firstObject` and `apps.@lastObject`. `tags.@allObjects` is a set as a list, and `disk.@allKeys` and `disk.@allValues` are the keys and the values of a dictionary. These have to be at the end of the key path. Write `apps[LAST].name` to go on from there. The items and keys are sorted, where a Mac has them in the order of its hash table. A dictionary only has its own keys, so `d.length` is whatever is stored under `length`. Anything else is the error `key-of-value`. The real NSPredicate can call any method which takes no arguments, such as `hash`, and those don't work here.

A `charValue` and a `boolValue` can be compared, but `a.charValue + 1` is an error. On a Mac they are the kind of number that a boolean is, and since 10.7 arithmetic doesn't take those.

### Calling a method

`FUNCTION(name, 'uppercaseString')` calls the method `uppercaseString` of `name`. It works with these, and with `valueForKey:` and `valueForKeyPath:`, which take [a key](#keys-from-an-expression):

- `uppercaseString`, `lowercaseString`, `capitalizedString`, `stringByRemovingPercentEncoding`, and the properties for paths but `isAbsolutePath`, on a string
- `stringValue` on a number, and `base64Encoding` on data
- `firstObject`, `lastObject`, `anyObject`, `allObjects`, `allKeys` and `allValues` on a list, a set or a dictionary that has them
- `description` and `self` on anything

On nil you get nil. A list is asked itself and not its items, so `FUNCTION(names, 'uppercaseString')` is an error where `names.uppercaseString` has each name in capitals. A format with a method that gives a number and not an object, such as `length`, doesn't parse here. Use `name.length` for those. Any other method is the error `function-not-run`.

### Text from other values

`CAST(version, 'NSString')` is the text of a number, a date, data, a list or a dictionary, as a Mac writes it: `CAST(1.5, 'NSString')` is `1.5` and `CAST(now(), 'NSString')` begins with the year. A list is written over several lines, so for `{1, 2}` it is

```
(
    1,
    2
)
```

The form of a list, of data and of some dates isn't the same in every release. This is what `description` gives too. A dictionary has its keys in order, as on a Mac. A set with several items is an error, because their order there is the one of a hash table.

`CAST(d, 'NSDecimalNumber')` of a date is its year. It is the number that the text of the date begins with.

`CAST(text, 'NSDate')` reads text such as `2013-01-02 00:00:00 +0000`, also with `GMT` for the time zone, and `2013-01-02T00:00:00Z`. As on a Mac, only the years 0100 to 4000 are what they say. A later year gives nil. A year below 0100 is taken for one with two digits: 0032 to 0099 are 1932 to 1999, 0013 to 0031 give nil, and 0001 to 0012 is taken for the month, so `0003-04-05` is March 4, 2005.

## Things that surprise people

These are all how the real NSPredicate works, so the library does the same:

- Version numbers compare as text, so `"10.10" > "10.9"` is false. `[n]` doesn't help, since it means the strings are already normalized and not that they are numbers.
- `MATCHES` has to match the whole string. Use `".*abc.*"` to find something in the middle.
- Inside of a `SUBQUERY`, only the variable is the item. In `SUBQUERY(machines, $m, ram > 4)` the `ram` is read from the outer object, so you have to write `$m.ram`.
- `ALL` and `NONE` are true for an empty or missing list.
- `CONTAINS`, `BEGINSWITH` and `ENDSWITH` find whole characters. If the text has an `é` which is stored as an `e` and a combining accent, then `CONTAINS "e"` doesn't find it, but `CONTAINS[d] "e"` does.
- With `[c]`, `ß` is the same as `SS`.
- `size == 10` is always false, because `size` isn't a key there. Write [`#size == 10`](#keys-which-are-words-of-the-format).
- `a.b[0]` isn't the first item of `a.b`. It takes `b[0]` from the outer object and reads the text in there as a key of `a`, so it usually raises. Write `(a.b)[0]`.
- `@sum`, `@avg`, `@min` and `@max` leave out an item that doesn't have the key, though `@avg` still counts it. But if the key is there with a null in it, `@sum` and `@avg` raise, and so do the other two unless that null is all there is.
- `@sum` and `@avg` add decimal numbers, so with the prices 0.1 and 0.2 `items.@sum.price == 0.3` is true, even though `0.1 + 0.2 == 0.3` isn't. They read text as a number too, and text that isn't one makes `@avg` raise. Adding numbers with a fraction takes about 12 times as long as adding whole ones, which is 2 milliseconds for 10,000 of them.
- `a.b` reads the key `a.b` if the dictionary has one with that name, and only otherwise the `b` in `a`. In a list of dictionaries `items.a.b` always reads the `b` in each `a`.

## Setting the time

`now()` in a predicate is the current time. For tests you will usually want to set it:

| Language | How to set `now()` |
| --- | --- |
| Python | `p.evaluate_with_object(object, now=when)` |
| JavaScript | `p.evaluateWithObject(object, variables, { now: when })` |
| Go | `p.EvaluateDetailed(object, foundation.EvalOptions{Now: when})` |
| Java | `p.evaluateDetailed(object, EvalOptions.builder().now(when).build())` |
| Swift | `p.evaluate(with: object, now: when)` |
| Ruby | `p.evaluate_with_object(object, variables, when)` |
| Perl | `$p->evaluate_with_object($object, $variables, now => $when)` |
| PHP | `$p->evaluateWithObject($object, now: $when)` |
| Rust | `p.evaluate_detailed(&object, &variables, Some(when))` |

## Setting random numbers

`random()` in a predicate is a random number from 0 up to but not including 1, and `randomn:(6)` is a random whole number from 0 to 5. They are different each time they are evaluated, also for each item of a `SUBQUERY`, so `SUBQUERY(items, $i, random() < 0.1)` picks about a tenth of the items.

For tests you can set the seed, which is a whole number from 0 to 2^64 - 1. With the same seed the same predicate gets the same numbers each time, in every language. They aren't the numbers that a Mac gives, since you can't set the seed there.

| Language | How to set the seed |
| --- | --- |
| Python | `p.evaluate_with_object(object, random=42)` |
| JavaScript | `p.evaluateWithObject(object, variables, { random: 42 })` |
| Go | `p.EvaluateDetailed(object, foundation.EvalOptions{Random: foundation.Seed(42)})` |
| Java | `p.evaluateDetailed(object, EvalOptions.builder().random(42).build())` |
| Swift | `p.evaluate(with: object, random: 42)` |
| Ruby | `p.evaluate_with_object(object, variables, nil, 42)` |
| Perl | `$p->evaluate_with_object($object, $variables, random => 42)` |
| PHP | `$p->evaluateWithObject($object, random: 42)`, up to 2^63 - 1 |
| Rust | `p.evaluate_detailed(&object, &variables, EvaluationInputs { now: None, random: Some(42) })` |

With `evaluateMany` and `evaluateAll` each object or predicate gets numbers of its own from the seed. Each gets the seed plus its place in the batch, so batches with the seeds 1 and 2 have nearly the same numbers, moved by one. Give batches seeds that are at least as far apart as the batch is long.

`randomn:` divides a random number by the one you give and takes the remainder, as on a Mac. So a negative number gives the same as its positive, `randomn:(5.9)` gives 0 to 4, and with 0 or null you get a whole number from 0 to 2147483647. Don't use either of them for secrets, because the numbers can be guessed.

## Filling in variables permanently

`predicateWithSubstitutionVariables` gives you a new predicate with the values written in. Variables you leave out stay, and you can give them a value when you evaluate or by filling them in later.

Only the variable changes. `-$b` still raises an error if `b` is a boolean, although `-TRUE` written in a format is -1, and this is what NSPredicate does too.

Mac OS X 10.4 through 10.6 leave every variable inside of a `SUBQUERY` alone, so if you pick one of those releases you still have to pass those when you evaluate. 10.4 also refuses to leave a variable out.

## Errors

There are two kinds of errors from a predicate: it couldn't be made, or it couldn't give an answer for this object. The second is where NSPredicate would raise an exception, for example with `name > 3` when `name` is a string.

| Language | Can't be made | Can't answer | The value you passed can't be used | The library itself failed | A regular expression or a comparison of strings |
| --- | --- | --- | --- | --- | --- |
| Python | `PredicateParseError` | `PredicateEvaluationError` | `TypeError`, `ValueError`, `OverflowError` | `RuntimeError` | `FoundationError` |
| JavaScript | `PredicateParseError` | `PredicateEvaluationError` | `TypeError`, `RangeError` | `Error` | `FoundationError` |
| Go | `*foundation.Error` | `*foundation.Error` | an error which says where the value is | `ErrTrapped`, `ErrRequestTooLarge`, `ErrEngineClosed` | `*foundation.Error` |
| Java | `PredicateFormatException` | `PredicateEvaluationException` | `IllegalArgumentException` | `LibraryException` | `StringException` |
| Swift | `CompiledPredicate.Error` | `CompiledPredicate.Error` with the phase `.evaluate` | `CompiledPredicate.ValueError` | the process ends | not here |
| Ruby | `PredicateParseError` | `PredicateEvaluationError` | `TypeError`, `ArgumentError`, `RangeError` | `RuntimeError` | `FoundationError` |
| Perl | `PredicateParseError` | `PredicateEvaluationError` | dies with a text | dies with a text | `FoundationError` |
| PHP | `PredicateParseException` | `PredicateEvaluationException` | `TypeError`, `InvalidArgumentException` | `RuntimeException` | `FoundationException` |
| Rust | `PredicateCompileError` | `PredicateEvaluationError` | | panic | `FoundationError` |

Python's, JavaScript's and Ruby's two errors for a predicate are a `PredicateError`, which is a `FoundationError`, so catching `FoundationError` catches all of them. In Java they are all a `FoundationException`. [Invalid patterns](regular-expressions.md#invalid-patterns) has an example for a regular expression.

In Java both of the first two are a `PredicateErrorException`, which has the `error()` and `warnings()`, so one `catch` can take either.

In Python, JavaScript, Go and Java the error for a value that can't be used says where it is, such as `object["a"][0]`.

An error has a `code` which won't change, a `message` for people, a `phase` (`request`, `release`, `parse`, `evaluate` or `internal`), and a `position` if it is a syntax error. Rust's `PredicateEvaluationError` only has the code and the message. All of the codes are in [`spec/foundation/messages.yml`](../spec/foundation/messages.yml).

```python
from moof.foundation import PredicateEvaluationError, NSPredicate, PredicateParseError

try:
    NSPredicate.predicate_with_format("age >=")
except PredicateParseError as e:
    print(e.code, e.phase, e.position)  # expected-value parse 6

p = NSPredicate.predicate_with_format("name BEGINSWITH 'a'")
try:
    p.evaluate_with_object({"name": 5})
except PredicateEvaluationError as e:
    print(e.code)  # string-operator-types
```

The position counts Unicode code points from 0. The exception is JavaScript's `PredicateError`, which counts UTF-16 units so that you can use it as an index into the string.

In Go, `errors.As` gives you the `*foundation.Error`, and `errors.Is` works with constants such as `ErrReleaseDoesntParse`. In Java the code is `e.error().code()`.

You can also get a `PredicateParseError` or `PredicateFormatException` while evaluating, if the object is [nested too deeply](limits.md#nesting) or a stored predicate turns out to be damaged.

## Warnings

Sometimes the library can give an answer but can't be sure that it is the one the macOS release you picked would give, or that the predicate says what you meant. Evaluating normally only returns the answer, so use `evaluateDetailed` (`evaluate_detailed` in Python and Rust, `EvaluateDetailed` in Go) if you want the warnings too. It also returns an error instead of throwing it. In Go and Java the value is false when there is an error, so look at the error first.

```python
from moof.foundation import NSPredicate

p = NSPredicate.predicate_with_format("age < 1", release="15.5")
got = p.evaluate_detailed({"age": 0})
print(got.result, got.error, [w.code for w in got.warnings])  # True None ['release-not-recorded']
```

In this case macOS 15.5 wasn't recorded, so the answer is from 15.4. These are the ones you can get:

| Code | What it means |
| --- | --- |
| `bare-word` | The predicate has `size`, `first` or `last` outside of `[...]`, or a word such as `true` or `nil` after a dot. NSPredicate doesn't read those as keys, so if you have a key with that name [put a `#` before it](#keys-which-are-words-of-the-format). |
| `not-ignores-predicates` | The predicate was [built from parts](#predicates-from-parts) and has a `NOT` with several predicates in it. It only looks at the first one, as on a Mac. The message says how many there are. |
| `release-not-recorded` | The answer is from the newest recorded release before the one you asked for. |
| `release-older-than-recordings` | You asked for a 10.4 release before 10.4.11, so the answer is from 10.4.11. |
| `release-rule-unconfirmed` | Part of the answer depends on a rule for this release which the recordings don't fully pin down. The message names the rule in [`spec/foundation/nspredicate/apple-version-differences.yml`](../spec/foundation/nspredicate/apple-version-differences.yml). |
| `substitution-unconfirmed` | A null was filled in permanently on 10.4, where that isn't the same as writing `nil`. |

The ones about how the predicate was made are also on the predicate itself, as `warnings`.

In Go the error is `PredicateResult.Error`, and the second return value is nil unless the engine failed or a value couldn't be used.

## The text of a predicate

`predicateFormat` is the text that a Mac has for a predicate, on the release that the predicate behaves as. It is the same for all but about 1 in 330 of the recorded texts, and [the rest are listed](testing.md#known-differences). For example:

```python
from moof.foundation import NSPredicate

p = NSPredicate.predicate_with_format('SELF.a==1 && b IN {1,2} && NOT name BEGINSWITH[c] "a"')
print(p.predicate_format)  # a == 1 AND b IN {1, 2} AND (NOT name BEGINSWITH[c] "a")

old = NSPredicate.predicate_with_format('a CONTAINS "x"', release="10.4.11")
print(old.predicate_format)  # "x" IN a
```

It works for a predicate that you built or filled variables into, and for each predicate inside of another one. It can't always be parsed back, and it can also be read as another predicate, just as on a Mac, because Apple leaves out parentheses that are needed. `3 IN (a MINUS (b UNION c))` is written as `3 IN a MINUS b UNION c`, which means `3 IN ((a MINUS b) UNION c)`. With `{1, 2}`, `{2}` and `{2, 3}` the first is false and the second is true. There is no warning for that. So if you want to make the predicate again, [store it](beyond-apple.md#storing-a-predicate) or use the [standard form](beyond-apple.md#printing-a-predicate).

Printing a predicate gives this text too, as `%@` does on a Mac: `str(p)` in Python, `p.String()` in Go and `toString()` in JavaScript and Java. Python's `repr` has it along with the class and the release. Printing doesn't raise, so a predicate that has no text prints what is wrong with it. When you want text that makes the same predicate again, for a config file or a cache, use [`canonicalFormat`](beyond-apple.md#printing-a-predicate).

In Go, `PredicateFormat()` is empty for such a predicate, and `PredicateFormatWarnings()` is nil. `engine.PredicateFormat(ctx, p)` gives the text, the warnings and the error that says why, with your context and on your own engine.

`predicateFormatWarnings` (`predicate_format_warnings` in Python and Rust, `PredicateFormatWarnings()` in Go, a method in Java) says if the text may not be the one a Mac has. It is usually empty:

| Code | What it means |
| --- | --- |
| `text-unconfirmed` | No recording shows that a Mac writes this part of it that way. A dictionary with more than one key has this, since a Mac writes the keys in the order of a hash table. |
| `text-differs` | A Mac is known to have another text. For example, a nil that was passed in as an argument is written `<null>` there and `nil` here, and the items of a set are in another order. |

All of the cases are in [`spec/foundation/wire.md`](../spec/foundation/wire.md#apples-text).

An `NSExpression` has the same member for its `description`, so `expression_with_format("%@", None)`, which prints as `nil` where a Mac has `<null>`, says `text-differs`.

A predicate that is made from others keeps their `text-differs`: a compound of them, one that is built from their expressions, and what you get from `with_release` or by filling in variables. A predicate inside of another one has the `text-differs` of the whole one too, because there is no way to tell which part it is about.

Some of this isn't kept or shown:

- The warnings that came from the parts don't survive storing. A predicate that was built from others, or taken out of another one, and then stored (as JSON, bytes or a pickle) and loaded again has none of them.
- A 32-bit float (`float32` in Go, `float` in Java, `Float` with `CompiledPredicate`) is kept as the double nearest to it, so the text has the digits of the double: 0.1 is written `0.1000000014901161`, where a Mac writes `0.1`. There is no warning, since the library only sees the double. It is evaluated as on a Mac. [The Swift drop-in](swift.md#nspredicate-on-linux-and-windows) writes it as a Mac does.

## Predicates from parts

You can also take a predicate apart, or build one without a format string, with the same classes that Apple has for it.

A predicate you make from a format string is a `NSComparisonPredicate` or a `NSCompoundPredicate`, so you can look at what is in it:

```python
from moof.foundation import NSPredicate

p = NSPredicate.predicate_with_format('machine_type == "laptop" AND os_vers BEGINSWITH "14."')
for sub in p.subpredicates:
    print(sub.left_expression.key_path, sub.predicate_operator_type.name, sub.right_expression.constant_value)
# machine_type NSEqualToPredicateOperatorType laptop
# os_vers NSBeginsWithPredicateOperatorType 14.
```

To build one, make the expressions and put them together. You can mix these with predicates from format strings, except ones with [`:=`](#setting-a-variable) in them:

```python
from moof.foundation import NSComparisonPredicate, NSCompoundPredicate, NSDirectPredicateModifier, NSEqualToPredicateOperatorType, NSExpression, NSPredicate

is_laptop = NSComparisonPredicate(
    NSExpression.expression_for_key_path("machine_type"),
    NSExpression.expression_for_constant_value("laptop"),
    NSDirectPredicateModifier,
    NSEqualToPredicateOperatorType,
    0,
)
both = NSCompoundPredicate.and_predicate_with_subpredicates([is_laptop, NSPredicate.predicate_with_format("ram >= 16")])
print(both.evaluate_with_object({"machine_type": "laptop", "ram": 32}))  # True
```

In JavaScript you check `expressionType` to see what an expression is. If you use TypeScript, it then knows which fields the expression has:

```js
import {
  NSComparisonPredicate,
  NSCompoundPredicate,
  NSDirectPredicateModifier,
  NSExpression,
  NSExpressionType,
  NSGreaterThanOrEqualToPredicateOperatorType,
  NSPredicate,
} from "@keeleysam/moof/foundation";

function keyPaths(p) {
  if (p instanceof NSCompoundPredicate) return p.subpredicates.flatMap(keyPaths);
  if (!(p instanceof NSComparisonPredicate)) return [];
  return [p.leftExpression, p.rightExpression].filter((e) => e.expressionType === NSExpressionType.NSKeyPathExpressionType).map((e) => e.keyPath);
}
console.log(keyPaths(NSPredicate.predicateWithFormat('machine_type == "laptop" AND os_vers BEGINSWITH "14."'))); // [ 'machine_type', 'os_vers' ]

const enoughRam = NSComparisonPredicate.predicateWithLeftExpression(
  NSExpression.expressionForKeyPath("ram"),
  NSExpression.expressionForConstantValue(16),
  NSDirectPredicateModifier,
  NSGreaterThanOrEqualToPredicateOperatorType,
);
console.log([{ ram: 8 }, { ram: 32 }].filter(enoughRam.evaluateWithObject)); // [ { ram: 32 } ]
```

Go has no subclasses, so `PredicateWithFormat` gives you an `*NSPredicate`, and `Subclass` turns it into the type for what it is:

```go
package main

import (
	"fmt"
	"log"

	"github.com/keeleysam/moof/foundation"
)

func main() {
	p, err := foundation.PredicateWithFormat(`machine_type == "laptop" AND os_vers BEGINSWITH "14."`)
	if err != nil {
		log.Fatal(err)
	}
	whole, err := p.Subclass()
	if err != nil {
		log.Fatal(err)
	}
	if and, ok := whole.(*foundation.NSCompoundPredicate); ok {
		for _, sub := range and.Subpredicates() {
			if c, ok := sub.(*foundation.NSComparisonPredicate); ok {
				fmt.Println(c.LeftExpression().KeyPath(), c.PredicateOperatorType(), c.RightExpression().ConstantValue())
			}
		}
	}
	// machine_type NSEqualToPredicateOperatorType laptop
	// os_vers NSBeginsWithPredicateOperatorType 14.

	sixteen, err := foundation.ExpressionForConstantValue(16)
	if err != nil {
		log.Fatal(err)
	}
	enoughRAM := foundation.PredicateWithLeftExpression(
		foundation.ExpressionForKeyPath("ram"), sixteen,
		foundation.NSDirectPredicateModifier, foundation.NSGreaterThanOrEqualToPredicateOperatorType, 0,
	)
	both := foundation.AndPredicateWithSubpredicates(p, enoughRAM)
	fmt.Println(both.EvaluateWithObject(map[string]any{"machine_type": "laptop", "os_vers": "14.8.7", "ram": 32})) // true <nil>
}
```

In Java you can switch on the class:

```java
import java.util.List;
import java.util.Map;
import net.keeley.moof.foundation.*;

public class Demo {
  static void show(NSPredicate predicate) {
    switch (predicate) {
      case NSCompoundPredicate c -> c.subpredicates().forEach(Demo::show);
      case NSComparisonPredicate c -> System.out.println(c.leftExpression().keyPath() + " " + c.predicateOperatorType() + " " + c.rightExpression().constantValue());
      default -> System.out.println(predicate);
    }
  }

  public static void main(String[] args) {
    NSPredicate p = NSPredicate.predicateWithFormat("machine_type == 'laptop' AND os_vers BEGINSWITH '14.'");
    show(p);
    // machine_type NSEqualToPredicateOperatorType laptop
    // os_vers NSBeginsWithPredicateOperatorType 14.

    NSPredicate enoughRam = NSComparisonPredicate.predicateWithLeftExpression(
        NSExpression.expressionForKeyPath("ram"),
        NSExpression.expressionForConstantValue(16),
        NSComparisonPredicateModifier.NSDirectPredicateModifier,
        NSPredicateOperatorType.NSGreaterThanOrEqualToPredicateOperatorType,
        0);
    NSPredicate both = NSCompoundPredicate.andPredicateWithSubpredicates(List.of(p, enoughRam));
    System.out.println(both.evaluateWithObject(Map.of("machine_type", "laptop", "os_vers", "14.8.7", "ram", 32))); // true
  }
}
```

In Swift, `node` is an enum, so you can go through it with a `switch`. On Linux and Windows you can also use [Apple's own classes](swift.md#nspredicate-on-linux-and-windows).

```swift
func keyPaths(_ node: CompiledPredicate.Node) -> [String] {
    switch node {
    case .compound(let compound): return compound.subpredicates.flatMap(keyPaths)
    case .comparison(let comparison):
        guard case .keyPath(let key) = comparison.leftExpression else { return [] }
        return [key]
    default: return []
    }
}

let laptop = try CompiledPredicate(format: "machine_type == 'laptop' AND os_vers BEGINSWITH '14.'")
print(keyPaths(laptop.node))  // ["machine_type", "os_vers"]

let enoughRAM = CompiledPredicate.Node.comparison(.init(leftExpression: .keyPath("ram"), rightExpression: .constantValue(16), type: .greaterThanOrEqualTo))
let both = try CompiledPredicate(node: .compound(.init(andPredicateWithSubpredicates: [laptop.node, enoughRAM])))
print(try both.evaluate(with: ["machine_type": "laptop", "os_vers": "14.8.7", "ram": 32]))  // true
```

If you read a field that an expression doesn't have, such as the `keyPath` of a constant, you get an `AttributeError` in Python, a `TypeError` in JavaScript and an `UnsupportedOperationException` in Java. On a Mac this raises an exception too. In Go you get an empty value, so look at `ExpressionType()` first.

What you get from a format string is what Apple's parser makes out of it, which isn't always how it is written. `NONE a == 1` is a `NOT` with an `ANY` in it, and `a + 1` is a function expression called `add:to:`. It also depends on the release, because 10.4 turns `a CONTAINS b` into `b IN a`.

What you build yourself stays the way you built it, as it does on a Mac. An `AND` inside of an `AND` is still one, so it isn't `is_equal` to the same thing from a format string, although it gives the same answers. An `AND` of nothing is true and an `OR` of nothing is false, and with one predicate in it either gives the answer of that one. A format string can't have those, so `canonical_format` gives you the closest thing that has the same answer and `canonical_warnings` has `canonical-approximate`.

You can also put several predicates in a `NOT`, but it only looks at the first one. That is what a Mac does. All of them are still there when you print it, take it apart, store it or compare it, and it has a [warning](#warnings):

```python
from moof.foundation import NSCompoundPredicate, NSNotPredicateType, NSPredicate

old = NSPredicate.predicate_with_format("year < 2020")
small = NSPredicate.predicate_with_format("ram < 16")
p = NSCompoundPredicate(NSNotPredicateType, [old, small])
print(p)  # year < 2020 NOT ram < 16
print(p.evaluate_with_object({"year": 2024, "ram": 8}))  # True
print([w.code for w in p.warnings])  # ['not-ignores-predicates']
print(p.canonical_format[0])  # NOT year < 2020
```

If all of them should count, put them in an `AND` or an `OR` first, and that one in the `NOT`. A `NOT` with nothing in it is an error.

A key path is only the keys, whatever they look like. `expression_for_key_path("b c")` reads the key `b c`, and `expression_for_key_path("self")` reads a key named `self` and not the object.

There are also `expression_for_function`, `expression_for_aggregate` for a list, `expression_for_subquery`, `expression_for_variable` and `expression_for_evaluated_object`:

```python
from moof.foundation import NSComparisonPredicate, NSDirectPredicateModifier, NSEqualToPredicateOperatorType, NSExpression, NSPredicate

adults = NSExpression.expression_for_subquery(
    NSExpression.expression_for_key_path("people"),
    "p",
    NSPredicate.predicate_with_format("$p.age >= 18"),
)
two = NSComparisonPredicate(
    NSExpression.expression_for_function("count:", [adults]),
    NSExpression.expression_for_constant_value(2),
    NSDirectPredicateModifier,
    NSEqualToPredicateOperatorType,
)
print(two.canonical_format[0])  # count:(SUBQUERY(people, $p, $p.age >= 18)) == 2
print(two.evaluate_with_object({"people": [{"age": 34}, {"age": 12}, {"age": 60}]}))  # True
```

`UNION`, `INTERSECT`, `MINUS`, `TERNARY` and `ANYKEY` have Apple's constructors too:

```python
from moof.foundation import NSExpression, NSPredicate

have, wanted = NSExpression.expression_for_key_path("tags"), NSExpression.expression_for_key_path("wanted")
missing = NSExpression.expression_for_minus_set(wanted, have)
label = NSExpression.expression_for_conditional(
    NSPredicate.predicate_with_format("tags.@count == 0"),
    NSExpression.expression_for_constant_value("untagged"),
    missing,
)
print(missing.expression_value_with_object({"tags": ["a"], "wanted": ["a", "b"]}) == {"b"})  # True
print(label.expression_value_with_object({"tags": [], "wanted": ["a"]}))  # untagged
```

There are also `expression_for_union_set`, `expression_for_intersect_set` and `expression_for_any_key`. `ANYKEY` is for searches with Spotlight, and evaluating it is an error, as on a Mac. Apple added the constructor for `TERNARY` in 10.11, but format strings have it from 10.6, and so does the one here. A variable set with `:=` is different: you can read, print and compare the expression that a format string gives, but not get its value or make a predicate from it. A predicate with `:=` in it can't be a part of another one that you build either, or the condition of a `TERNARY` that you build. Write it all as one format string.

A predicate is checked the first time you use it, not when you make it. If it can't work you get the same error as for a bad format string, for example `operator-type-unknown` for an operator which doesn't exist, or `constructor-unavailable` if you make it for a release that didn't have that part of the API yet, like `CONTAINS` on 10.4. `evaluate_detailed` and `evaluate_all` return that error like any other. Which release has what was recorded on the old releases themselves.

### Expressions on their own

An expression can also come from a format string, and it can give you its value, without a predicate around it. This is useful if you want to know why a predicate didn't match, or if you only need the number:

```python
from moof.foundation import NSExpression

free = NSExpression.expression_with_format("disk.free / disk.#size * 100.0")
mac = {"disk": {"size": 500.0, "free": 125.0}}
print(free.expression_value_with_object(mac))  # 25.0

old = NSExpression.expression_with_format("SUBQUERY(apps, $a, $a.version < $least).name")
print(old.expression_value_with_object({"apps": [{"name": "Zoom", "version": 5}, {"name": "Slack", "version": 4}]}, {"least": 5}))  # ['Slack']
```

The second argument is the variables, which Apple calls the context. You can also pass `now=` and `release=`, which go in an object after the variables in JavaScript: `free.expressionValueWithObject(mac, null, { release: "14.8.7" })`. A real comes back as a `Real` there, and its `value` is the number. In Java they come after the variables too, as `free.expressionValueWithObject(mac, options, "14.8.7")`, where `options` is an `EvalOptions` with the variables and the time. In Go they are options of the engine's own `ExpressionValueWithObject`. The expression doesn't remember a release, so if you made it for an older one you have to give the release again when you get its value.

A key that isn't there gives `None`, `null` or `nil`, and what raises an exception on a Mac is an [error](#errors) with the phase `evaluate`. If the text is a predicate, such as `a == 1`, the error is `not-an-expression`.

`expressionWithFormat:` came with Mac OS X 10.6. It works here for 10.4 and 10.5 too. In Rust this is `CompiledExpression`, which has a `warnings` method that tells you so with `extension-on-release`.
