# Limits and performance

Nothing here stops a predicate from taking a long time, so if you evaluate predicates or data from people you don't trust, you need to put your own limit around it. A predicate can't do anything other than compute an answer from the object and variables you give it. It can't read files or call other code.

## Time

`CONTAINS` takes time proportional to the length of one string times the length of the other. `LIKE` and `MATCHES` are usually as fast as you'd expect, even for patterns which are slow in other regular expression engines, but there are patterns that nothing helps with, such as ones with a backreference. Those are given up on after 20 million steps and then don't match. NSPredicate does the same after about half a second, also for some patterns that this library finds a match for.

20 million steps is about half a second in Rust, Python, Java, Swift and Go, and can be up to three seconds with counted groups inside of counted groups. JavaScript runs WebAssembly, where it takes several times as long. That is for one match, and a predicate can have many.

Go is the only one where you can stop a call that has started. The methods of an [engine](beyond-apple.md#engines-in-go) take a context, and return an error when it is canceled or times out. In the other languages you have to run it in a process or a worker which you can kill.

Reading a set takes longer than reading a list with the same items, because they are put in order, whether the predicate uses it or not. Numbers in random order are the slowest that we found, at up to 20 times as long, which is about 40 milliseconds for 200,000 of them. If they are in order already it is less than twice as long. With the predicate it can be a bit more: a `SUBQUERY` over a set of such numbers took 26 times as long as over a list. It doesn't get out of hand for sets that are made to be slow, such as sets of sets or lists that are the same but for 1 and `true`, and neither does comparing thousands of sets with a large one, as `ANY l == s` or `SUBQUERY(l, $x, $x IN s)` can do. Inside of a `SUBQUERY` a set expression is worked out again for each item, so `SUBQUERY(l, $x, $x IN (l UNION m))` makes the set as often as `l` has items. Most of these take up to about 20 times as long as with lists, and the slowest that we found, small sets inside of each other five or six deep, about 70 times. On a Mac a large set of lists takes seconds, since each list is compared with each other.

## Sets with numbers that are equal to two others

On a Mac a number can be equal to two others that aren't equal to each other:

| Release | Number | Equal to each of these |
| --- | --- | --- |
| 10.4, 10.7 and later | a real from 2^53 up, such as 9007199254740992.0 | the integers that round to it, such as 9007199254740992 and 9007199254740993 |
| 10.5 to 10.7 | the integer 0 | 0.0 and -0.0, and `false` on 10.7 |
| 10.7 | the integer 1 | 1.0 and `true` |

A set of such numbers has the same items here as on a Mac. There are three differences, the first two only if the numbers are in lists, dictionaries or sets that are themselves items of a set:

- To tell which items are equal the library has to look for each item among the others, and it stops after a number of steps that grows with the size of the set, or of the value that it looks for. After that an item can count twice, `==` can be false for two sets that are equal on a Mac, and `IN` can be wrong, most of all false for an item of the set. It takes a large set to get there. With random numbers of the table, all was right for up to 200 lists of up to 30 numbers, or sets of up to 30 such lists. The first mistakes were an `IN` with 1,000 sets of twelve lists, and a count with 3,000 lists. In a set that was made for it `IN` was wrong with 250 lists of 21 numbers.
- Of the items that are equal a set keeps the first, so on a Mac the order in which a set was made can decide how many it has. {N.0, N, N+1} has one item and {N, N+1, N.0} has two, where N is 2^53. A set with these two sets has two items on a Mac and one here, because here they are the same set.
- `==` on a Mac only looks for the items of the left set in the right one. So {N, N+1} == {N.0, 5} is true and {N.0, 5} == {N, N+1} is false. Here both are false.

## Memory

Python, Java, Swift and Rust use your process's memory without any limit, and running out of it ends the program. In Java it isn't part of the heap, so `-Xmx` doesn't count it. A predicate can have a value from your object as often as it is written there, such as in `{a, a, a}`, and each of them is a copy. So a string of 1 MB that is written 1,600 times, in a format of less than 5 KB, takes 1.6 GB. Go stops at 1 GiB with an error, as below. If formats or objects come from other people, limit how long the formats and how large the objects can be.

The values that [`:=`](predicates.md#setting-a-variable) sets can take up to 32 MiB, together with a copy for each time that one comparison reads them. The same limit is for the items that a `SUBQUERY` goes through if the predicate makes them, as in `SUBQUERY({{a, b}}, $x, ...)`. Items that are in your object or your variables don't count, however large they are. Each item counts as 32 bytes, also inside of other items, and a string or data has its length on top of that. With `:=`, a list of 500,000 numbers fits if you read it once in a comparison. A dictionary counts as about 600 bytes more, and each of its keys as 32 and its length. They can also nest only 128 levels deep. If you go over you get the error `value-too-large`. Without this limit a short predicate with 30 times `$x := {$x, $x}` in it, or 30 times `SUBQUERY({{$x, $x}}, $y, ...)` inside of each other, would take many gigabytes. On a Mac there is no such limit, because both items are the same object there.

The texts that [`CAST(x, 'NSString')`](predicates.md#text-from-other-values), `description` and `@description` make of lists, sets and dictionaries have the same 32 MiB together with those values. Each one counts with its length until the comparison that it is made for is over, also if it is only a part of another text. So any number of comparisons can each make a text of 10 MB, and so can the predicate of a `SUBQUERY` for each item. The text of a single value, such as a string or a number, doesn't count. A list with the text of another list in it has each backslash of that twice, so without the limit a format of less than 1 KB could ask for a text that doesn't fit in any memory. If you go over you get the error `description-too-large`.

JavaScript uses WebAssembly, and Go has it translated to Go code. It has its own memory, which grows and never shrinks. Each instance of it runs one call at a time.

| | Instances | Most memory for each |
| --- | --- | --- |
| Go | One for each processor, up to 8 | 1 GiB |
| JavaScript | One for each thread | 4 GiB |

An instance which has more than 256 MiB after a call is thrown away and replaced. So in Go the worst case is 1 GiB for every instance while they are all making huge calls, and 256 MiB for each of them between calls. It can be about twice as much for a moment, because the memory is copied when it grows. You can change the number of instances for an engine you make yourself, with `foundation.NewEngine(ctx, foundation.WithInstances(2))`.

If a call runs out of memory it fails with `ErrTrapped` in Go or an `Error` in JavaScript, and the next call works normally. In a batch only that item fails, with the code `internal-error`. Go also refuses to send anything of 1 GiB or more, with `ErrRequestTooLarge`.

## Nesting

Predicates can have 256 levels of parentheses. Expressions can have fewer: 128 levels of parentheses, 85 function calls inside each other, 64 `TERNARY`s or `:=`s, 51 levels of `a & (a & ...)` and the like, or about 50 `SUBQUERY`s. Operators in a row count as well, so one expression can have 256 of `+` or `UNION`, or 85 of `|`. `AND` and `OR` don't. NSPredicate allows more than this. A predicate close to the limit can't always be put together again from its parts, for example one with `.(b)[0]` 129 times in a row. Storing and loading it works.

Lists can be nested 126 levels deep in the object, and dictionaries and sets 63. It is one or two fewer in variables and arguments. If you go over, you get the error `request-invalid` with a message about a recursion limit.

## Dates

Dates have to be in the years 0000 to 9999, which includes Foundation's `distantPast` and `distantFuture`.

Arithmetic and `CAST` can go past those years while evaluating, so `d < CAST(1700000000000, 'NSDate')` works. If the value of an expression is such a date you get the error `date-out-of-range`. If you take that predicate apart, the right side is a function expression, `castObject:toType:`, and not the constant date that it is on a Mac.

## Compiled predicates

A [stored](beyond-apple.md#storing-a-predicate) predicate can be up to 16 MiB. The values in it can be stored up to three times over, so one with a very long list can get there sooner than you'd think, and gives you the error `compiled-too-large`. In Rust you can make one that is larger, but you can't load it again after storing it.

Outside of Rust, the library remembers the last 1,024 predicates that were used, up to 4 MiB in total, so that they don't have to be sent for each call. If you go through more than that in turn, or have a predicate which is over 1 MiB by itself (about 27,000 strings of 10 characters each in a list), it is sent and read again every time. The answers are the same, but it can be slower than parsing the format each time. If that is you, use `evaluateMany` with one predicate before going on to the next.

## Batches

Batches are split up into calls of 1 MiB or 4,096 items, so you can pass as many objects as you like.

## Speed

Making a predicate once and using it again is always worth it, and a batch is faster again if you have many objects. How much depends on the language and the length of the predicate. [`tools/bench`](../tools/bench/README.md) has measurements and lets you run them on your own machine.

### Timed against a Mac

This is how long both take on the same Mac, an M4 Pro with macOS 27.3. The first number is NSPredicate and the second is this library, called from C.

| | Making it, µs | Evaluating it, µs | 10,000 objects, ms |
| --- | --- | --- | --- |
| The shortest, `a == 1` | 0.62 and 4.5 | 1.2 and 0.27 | 12 and 4.3 |
| Short, three comparisons with `AND` | 2.2 and 10 | 3.9 and 0.54 | 40 and 7.3 |
| 50 names with `OR`, where the last one matches | 43 and 103 | 57 and 2.6 | 565 and 28 |
| `IN` with a list of 1,000 strings | 145 and 632 | 16 and 3.1 | 155 and 33 |
| `SUBQUERY` over 20 items | 3.6 and 14 | 42 and 16 | 415 and 162 |
| A regular expression, `MATCHES` with a version number | 0.94 and 5.5 | 1.4 and 0.91 | 14 and 11 |
| Without case and accents, `CONTAINS[cd]` | 1.2 and 5.1 | 1.5 and 2.0 | 15 and 22 |

Evaluating is usually faster here, by the most where NSPredicate has many strings to compare. Of these only the comparison without case and accents is slower, about 1.4 times. The times include reading the object, which C passes as JSON, but not writing that JSON. The last column is one call for each object. A batch (`evaluate_many`) is faster again for most of these, such as 3.6 ms for the short one, but not for the `SUBQUERY`.

Making a predicate takes 2 to 7 times as long as with NSPredicate. That is because the library also writes the predicate as text, so that it can be [stored](beyond-apple.md#storing-a-predicate), along with its standard form and the keys it is compared by. You pay for this once for each predicate, so with 10,000 objects you won't notice it. If you only evaluate a predicate once, use the one-shot call (`moof_evaluate_json` in C), which doesn't write any of it. It takes between a third and one and a half times as long as making and evaluating an `NSPredicate`.

The shortest predicates, such as `TRUEPREDICATE` or `$x == 1`, can take NSPredicate less than 0.1 µs. A call of the library takes about 0.2 µs before it does anything, so there it is slower.

What you get in other languages is different:

- In Rust you pass a `Value` and there is no JSON, so the short predicate takes 0.2 µs to evaluate. Making it takes 2.1 µs, about the same as NSPredicate, because the text is only written when you ask for it.
- `CompiledPredicate` in Swift has to write the JSON from your dictionary, so the short predicate takes 2.9 µs to evaluate and 24 µs to make. Making the ones in the table takes 4 to 21 times as long as with NSPredicate. Evaluating them takes less time than NSPredicate does, except for the `SUBQUERY` (1.5 times as long, since its object is larger) and the comparison without case and accents (2.3 times).

Each thread keeps the last 32 patterns it used with `LIKE`, `MATCHES` and NSRegularExpression, if they aren't longer than 512 bytes. If you have a different pattern for every object they are compiled each time, which can take up to about 0.1 ms for one with `\w` or `\b` in it.

`tools/compare-apple/run.sh --timing` measures this on your own Mac. It asks both in turns, so it works on a Mac that is busy.

## Why Java needs version 25

The Java package calls the Rust library through Java's own interface to native code ([the foreign function and memory API](https://docs.oracle.com/en/java/javase/25/core/foreign-function-and-memory-api.html)), which older versions of Java don't have. It is final since Java 22. The minimum is 25 and not 22 because that is the newest version with long-term support, so there is one version to test. If you need 22, set `maven.compiler.release` in `bindings/java/pom.xml` to that. It should work, but it hasn't been tried.

There was a version for older ones which was tried and tested too. This is how it worked and why it was replaced, in case you wonder or somebody needs it again.

**It ran WebAssembly.** The build turned `core.wasm`, the module that the Go code is made from, into JVM classes with [Chicory](https://chicory.dev). There was no native code, so one jar worked on every platform that has Java, and a crash or a lack of memory in the library could only end the call and not the whole program. But it took about 10 times as long: 14 µs instead of 1.5 µs to evaluate a short predicate, and 28 µs instead of 3.6 µs to parse and evaluate one.

These are the parts it had:

- `chicory-compiler-maven-plugin` in `pom.xml` made the class `Core` from `core.wasm`, with `interpreterFallback` set to `FAIL`, and `com.dylibso.chicory:runtime` was a dependency.
- An instance of the module runs one call at a time, so there was a pool of up to 8, and each call ran on a thread with a large stack, since the module's functions use the Java stack.
- The module has no clock and no random numbers, so each request had `now`, and `random` if the predicate asked for it. See [`spec/foundation/wire.md`](../spec/foundation/wire.md).
- Java never compiles a method of more than 8,000 bytes, and one that large in the middle of every evaluation makes them all several times as slow. So no function of the module could be that large, and a test looked at their sizes. `tools/build-wasm-raw.sh --sizes` lists the largest ones.

**Java 21** passed all of the tests that way. It only needed a lower `maven.compiler.release`.

**Java 17** has a bug in its JIT compiler (C2). When it compiles a function of the module while that function is in the middle of a long loop (on-stack replacement), the function can return a wrong result. After that the module crashes, or keeps going and gives wrong answers. Reading a format of 100,000 characters was enough to cause it in 9 of 10 runs. Keeping that one function out of the JIT would only have hidden the others.

So on anything older than Java 21 the module was interpreted instead. The answers were right, but calls took 10 to 40 times as long again, and a regular expression that ran until its limit took minutes. For that `core.wasm` has to be in the jar, because the module that `Core.load()` gives has no code in it and the interpreter needs the code. It is read with `Parser.parse`, and `withMachineFactory(Core::create)` is left out.

## Stack size in Rust

This only matters if you use the Rust crate directly on threads with small stacks. The most deeply nested predicate that parses needs up to 640 KB of stack in a release build, depending on the platform, and a few MB in a debug build. Threads started by Rust have 2 MB, and the main thread on Windows has 1 MB. A thread which macOS starts outside of Rust only has 512 KB, which is barely enough.

The other languages take care of this themselves.
