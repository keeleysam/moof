# JSON format

This is the reference for the JSON which the library takes and returns, and for the encoding of a stored predicate. You only need it if you are calling the C or raw JSON functions, or are writing a binding for another language. The files in `spec/` write their values the same way, some of them as YAML.

## Values

JSON doesn't have dates or data, and it can't tell an integer from a real, which matters because `7 / 2` is 3 and `7.0 / 2` is 3.5. So those are written as an object with a tag:

| Value | JSON |
| --- | --- |
| nil | `null` |
| boolean | `true`, `false` |
| string | a JSON string |
| integer | a JSON number with no fraction and no exponent that fits a signed 64-bit integer, such as `501` or `-2` |
| collection (array) | a JSON array of values |
| real | `{"real": "1.5"}` |
| date | `{"date": "2001-01-01T00:00:00.5Z"}` |
| data | `{"data": "AAEC/w=="}` |
| dictionary | `{"dictionary": {"key": value, ...}}` |
| set | `{"set": [value, ...]}` |
| an object that only the caller can read | `{"opaque": {"name": "URL", "id": 7}}`, see [Opaque values](#opaque-values) |

- **real**: written the way Go's `encoding/json` writes a float, which is the shortest decimal that reads back as the same 64-bit float. A whole number has no fraction (`"4"`, `"-0"`), and there is an exponent below 1e-6 and from 1e21 on (`"1e-7"`, `"1e+21"`). The others are `"NaN"`, `"+Inf"` and `"-Inf"`. A reader takes any decimal text that parses as a 64-bit float, and those three names.
- **date**: RFC 3339 in UTC, ending in `Z`, with as many fractional digits of the second as needed (none for a whole second, at most 9). Dates are kept to the nanosecond, but predicates compare them and compute with them as doubles of seconds since 2001-01-01T00:00:00Z, as NSDate does. The years are 0000 to 9999. A date outside of that, which includes one that its offset takes out of the range, is `request-invalid` with a message that gives the range. The same goes for `now`. The library doesn't write one either. `expression_value` gives the error `date-out-of-range` if there is one in the value, and in a view a `CAST` of a constant to one is the function `castObject:toType:`.
- **data**: standard base64 with padding (RFC 4648, section 4).
- **dictionary**: keys are strings, values are encoded by these rules. Writers sort the keys by their UTF-8 bytes so that output is deterministic; readers take any order.
- **set**: the items in any order, and an item which is there twice counts once. It is never equal to an array. A reader from before there were sets refuses one, so it can't take it for an array. The library writes the items in an order that only depends on what they are, so the same set always has the same text, encoding and `id`, but for the numbers in the next point: nil, then numbers and booleans by their value (a NaN is the largest), strings by their UTF-8 bytes, dates, data by its bytes, arrays, sets and dictionaries by what is in them, and opaque values by their `id`. A binding doesn't need that order for anything, since a writer can use any and [comparing](#equality-and-hashes-of-nodes) doesn't depend on it.
  - Numbers and booleans of the same value are one item, also deeper inside of the items, and the first one that was given stays. So `[1, true]` is a set of one item. Older releases tell some of them apart: `true` and `1` up to 10.6, `true` and `1.0` up to 10.7, `0.0` and `-0.0` from 10.5 to 10.7, and on 10.5 and 10.6 an integer past 2^53 and the real nearest to it. A constant can be used with any release, so it keeps all of those next to each other in the order that they were given, and each release counts the ones that it has. It keeps every item whose type is another one, so it has both 1 and 1.0 too, although no release does. This is why `{"set": [1, true]}` and `{"set": [true, 1]}` can have different texts, encodings and ids. The first one has the item 1 and the second one has `true`, as on a Mac. They are still equal as nodes and by `apple_key`. The value of an expression only has the items of its release.
- Every JSON object is one of the tagged objects above, with exactly one key. Dictionaries have a tag too, so that one which happens to have a key named `real` or `date` isn't read as a real or a date.
- Anything else is invalid and a reader rejects it: an object with another key or more than one key, a number with a fraction or an exponent (write `{"real": "1.5"}`), or an integer outside the signed 64-bit range.

### Opaque values

An opaque value stands for an object of a type that the library doesn't know, such as a URL. It can be anywhere inside of the `object`, the `objects` and the `variables` of an evaluation or of `expression_value`, and in variables that are [kept](#kept-variables). It can't be a constant, so it isn't allowed in arguments, encodings and views, or in the variables of `with_substitution_variables`. Of the bindings only Swift's `NSPredicate` on Linux and Windows makes them.

- `name` (string): the name of its type, for messages.
- `id` (integer): two are equal if they have the same `id`, so the caller has to give the same one to all objects of a request that are equal.
- `instance` (integer, optional): which one it is, if the caller needs to tell apart two that are equal.
- `order` (string, optional): its place among those with the same `name`, which are in the order of the bytes of this.
- `keys` (dictionary value, optional): the values of its keys, as many of them as the caller knows. `description` is also what a `CAST` to NSString gives. A null in here is nil and not an NSNull, so a set of the values of a key (`s.k`) leaves it out, and a list has an NSNull in its place, while a null in a dictionary is an NSNull in both.

As in NSPredicate, it isn't nil and is equal only to one that is equal to it. So `==`, `!=`, `IN`, `CONTAINS`, `ANY`, `ALL`, `NONE`, `@count` and `SUBQUERY` work with it in a list or a set. A set only has the `id` to tell its items apart, so two objects that are equal but have different ids would be two items there. Anything that would have to look inside of it, such as `<` without an `order`, `LIKE`, arithmetic or a key that isn't in `keys`, is the error `value-not-readable`. Its message has what it was read from and the `name`, as in `can't use the key "name" with a.b, which has a value of type Person that this library can't read`.

In a response it has the `name`, the `id` and the `instance` that it was given, in alphabetical order, and the library never makes one of its own.

## Requests and responses

There are three functions that take and return JSON text, `parse_json(request)`, `evaluate_json(request)` and `releases_json()`, and `call_json(op, request)` for [compiled predicates](#calls-on-compiled-predicates). They never fail and always return valid JSON. If a request can't be read, the response is an error. Objects are written with their keys in the order shown here, so responses from different bindings compare equal as strings.

### Request

```json
{"format": "%K == %@", "arguments": [{"keypath": "a"}, {"value": 1}]}
```

- `format` (string, required): the predicate format.
- `arguments` (optional): the values of `%K`, `%@` and the other placeholders, in order. Each is `{"keypath": string}` or `{"value": value}`, with the value written as above. `%K` takes a `keypath` or a `value` which is a string, and a compiled predicate keeps either as a `keypath`. The other placeholders only take a `value`.

`evaluate_json` also reads:

- `object` (value, default `null`): what key paths are read from.
- `variables` (object of name to value): the values of `$name`.
- `release` (string, default the latest stable release): the macOS release to behave as, by name (`27.2.1-26B131`), build or version.
- `now` (RFC 3339 string): what `now()` returns. Without it the native Rust build reads the system clock, but the WebAssembly builds (JS and Go) have no clock, so a raw request without `now` that calls `now()` gets the evaluation error `now-not-supplied`. The bindings' wrappers always supply `now`, the current time unless the caller gives one.
- `random` (string): the seed of the numbers that `random()` and `randomn:` give, which is a whole number from 0 to 18446744073709551615 (2^64 - 1) in decimal digits, such as `"42"`. It is a string because not every JSON reader keeps a number that large. The same request with the same seed always gets the same response, on every platform. Without it the native Rust build takes a new seed from the system each time. The WebAssembly builds can't, so a raw request without `random` that calls one of the two functions gets the evaluation error `random-not-supplied`. A wrapper around a WebAssembly build should always supply it, from the platform's source of random numbers unless the caller gives one. It is never an error to send a seed that nothing uses.

A request may nest at most 128 JSON levels, counting the request object itself: arrays 126 deep, or dictionaries or sets 63 deep, in `object`, 125 and 62 in a variable, and 124 and 62 in an argument. A deeper request is `request-invalid`, with the phase `request`.

`parse_json` only reads `format` and `arguments`. It doesn't take a `release`, so it can't tell you that an older release doesn't parse a format. `evaluate_json` reports that as `release-doesnt-parse`, with the phase `evaluate` and no `position`.

### parse_json response

`{"ok":true,"warnings":[{"code","message"}]}` or `{"error":{"code","message","position"}}`. The warnings are those that a compiled predicate of the default release has, such as `bare-word`, and there usually are none. `position` counts Unicode code points from the start of the format, from 0. It isn't there if the request couldn't be read (`request-invalid`) or for a bug inside the library (`internal-error`).

### evaluate_json response

`{"result":true,"warnings":[],"release":"27.2.1-26B131"}`, or

`{"error":{"code","message","phase","position"?},"warnings":[...],"release"?:"..."}`

- `phase` is `request` (the request couldn't be read, code `request-invalid`), `release` (the release couldn't be resolved), `parse`, `evaluate`, or `internal` (a bug inside the library, code `internal-error`, which you should report along with the request).
- `position` appears only for `parse` errors. `release-doesnt-parse` is an `evaluate` error, so it has none.
- Each warning is `{"code","message"}`. `release` is the name of the release used, and is left out when the request or release failed.
- Codes and messages are those of `messages.yml`, including `request-invalid` and `internal-error`, whose message is the detail of what went wrong.

### releases_json response

An array, oldest first: `[{"name","macos","build","channel","sdk","deployment_target","arch","default"}]`. `channel` is `stable`, `rc` or `beta`, and `default` is true for the one release used when a request names none.

## Compiled predicates

A compiled predicate, which the languages call `NSPredicate` or `CompiledPredicate`, is a parsed predicate along with the macOS release it behaves as. It is encoded as JSON text which you keep and send back, and don't need to look inside of. `a.b == -1.0 AND NOT x[0] IN[c] {'a', $v}` compiled for `27.3` looks like this, with line breaks added:

```json
{"version":1,"rules":1,"release":"27.3-26C60","requested":"27.3",
 "source":{"format":"a.b == -1.0 AND NOT x[0] IN[c] {'a', $v}","arguments":[],"variables":null},
 "nodes":[
  {"path":"a"},
  {"key":{"base":0,"key":"b","quoted":false}},
  {"literal":{"real":"-1"}},
  {"comparison":{"qualifier":"","left":1,"op":"==","modifier":"","right":2}},
  {"path":"x"},
  {"index":{"base":4,"key":{"integer":0},"keys":0}},
  {"literal":"a"},
  {"variable":"v"},
  {"array":[6,7]},
  {"comparison":{"qualifier":"","left":5,"op":"IN","modifier":"c","right":8}},
  {"compound":{"op":"NOT","subs":[9]}},
  {"compound":{"op":"AND","subs":[3,10]}}],
 "root":11,
 "derived":{"canonical":{"format":"a.b == -1.0 AND NOT x[0] IN[c] {\"a\", $v}","arguments":[]},"key":"607a5633dbdf13b9694d5730b5bfa56c9b85918c6cb3ef2e3e7fd844a8b62197","tree_key":"f254a87d4d3eefe9817fc80e458f5cf095ba61d0358441816326ef8350c6731e","apple_key":"4f710ee4bb513d1e490e78928265b18b2ad4eaaf75b2a6c9ca621e6acbe080d5","id":"9a6357aeb76670584d5c95ffb196d13fef604f761e1c23344d001d8c89050873","kind":"compound"}}
```

- `version` is the version of this layout and `rules` the version of the rules the predicate was compiled by. Both are 1.
- `release` is the full name of the release, and `requested` the release as it was asked for (`27.3`, `26B131`), or null when none was named. The warnings about the release come from this.
- `source` is what the predicate was compiled from, or null: its `format`, its `arguments` as a request has them, and the `variables` substituted into it since (an object of name to value) or null: see "Substituting variables".
- `nodes` is the tree and `root` the index of its root. A node refers to its children by their index and comes right after them (post-order), so the root is last. Values are written as above. Where the release reads a literal differently than newer ones do, the node already has the value as that release reads it.
- `derived` is computed from the other members. It has the [canonical format](#the-canonical-format), the [keys](#equality-and-keys) that predicates are compared by, the [`id`](#ids) that the library remembers the predicate by, and the `kind` of predicate it is in its [view](#views): `comparison`, `compound` or `constant`. The encoder always writes it. A decoder never reads it, accepts text without it, and computes it again when it encodes. The Go and Java bindings do need it to load a stored predicate, since they use it before the first call into the library.

The encoder writes keys in this order without spaces, so the same predicate always gives the same text.

### The canonical format

`derived.canonical` is the predicate as `{"format","arguments"}`, with the arguments written as in a request. If you compile it for `release` you get the same tree, and the same tree is always written the same way.

A constant is written as a literal if every release reads that literal the same way. Otherwise it is a `%@` argument, which is the case for a date, data, a dictionary, a set, a constant array, a NaN, an infinity, -0.0, the lowest 64-bit integer and a string with a NUL. A key that isn't a word is a `%K` argument. Only parentheses that the parser needs are written. A minus sign counts toward the nesting limit and an argument doesn't, so near the limit a negative number or a negated key path is an argument too.

A predicate that was made from a view can have an `AND` or `OR` with fewer than two predicates or a `NOT` with more than one, which no format has. Its canonical format is the closest one with the same answers: the one predicate that is in it, `TRUEPREDICATE` for an empty `AND`, `FALSEPREDICATE` for an empty `OR`, or the `NOT` of the first one alone. `derived.canonical` then also has `warnings`, with `canonical-approximate` in it.

There is one case where the format only works for its own release. A selector for `FUNCTION` which has `\u003a` in it is cut off there on Mac OS X 10.5, so 10.5 can parse some that the parser otherwise refuses. Those are written with the escape so that they compile again.

### Substituting variables

`with_substitution_variables` replaces each free `$variable` that it is given a value for, as NSPredicate's `predicateWithSubstitutionVariables:` does. The variable of a `SUBQUERY` is only bound inside of its predicate, so the same name in its collection, or anywhere else, is free.

The value goes where the variable was, and nothing around it changes. `-$b` with 5 becomes `0 - 5`, which is the subtraction that NSPredicate has for a minus sign anyway, and with a boolean it raises `arithmetic-boolean` as it did before. A `CAST` isn't done early either. NSPredicate casts a constant while it parses, so a `CAST` which only has constants after a substitution is written as `castObject:toType:('5', 'NSNumber')`. That is the function which `CAST` calls, and it is cast when you evaluate.

Older releases do a few things differently:

- Up to 10.6 nothing inside of a `SUBQUERY` is replaced, in its collection or in its predicate. The variables there still need a value when you evaluate.
- 10.4 raises when a variable has no value, so that is refused with `variable-not-bound`. Later releases leave the variable in the predicate, and you can give it a value when you evaluate or in another substitution.
- On 10.4 a null becomes `NSNull`, which isn't the same as a nil that is written in the format. If the null is the start of a key path or an index, or is used in arithmetic, after a minus sign or in `CAST`, the answers would be different, so it is refused with `substitution-changes-answer`, which names the first such variable in the format. Anywhere else the result has the warning `substitution-unconfirmed`.
- Up to 10.6 the variable that `:=` sets is only replaced where it is read. Later releases write the value over it too, `7 := 1`, which raises when it is evaluated, so that is refused with `assigned-variable-has-value`.

`source.variables` has the values of the free variables that were in the predicate, including one in a `SUBQUERY` which the release leaves alone, since another release may replace it. It is null before any substitution, and `{}` after one that replaced nothing. Once a variable has been replaced it isn't in the tree anymore, so giving it another value later does nothing. A predicate without a source stays without one.

If the encoding of the result of a substitution or a move to another release is longer than 16 MiB, that is `compiled-too-large`, and the error has the length. If a value is used in so many places that the result has to be too long, it is refused before building it, and the length in the error is a minimum.

The warning about a null on 10.4 is worked out from `source.variables`. Without a source there is nowhere to record that, so only the result of the substitution itself has it.

### Moving to another release

`with_release` compiles the source again for the new release and substitutes `source.variables` again, so literals are read as the new release reads them, and `requested` and the warnings are for the new release. Before that it compiles the source for the current release, and if that doesn't give the same tree it is `compiled-source-mismatch`. The substitution can be refused as any other can, for example with `variable-not-bound` when moving to 10.4 while a variable has no value.

A predicate without a source keeps its tree, with the literals as they were read, and is checked for the new release as a decoded tree is. Nothing records which of its constants were variables. So if it was substituted on a newer release and then moved to 10.6, the values in a `SUBQUERY` stay, where NSPredicate would still have the variables.

### Equality and keys

Predicates are compared by keys, so that a binding can do it without a call into the library. Each key is the SHA-256 of some UTF-8 text, written as 64 lowercase hex digits.

- `key` is strict equality (`==` in Rust). Its text is the encoding without the `requested` and `derived` members: `{"version":…,"rules":…,"release":…,"source":…,"nodes":[…],"root":…}`, byte for byte as the encoder writes it. So the release, the source and the type of each constant all count. Reals are compared by their bits, so `0.0` and `-0.0` are different, except that all NaNs are written the same way and are equal. The strict hash (`strict_hash`) is the first 8 bytes of this SHA-256 as a big-endian unsigned 64-bit integer: the first 16 hex digits of `key`.
- `tree_key` is for `same_tree`, which says whether two predicates have the same tree, whatever their releases and sources. Its text is `{"nodes":[…],"root":…}`, with those two members as the encoding has them.
- `apple_key` is for `is_equal`, NSPredicate's `isEqual:`. Its text is the predicate's [view](#views), as `view` writes it, with the numbers and booleans in every `constant_value`, including inside arrays, dictionaries and sets, written by their value alone: `true` as `1` and `false` as `0`, a whole real between -2^53 and 2^53 as the integer of that value (`-0` as `0`), an integer from 2^53 up or from -2^53 down as the real that it rounds to, and anything else as it was. The `collection` of a `subquery` is written as an `evaluated_object`, because NSPredicate doesn't compare those, and the `class_name` of a `function` is left out. The assignment of a variable is written as an `aggregate` of three: its `unnamed` node with an empty text, the variable, and what is assigned. The `value` of a `constant` isn't one of these and is written as it is. A NaN is written `"NaN"` like any other, so it's equal to a NaN and to nothing else. Inside an array or a dictionary, older releases tell some numbers of the same value apart, so there a boolean stays as it is up to 10.5, and on 10.5 a `-0` and an integer that no real has the value of do. In a set a boolean does up to 10.6, and such an integer on 10.5 and 10.6. A set has the items that it has on the release, sorted by what they are.

An integer and a real are compared as reals on a Mac, so the real 9007199254740992 is equal to the integers 9007199254740992 and 9007199254740993, and those two aren't equal to each other. No key can say that. So predicates that are equal always have the same `apple_key`, but two that have the same one are only equal if their `apple_numbers` allow it. `apple_numbers` has something for every number from 2^53 to 2^63 of either sign, in the order that they are in the text: an integer as a string, and `null` for a real, which is equal to whatever is there in the other predicate. Two predicates with the same `apple_key` are equal unless there is a place where both have a string and the two strings are different. The member is left out if all of them would be `null`, and a predicate without it is equal to every other one with its `apple_key`. For `x == 9007199254740993` it is `["9007199254740993"]`.

In a set on 10.7, 1 is one item with `true` and with 1.0, and those two aren't one. From 10.5 to 10.7 it is the same for 0, 0.0 and -0.0. So there these have a place in `apple_numbers` too: `null` for the integer, and `"true"`, `"false"`, `"1.0"`, `"0.0"` or `"-0.0"` for the others.

### Nodes

A node is an object with one key, its kind. Predicates:

| Kind | Content |
| --- | --- |
| `compound` | `{"op","subs"}`: `AND` or `OR` with two or more predicates, or `NOT` with one. A group in parentheses is its own node. Without a source an `AND` or `OR` can have any number. |
| `comparison` | `{"qualifier","left","op","modifier","right"}`: `qualifier` is `ANY`, `ALL`, `NONE` or empty (`SOME` is `ANY`), `op` is `==`, `!=`, `<`, `<=`, `>`, `>=`, `BEGINSWITH`, `ENDSWITH`, `CONTAINS`, `LIKE`, `MATCHES`, `IN` or `BETWEEN`, and `modifier` is the letters in brackets, in lowercase, or empty. |
| `truth` | `true` for `TRUEPREDICATE`, `false` for `FALSEPREDICATE` |

Expressions:

| Kind | Content |
| --- | --- |
| `literal` | a value |
| `variable` | the name of a `$variable` |
| `path` | the first key of a key path: `a`, `@count`, `SELF`, or `#like` for a reserved word used as a key. A `#` only says that the rest is a key, so a key that really starts with one has two, and the key `SELF` from a `%K` is `#SELF`. |
| `key` | `{"base","key","quoted"}`: a key read from `base`. `quoted` is true for `x.'key'`. If the key is a word that is a value in a format, such as `SELF` or `nil`, it has a `#` before it when it is only a key, as from a `%K`. |
| `read` | `{"base","path"}`: `base.$key`, `base.(1 + 1)` and any other expression after a dot, where `path` is the index of the expression whose value is read from `base` as a key path. It never ends with keys, since those are `key` nodes: `a.($b.c)` is `a.c`. |
| `index` | `{"base","key","keys"}`: a subscript, where `key` is `{"string"}`, where `FIRST`, `LAST` and `SIZE` are the positions, `{"quoted"}` for one of these words as a key, as in `a['SIZE']`, `{"integer"}`, `{"path"}`, or `{"expression"}` with the index of the node for any other one, as in `a[$i]` or `a[1.5]`. One of the others written in some other way, such as `a[(1)]`, is what it is without that. A `#` before a word such as `self` or `true` in a `path` says that it is a key. `keys` is how many of the keys at the end of `base` it is of. In `a.b[0]` that is 1, as NSPredicate looks for `b[0]` on the evaluated object and reads the result as a key path from `a`. It is 0 if the subscript is of all of `base`, as in `a[0]` and `(a.b)[0]`, and more than 1 if the keys are from one `%K`. A subscript after another has the same number unless there are parentheses between them. |
| `array` | the items of `{...}` |
| `subquery` | `{"collection","variable","predicate"}` |
| `ternary` | A list of three: the predicate of a `TERNARY`, and the expressions that it gives where that is true and where it is false |
| `arithmetic` | `{"left","op","right"}`: `op` is `+`, `-`, `*`, `/`, `**`, `UNION`, `INTERSECT`, `MINUS` or `:=`, whose left side is the `variable` that it sets |
| `negation` | the operand of a minus sign (a negative number is a `literal`) |
| `call` | `{"name","arguments"}`: `CAST`, `FUNCTION`, or a function by its name with colons. A key path that was made with the selector `valueForKeyPath:` is a `FUNCTION` too. |

### Decoding

A decoder only accepts what this library could have written:

- Text longer than 16 MiB is `compiled-too-large`.
- A `version` or `rules` higher than the library knows is `compiled-too-new`, whatever else is in the text. So is a `release` that isn't recorded, if it looks like the name of one (a version, a hyphen and a build, such as `28.0-27A301`), since a newer library may have it.
- Anything else that isn't an encoding is `compiled-invalid`:
  - text that isn't JSON, or nests more than 160 levels. Only constants nest, and one that is more than 155 deep goes over. One that fits in a request is never that deep.
  - an unknown or missing field, or an array where there should be an object
  - a key written twice in an object, including in a dictionary constant and the variables, where a request allows it
  - a `release` that isn't written like the name of one
  - nodes out of order
  - a node that the parser never makes, such as a `CAST` with one argument, a `NOT` of two predicates or a function that doesn't exist
- A tree nested deeper than the parser allows is `nesting-too-deep`. Extra parentheses in the format aren't in the tree and don't count.
- A tree the release doesn't parse, such as one with `uppercase:` for 10.4.11, is `release-doesnt-parse`.
- If there is a `source`, it is compiled again and its `variables` are substituted. If that fails you get its error, such as `variable-not-bound`, or `compiled-too-large` for a value used too often. If it gives a different tree, or has a variable that replaces nothing, that is `compiled-source-mismatch`. This is also what you get for an encoding by another version of the library that read the format in another way. One from before `{"quoted"}` has `{"string":"SIZE"}` for `a['SIZE']`, which is now the position. `decode`, `with_release` and `with_substitution_variables` refuse it, while the calls that don't look at the source, such as `evaluate` and `view`, read it as `a[SIZE]`.

The warnings from making the predicate aren't in the encoding. They are worked out again from `requested` and `source`, `bare-word` and `not-ignores-predicates` from the tree, and `substitution-unconfirmed` from whether the release is 10.4 and `source.variables` has a null. A newer version of the library may have recorded a closer release, so that `requested` would now give a different one than `release`. There is no warning about that.

### Calls on compiled predicates

`call_json(op, request)` is what the types in each language are built on. `op` is the name of a call and `request` is its JSON. Like the functions above, it never fails and always returns valid JSON.

| `op` | Request | Response |
| --- | --- | --- |
| `compile` | `{"format", "arguments"?, "release"?}` | a predicate, or a predicate error |
| `compile_canonical` | as `compile`, for the format and arguments of a canonical format. It also accepts a constant that `CAST` can't cast, and `ANYKEY` anywhere in an expression, which a predicate that is decoded or compiled from a view can have. `compile` refuses those, as NSPredicate does. | as `compile` |
| `decode` | `{"compiled"}` | as `compile` |
| `with_release` | `{"compiled", "release"?}`. Without a release it is the latest stable one. | as `compile` |
| `with_substitution_variables` | `{"compiled", "variables"?}` | as `compile` |
| `view` | `{"compiled"}` | `{"view","text_warnings"?}`, or a predicate error: see "Views" |
| `compile_view` | `{"view", "release"?}` | as `compile` |
| `predicate_format` | `{"compiled"}`, or `{"view", "release"?}` | `{"format","warnings"}`, or a predicate error: see "Apple's text" |
| `expression` | as `compile` | `{"view","warnings","release","text_warnings"?}`, or a predicate error: see "Expressions" |
| `expression_value` | `{"view", "object"?, "variables"?, "kept"?, "now"?, "random"?, "release"?}` | `{"value","null"?,"warnings","release"}` or `{"error","warnings","release"?}` |
| `evaluate` | `{"compiled", "object"?, "variables"?, "kept"?, "now"?, "random"?, "remember"?}` | an `evaluate_json` response |
| `evaluate_many` | `{"compiled", "objects": [...], "variables"?, "kept"?, "now"?, "random"?, "remember"?}` | `{"results":[...]}`, one `evaluate` response for each object |
| `evaluate_all` | `{"compiled": [...], "object"?, "variables"?, "kept"?, "now"?, "random"?, "remember"?}` | `{"results":[...]}`, one `evaluate` response for each predicate, or `null` for a `null` in `compiled` |
| `is_equal` | `{"a", "b"}`, each as `compiled` | `{"result":true}` or `{"error":{"code","message","phase"}}`, with no `warnings` |
| `keep_variables` | `{"variables"?}` | `{"kept"}`, a number: see [Kept variables](#kept-variables) |
| `forget_variables` | `{"kept"}` | `{"result"}`, whether there were any |

- `compiled` is an encoding, either as a JSON string that holds its text or as the object itself, so that you can put the text into a request without escaping it. Responses always have it as a string. Anywhere that takes an encoding, including `a`, `b` and each item of `evaluate_all`, also takes `{"id": "..."}` with the [id](#ids) of a predicate that the library remembers.
- If `remember` is true, the library remembers the predicates that the call reads from encodings. It is false if left out or null.
- `object`, each of `objects`, `variables`, `release`, `now`, `random`, `format` and `arguments` are the same as for `evaluate_json`. Members that a call doesn't use are ignored. If a name is written twice the last one is used, except that it is refused inside of an encoding and in the variables of `with_substitution_variables`, including in dictionaries there.
- A value can nest as deeply as in `evaluate_json`: arrays 126 deep or dictionaries 63 deep as `object` or as one of `objects`, 125 and 62 as a variable, and 124 and 62 as an argument. An encoding given as an object has the limit under [Decoding](#decoding) instead.

A predicate in a response is `{"compiled","release","warnings","derived"}`, which are the encoding, the full name of its release, the warnings from making it, and a copy of the encoding's `derived` so that you don't have to read the encoding for it. A predicate error is `{"error":{"code","message","phase","position"?},"warnings":[...]}`, where `phase` is `request` (the request or the encoding can't be read, or the result is refused), `release`, `parse` or, for a bug inside the library, `internal`. If a result would be too long for `decode` to accept, the call gives `compiled-too-large` instead.

A request that can't be read, or an unknown `op`, is `request-invalid` with the phase `request`, in the same shape (without `warnings` for `is_equal`).

`evaluate` and the batches check the structure of an encoding, but don't compare it with its source as `decode`, `with_release` and `with_substitution_variables` do. Their responses are the same as those of `evaluate_json` for the same format, arguments, release and inputs, including the warnings. A predicate that can't be read gives a predicate error, which has no `release`. A predicate that the release doesn't parse is refused when it is compiled, with the phase `parse`, where `evaluate_json` gives it the phase `evaluate`.

In a batch, if something is wrong with one item then only that item's result is an error. This can be an object that can't be read or that raises, or in `evaluate_all` a predicate that can't be read. What the items share is read once: the request, `variables`, `now`, `random`, the predicate of `evaluate_many` and the object of `evaluate_all`. If any of that is wrong the whole call fails, with no `results`. A bug that stops the library on one item gives `internal-error` for that item only, except that the WebAssembly builds trap instead. Without `now` a batch reads the clock once, so `now()` is the same for all of it. The WebAssembly builds have no clock, as above.

Each item of a batch has random numbers of its own. Item number `i`, counted from 0, gets the ones that it would get in an `evaluate` with the seed `random + i`, where 0 comes after 2^64 - 1. So if you split a batch into several requests, add to the seed of each the number of items in the requests before it, modulo 2^64, and the results are the same as without splitting it.

### Ids

The library remembers compiled predicates by an id, so that when you evaluate one many times you don't have to send the encoding and have it read each time. This is only for speed. The response is byte for byte the same as if you had sent the encoding, and you always have to be ready to send the encoding instead.

`derived.id` is the SHA-256, written as the keys are, of the encoding without the `derived` member: `{"version":…,"rules":…,"release":…,"requested":…,"source":…,"nodes":[…],"root":…}`, byte for byte as the encoder writes it. It isn't the same as `key`, which leaves out `requested`. Two predicates which are equal but have different warnings have different ids. The library always computes the id from what it read and never uses the one in the text.

An id is given as `{"id":"<64 lowercase hex digits>"}` in place of the encoding object. An object with a member `id` that isn't exactly this is `request-invalid`, unless it has a `version` newer than the library knows, which is `compiled-too-new` as always.

This is what is remembered:

- `compile`, `compile_canonical`, `decode`, `with_release` and `with_substitution_variables` remember the predicate they return.
- `evaluate`, `evaluate_many` and `evaluate_all` remember the predicates they read from encodings if the request has `"remember": true`, and otherwise none. `is_equal` remembers none.
- At most 1,024 predicates are remembered, with encodings of at most 4 MiB (4,194,304 bytes) in total. One with an encoding longer than 1 MiB (1,048,576 bytes) is never remembered. All of these are counted without `derived`. The least recently used is forgotten first, and looking one up by its id counts as using it.
- Each instance of a WebAssembly module remembers its own, and starts with nothing. The native library remembers them for the whole process, with all of its threads. A predicate has the same id everywhere, but it is only found where it was remembered.

So any id can be forgotten at any time, even one that you got from the previous call. You then get the error `compiled-not-cached` with the phase `request` and the id in the message, and nothing was evaluated for it. This is what to do about it:

- `evaluate` and `evaluate_many`: the whole response is the error, with no `results`. Send the same request again with the encoding in place of the id and `"remember": true`.
- `evaluate_all`: the error is the result of only that item, and the results of the other items are good. Send a second `evaluate_all` with the encodings of the items that were missing, in the same order, with the same `object`, `variables` and `now`, and `"remember": true`. Then put its results in place of the errors. The random numbers of an item depend on its place, so when you send `random`, send the same one again and put `null` in place of each item that wasn't missing. A `null` isn't evaluated, and its result is `null`. Items are read in order, so an id isn't found because of an encoding later in the same request.
- `decode`, `with_release` and `with_substitution_variables`: the response is the error. Send the same request again with the encoding. They have no `remember`, since they always remember the predicate they return.
- `is_equal`: the response is the error, for `a` if both are missing. Send it again with both encodings.

A request with only encodings never gives `compiled-not-cached`, so as long as you don't use an id in the second request there is never a third, and it can go to any instance. Check for this by the `code` in the `error` of the response or the item. Don't search the text for it, since messages can quote your own strings.

If you don't give `now`, the second request reads the clock again. This doesn't matter if the first evaluated nothing, but an `evaluate_all` would then have two different times in it. So always give `now` when you use `evaluate_all` with ids, and the same one in both requests. This also applies if you split a batch into several requests.

There are two cases where ids only cost you a second request, so send the encodings without `remember`. One is an encoding longer than 1 MiB. You can use the length of the whole text in `compiled` for this, since it is never less than what is counted. The other is going around in a loop through more predicates than are remembered, because each one is forgotten before you get back to it.

### Kept variables

If you evaluate many times with the same long list in a variable, the library can keep it, so that you don't have to send it and have it read each time. `keep_variables` takes `variables` as an evaluation does, opaque values included, and gives a number for them that is never used again. A request that has this number as `kept` has those variables too. If a name is in both, the one in `variables` is used.

Unlike a predicate, they stay until you call `forget_variables` with the number, however many and however large they are, so whoever keeps some has to forget them. An evaluation that is running at that time goes on with them. Each instance of a WebAssembly module keeps its own, and the native library keeps them for the whole process. The numbers start at 1 in each of them, so only use a number with the instance that gave it. Another one may have other variables under the same number, and then you get a wrong answer and not an error. A number that isn't kept, or isn't any more, is `request-invalid`, and nothing is evaluated.

Two opaque values are equal if they have the same `id`, so the ones in a request have to go with the ones that are kept.

### Views

A view is a predicate the way Apple's classes show it. The bindings use it for `NSComparisonPredicate`, `NSCompoundPredicate` and `NSExpression`. This is `a.b == 1`:

```
{"nodes":[{"key_path":{"key_path":"a.b"}},{"constant_value":{"constant_value":1}},{"comparison":{"left_expression":0,"right_expression":1,"comparison_predicate_modifier":0,"predicate_operator_type":4,"options":0}}],"root":2}
```

- `nodes` and `root` are the same as in an encoding. A node refers to its own nodes by their index and comes right after them, in the order of its fields, and the root is last. A node can only be used once.
- A node is an object with its kind as the only key and all of its fields, whose types are in `view.yml`. The names are Apple's in lower case with underscores, enums are Apple's numbers, a constant is a value as above, and an expression that isn't there is null.
- When a predicate has a source, its view has the shape that NSPredicate's parser gives it on its release, which can be different from how it is written. `NONE` is a `NOT` of `ANY`, an operator is a function, and on 10.4 `CONTAINS` is `IN` with its sides swapped. Without a source it has the shape it was made with.
- The `operand` of one of NSPredicate's own functions is null. Apple has a constant with a private class there.
- A `function` can leave out its `class_name`. A key path on an expression, such as `$v.k`, `a."b"` or `a.b[0]`, is a `valueForKeyPath:` in NSPredicate, and so is what `expressionForFunction:selectorName:arguments:` makes for that selector. The two have the same type and function, but not the same class, and their texts are different. The second one has the `class_name` `NSFunctionExpression`, and so has a `FUNCTION` in a format that calls `valueForKeyPath:`. No other function can have one. It has no effect on the answer, and it isn't compared or a part of the hash, because `isEqual:` is true for the two.
- An `unnamed` node is for a class that isn't in Apple's headers. These are `NSKeyPathSpecifierExpression` (type 10), which has the keys that `valueForKeyPath:` reads, `NSSymbolicExpression` (type 11), which is `FIRST`, `LAST` or `SIZE`, and `NSVariableAssignmentExpression` (type 12), which is `$x := a + 1`. `compile_view` and `expression_value` refuse the last one with `view-not-modelled`, since a text doesn't always say what was assigned.
- NSPredicate doesn't take `first`, `last` and `size` for keys unless there is a `#` before them, and after a dot or in a subscript it takes `true`, `yes`, `false`, `no`, `nil` and `null` for constants. The case of the letters doesn't matter. The view shows them as what they are, so `Size == 1` has the symbol `SIZE` on its left and `a.YES` reads the constant true from `a`. A key path from an argument or from `compile_view` is always a key.
- On 10.4 a `BETWEEN` is two comparisons, and each of them has the left side. If either side has more than two levels of other ones in it, it stays a `BETWEEN`, because the view would get too large otherwise.
- `options` has the ones that NSComparisonPredicate keeps. It drops the rest without an error, and so does `compile_view`. A `BETWEEN` keeps none. Up to 10.5 the operators that compare and order keep none and the other ones keep 1 and 2, on 10.6 `IN` and `CONTAINS` keep 1 and 2 and the other searches 1, 2 and 4, and from 10.7 on they all keep all four.

`compile_view` makes a predicate without a source. It fails in the same ways as `compile`, and with these:

| Code | When |
| --- | --- |
| `view-invalid` | It isn't a view, or it has a function that doesn't exist or has the wrong number of arguments. |
| `view-not-modelled` | It has something that can't be made from a view here: the assignment of a variable, of which a view has only the text, or a variable whose name isn't a word. |
| `operator-type-unknown`, `modifier-unknown`, `options-not-modelled` | A comparison has a number that isn't one of Apple's, or the operator for a custom selector. |
| `not-without-predicate` | A `NOT` has none. |
| `constructor-unavailable` | The release doesn't have the constructor or constant, from the `since` in `view.yml` and Apple's headers. It isn't refused if the release's own parser makes the same thing, like an aggregate on 10.4 or a `TERNARY` from 10.6 on, whose constructor came with 10.11. An `AND` or `OR` of no predicates is refused on 10.4 too, which raises for one. |
| `nesting-too-deep`, `compiled-too-large` | It is too deep, or its text is longer than 16 MiB. |

`with_release` checks all of this again for the new release.

### Apple's text

`predicate_format` gives the text that NSPredicate's `predicateFormat` has on a release. It is made from the view alone, so what was written in the format isn't in it, and unlike the [canonical format](#the-canonical-format) it isn't always possible to read it back. A date in an array is `2001-01-01 00:00:00 +0000`, which doesn't parse, and the real 1.0 is `1`.

```json
{"view":{"nodes":[{"key_path":{"key_path":"a.b"}},{"constant_value":{"constant_value":1}},{"comparison":{"left_expression":0,"right_expression":1,"comparison_predicate_modifier":0,"predicate_operator_type":4,"options":2}}],"root":2},"release":"27.3"}
{"format":"a.b ==[d] 1","warnings":[]}
```

- With `compiled`, the release is the predicate's own. A `release` next to it is ignored.
- The root of a `view` can also be an expression, and then the text is the `description` of an NSExpression. The view can have nodes that `compile_view` doesn't make anything of, such as the assignment of a variable, and a `NOT` of more than one predicate. A number that isn't one of Apple's is an error with the same code as for `compile_view`.
- A text over 16 MiB is `text-too-long`. This is only for the call, since `predicate_format` in Rust has no limit.
- `warnings` has a `text-unconfirmed` for each thing in the text that may be different on the release, because none of the recordings has it or because a view doesn't say enough. NSPredicate writes the keys of a dictionary in the order of its hash table, so here they are in the order of the keys, and one with more than one key has this warning. So do these:
  - an operator with an operand of its own, and a date in a collection that is less than half a millisecond before the next second, before 27
  - `TERNARY` up to 10.5.8, and on 10.4 `UNION`, `INTERSECT`, `MINUS`, `BETWEEN`, `CONTAINS` and an `AND` or `OR` of no predicates
  - a nil in a predicate without a source on 10.4, which is written `<null>` there if it was filled in for a variable

  A release that wasn't recorded is written like the one it behaves as, without a warning for it.
- `warnings` can also have `text-differs`, for a text that is known to be another one on the release. The first three are about collections, and are the only ones that you get for a `view` too. The other ones need `compiled`, and are where the library doesn't have what NSPredicate has:
  - NSPredicate writes the items of a set in the order of its hash table, and here they are in the order that [Values](#values) describes. A set of two or more has the warning, although the two orders can be the same by chance. A set is written like an array, `{1, 2}`, so if you parse that you get an array, as on a Mac.
  - up to 10.6.8 a date is in the time zone of the Mac, and here in UTC
  - up to 10.9.5 a date before the year 1 has another year, and up to 10.8.5 one that is very far away has a text where newer releases have none
  - a null in the arguments, or on 10.4 in the variables that were substituted, is an `NSNull`, which is written `<null>` and not `nil`
  - a whole number past 64 bits is written with all of its digits, or up to 10.12.6 as 9223372036854775807
  - `CAST` of words to a date, of a date to a decimal number, of numbers with more digits than a real has, and of the dates above to a string
  - half of a surrogate pair in a string up to 10.5.8
  - the option `w` after `LIKE` and the other operators that are words, from 10.7 on
  - a `BETWEEN` that stays one on 10.4, as in the previous section
- A view doesn't show what the library has otherwise. If you want the text of a view that came from `view` or `expression`, look at the `text_warnings` next to it too, which are the warnings that only `compiled` gives. It is left out if there are none.
- A predicate that a binding makes from others, such as a compound of them, is compiled from its view, so the library can't say this of it. The bindings add the `text-differs` of the parts to the warnings of the whole. It isn't a part of the encoding, so it is lost when such a predicate is stored.
- A value is a real of 64 bits, so a 32-bit float is written with the digits of the double nearest to it, `0.1000000014901161` for 0.1, where NSPredicate writes `0.1`. There is no warning about this, since the float isn't known here.
- There is no warning about one difference. From 10.7.5 on, giving a value for the variable of a `SUBQUERY` puts it where the `SUBQUERY` names its variable, `SUBQUERY(l, 5, 5 == 1)`. Here the variable stays as it is, and nothing records that there was a value for it.
- A `CAST` of a number to a date outside of the years 0000 to 9999 is a constant in NSPredicate if it's from a format, `CAST(1000000000000.000000, "NSDate")`, and a function if it was made from its parts, `CAST(1000000000000, "NSDate")`. A view can't tell the two apart, and here both are written the first way.
- A `valueForKeyPath:` is written as `FUNCTION(a, "valueForKeyPath:" , "b")` if it has the `class_name` that says it was made with its selector, or if its argument is a key path, which no format gives it. Any other one is written as a key path, `a."b"`. Views from before there was a `class_name` don't have one, so they are written as key paths too.

### Equality and hashes of nodes

Two nodes are equal if they are of the same kind and all of their fields are equal, but for the `class_name` of a `function`. This is stricter than `isEqual:`. The integer 1, the real 1.0 and `true` are three different constants, and so are the reals `0` and `-0`. A NaN is equal to any other NaN. A set is equal to one that has the [same items](#sets). The library doesn't do this for you, so each binding has it on its own node types.

A predicate from a format is still compared by its `key`, since it also has a source. One without a source is compared by its nodes, and by the release that it was asked for, which is what `requested` has. So one of each is never equal, and one that was made for `27.3` isn't equal to one that was made for `27.3-26C60`. `==` on Rust's compiled predicates is always by the `key`.

The hash of a node is a 64-bit FNV-1a: start with `0xcbf29ce484222325`, and for each byte xor the byte in and multiply by `0x100000001b3`, keeping the lowest 64 bits. These are the bytes:

1. One byte for the kind of node, which is its `raw` in `view.yml`, or its `number` if it has no `raw`.
2. Each of its fields but `class_name` of a `function`, in the order they have in `view.yml`.

All of the numbers are 8 bytes long, with the lowest byte first:

| Field | Bytes |
| --- | --- |
| a node | the hash of that node, as a number. If there is none it is 0. |
| a list of nodes | how many there are, then each of them |
| one of the `enums` | the number |
| `text` | its length in bytes, then its UTF-8 |
| `bool` | one byte, 1 or 0 |
| `value` | one byte for its type, then what is in the next table |

| Type of value | Byte | Then |
| --- | --- | --- |
| nil | 0 | nothing |
| boolean | 1 | one byte, 1 or 0 |
| integer | 2 | the number, in two's complement |
| real | 3 | the 64 bits of the float, as a number. For any NaN they are `0x7ff8000000000000`. |
| string | 4 | the same as for `text` |
| date | 5 | its text in the form in [Values](#values), in UTC and without zeros at the end of the fraction, the same as for `text` |
| data | 6 | its length, then its bytes |
| array | 7 | how many values there are, then each of them with its type |
| dictionary | 8 | how many keys there are, then for each one the key as for `text` and its value with its type. The keys are in the order of their UTF-8 bytes. |
| set | 10 | how many different items there are, then the sum of their hashes, as a number. See [Sets](#sets). |

For example, the key path `a.b` is `03`, `03 00 00 00 00 00 00 00`, `61 2e 62`, and its hash is `253aa982ee986c08`.

#### Sets

Two sets are equal if each item of the one is equal to an item of the other. The order of the items makes no difference, and neither does an item that is there more than once. Two items are equal by the rule for constants, which goes by their types and has nothing to do with a release:

- They have the same type in the first table of [Values](#values). So 1, 1.0 and `true` are three different items, and so are 0, 0.0 and `false`.
- Two integers are equal if they are the same number, two strings if they have the same bytes in UTF-8, and two pieces of data if they have the same bytes. `é` as one character and as an `e` with an accent after it are two different strings.
- Two reals are equal if they have the same 64 bits, so 0.0 and -0.0 are different items. All NaNs are equal.
- Two dates are equal if they are the same nanosecond. A program can write one moment in several ways, so bring each date into the form in [Values](#values) before you compare or hash it: in UTC with a `Z`, and without zeros at the end of the fraction, or without a fraction if it is zero. `2026-01-01T02:00:00.500+02:00` is `2026-01-01T00:00:00.5Z`. This goes for every date in a node, not just for one in a set.
- Two arrays are equal if they have the same length and each value is equal to the one at the same place. Two dictionaries are equal if they have the same keys, and equal values for them. Two sets are equal by this rule again. An array and a set are never equal.

The hash doesn't depend on the order either. Leave out each item that is equal to another one, so that one of them stays. Then make a hash of each of the others on its own: start again with `0xcbf29ce484222325` and take the byte for its type and what comes after it in the table, as for the `value` of a constant but without the byte for the kind of node. Add these up and keep the lowest 64 bits. The bytes for the set are `0a`, the number of items that are left and that sum. For example, a constant with the set of 1 and 2 has the bytes `00`, `0a`, `02 00 00 00 00 00 00 00` and the sum of the hashes of `02 01 00 00 00 00 00 00 00` and `02 02 00 00 00 00 00 00 00`. Its hash is `afdf2618a781c46a`.

To compare two sets without comparing each item with each other, write each item as bytes so that two items are equal if their bytes are. Then you can sort them or put them in a hash table. The bytes are the ones above, but for a set that is in an item, however deep. There, the sum isn't enough, so write this instead:

1. The byte `0a`.
2. How many different items the set has. Write each of its items as bytes by this same rule, and leave out those whose bytes you already have. The number is how many are left, not how many there were.
3. The bytes of each item that is left, in the order of the bytes, one right after the other with nothing between them. Bytes are compared from the first one on as numbers from 0 to 255, and if one item is the beginning of another it comes first.

For example, the set of 2, 1 and 2 as an item of another set is `0a`, `02 00 00 00 00 00 00 00`, `02 01 00 00 00 00 00 00 00`, `02 02 00 00 00 00 00 00 00`. These bytes are only for comparing. The hash is always made with the sum, for a set in a set too.

The hash alone isn't enough to tell two items apart, and it is easy to make many items with the same one, so don't rely on it being different for data that others send you.

Take the items from the JSON for this, or from what a program gave you, and not from a set of your language that was made from them. Many languages have other rules about what is one item. In Python `{1, True, 1.0}` has one item, and in JavaScript a `Set` has one of 0 and -0, but the constant `{"set": [1, true, {"real": "1"}]}` has three. So if a predicate that you read has a set like that, keep its items as they are for writing, comparing and hashing the node, even if the set that you give to the program has fewer. A program in Python can't make a set with both 1 and `True`, so there it only comes from a predicate that was made elsewhere.

`spec/foundation/nspredicate/fixtures/node-equality.json` has pairs of constants, whether they are equal, and the hash of each as a node.

### Expressions

`expression` makes an expression from a format, as `expressionWithFormat:argumentArray:` does, and answers with its view. This is a view like the ones above, except that its root is an expression. NSExpression parses the text with ` == 1` after it and takes the left side, and so does the library, so `ANY a` is `a`. The position of an error is always in your text or at the end of it. If the text is a predicate the error is `not-an-expression`, which has no position. Foundation has this method since 10.6, so an earlier release gives the warning `extension-on-release`.

`expression_value` gives the value of an expression, as `expressionValueWithObject:context:` does with `variables` as the context. It takes any view of an expression, whether it comes from `expression` or is made from parts, and nothing about it is remembered. `release` is the release to behave as, so give the one you made the expression for. The value is encoded like any other, so an integer that doesn't fit into a signed 64-bit integer is a real. Where a `null` is NSNull to Foundation, as that of a key or a list is, `"null":"NSNull"` comes after it, and it isn't there for a nil, such as that of a missing key. If the view can't be used you get the error that `compile_view` gives, without a `release` in the response, and an error from getting the value has the phase `evaluate`.

`spec/foundation/nspredicate/fixtures/{parse,eval,recordings,examples,releases,compiled,view}.ndjson` hold one JSON object per line, generated from the Rust crate by `spec-tool fixtures` (don't edit them by hand): `{"id": string, "call": "parse"|"evaluate"|"releases"|"call", "request": string, "response": string, "hash"?: string, "format"?: string, "format_warnings"?: [string]}`.

- `request` and `response` are JSON strings holding the exact request text and response text. A binding passes `request` to the matching function verbatim, without parsing it and writing it again, which would break integers beyond 2^53 in some languages. It then compares what the function returns with `response` as a string.
- For `"call": "call"` the `request` is `{"op": string, "request": string}`: a binding passes the two strings to `call_json`, the inner `request` verbatim too.
- A line of `view.ndjson` which has a view in it also has a `hash`, the one of the view's root as 16 lowercase hex digits. The view is the object that comes after `{"view":` at the start of the `response`, or at the start of the inner `request` if the response doesn't start with that. Other members, such as `text_warnings`, can come after it. It is written the way the library writes it, so you can test that a binding reads it, writes the same text again and gets the same hash. The lines include every kind of node and every type of constant, also the ones that can't be compiled yet.
- A line of `compiled.ndjson` or `view.ndjson` which is about one predicate or expression also has its [text](#apples-text) as `format`, and the codes of the warnings about the text as `format_warnings` if there are any. It is that of the `compiled` in the `response`, or else of the one in the `request`, and for a line with neither that of its `view` at its `release`. You can test with it that a binding's `predicateFormat` and `description` say the same.
- For `"call": "releases"` the `request` is the empty string, meaning no request body: call `releases_json()`.
- `id` is unique across all files. Every object-shaped request that evaluates carries `"now": "2026-12-20T00:00:00Z"`; the ones that call `random()` or `randomn:` also have `random`, and the ones that aren't JSON objects (such as `[]`) have nowhere to put it, and one tests a `now` that isn't a time.

## Regular expressions and strings

`call_json` also has the operations of NSRegularExpression and of NSString's `compare:options:range:`. They don't have anything to do with predicates, and they behave as macOS 27.3 does.

| `op` | Request | Response |
| --- | --- | --- |
| `regex_info` | `{"pattern", "options"?}` | `{"groups","names"}`: the number of groups, and an object with the number of each group that has a name |
| `regex_matches` | `{"pattern", "options"?, "string", "matchingOptions"?, "range"?, "limit"?}` | `{"matches"}`: a list for each match with the location and the length of all of it, and then of each group |
| `regex_count` | the same without `limit` | `{"count"}` |
| `regex_replace` | the same without `limit`, and `template` | `{"string","count"}`: the new string, and how many matches were replaced |
| `regex_replacement` | `{"pattern", "options"?, "string", "match", "offset"?, "template"}` | `{"string"}`: what the template gives for one match, as `replacementStringForResult:inString:offset:template:` does |
| `regex_escape` | `{"string", "template"?}` | `{"string"}`, escaped for a pattern, or for a template if `template` is true |
| `string_compare` | `{"a", "b", "options"?, "range"?}` | `{"result"}`, which is -1, 0 or 1 |

- Every location and length is in UTF-16 units, also in Go, Rust and Python.
- `options` and `matchingOptions` are numbers with Apple's values, and 0 if they are left out. A bit that Apple doesn't have is an error, and so are `NSMatchingReportProgress` and `NSMatchingReportCompletion`.
- `range` is `[location, length]` and all of the string if it is left out. For `string_compare` it is a part of `a`, which is compared with all of `b`.
- `limit` is the most matches that you want, such as 1 for the first.
- A group that took no part in a match has -1 and 0. `match` is a list like the ones in `matches`, and can have more ranges than the pattern has groups, or fewer.
- A member that is null counts as left out.

A string can have half of a surrogate pair in it, such as when a range ends in the middle of an emoji. It is written as an escape, `\ud83d`, both in requests and in responses, and nothing else in a response is written that way. A lot of JSON readers replace it with U+FFFD or refuse it, so look for it if your language can't have such a string.

An error is `{"error":{"code","message","phase","values"}}`, without `warnings`. `values` has what is filled into the message, as strings. For `regex-invalid` that is `{"error":"U_REGEX_MISMATCHED_PAREN"}`, with ICU's name for what is wrong with the pattern. `phase` is `parse` for that code, `internal` for `internal-error`, `evaluate` for a search that was given up or an answer that can't be given, and `request` for the rest. `request-invalid` and `internal-error` don't have `values`.

`spec/foundation/regular-expressions.ndjson` and `spec/foundation/string-comparisons.ndjson` have questions with the answers of a Mac: `{"op", "request", "response"}`, or `"error"` with a code in place of the response. The library's response is the same text. `tools/compare-apple/run.sh --record` makes them, on a Mac with macOS 27.
