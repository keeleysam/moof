# Changelog

## 0.1.0 (unreleased)

This is the first version. It has:

- Parsing and evaluating of NSPredicate format strings, for Rust, Python, JavaScript (Node), Go, Java, Swift, Ruby, PHP and C, on macOS, Linux and Windows, and for Perl on macOS and Linux.
- Warnings from parsing and from predicates, such as for `size == 10`, which NSPredicate doesn't read as a key called `size`.
- A choice of which macOS release to behave as, with 24 recorded releases from 10.4.11 to 27.3 RC.
- `NSPredicate(format:)`, `NSComparisonPredicate`, `NSCompoundPredicate` and `NSExpression` in Swift on Linux and Windows, so that code written for a Mac compiles there. A predicate can compare any object, such as a `URL`, a `UUID` or one of your own, and read the keys of yours if they adopt `PredicateObject`, also if they lead back to each other. An `NSExpression` gives you the same object back.
- In Swift only what a predicate reads of an object is looked at, so large lists or data under other keys cost nothing.
- `NSComparisonPredicate`, `NSCompoundPredicate` and `NSExpression`, to take predicates apart, to build them, and to get the value of an expression, in every language but Ruby, Perl and PHP.
- Variables, both when evaluating and filled in permanently.
- [Sets as values](docs/predicates.md#sets), in objects, arguments, variables and constants: a `Set` in JavaScript, Java, Swift and Ruby, `NSSet` in Python, Go, Perl and PHP, `Value::Set` in Rust and `{"set": [...]}` in the JSON.
- The operators `&`, `|`, `^`, `~`, `<<` and `>>` between the bits of numbers.
- `UNION`, `INTERSECT` and `MINUS`, and `@unionOfObjects` and the operators like it.
- `TERNARY(predicate, a, b)`, subscripts which are any expression, such as `a[$i + 1]`, and `ANYKEY`, which only Spotlight can evaluate.
- `:=`, to set a variable while evaluating.
- `random()` and `randomn:`, with an option `random` for the seed, so that you can get the same numbers again.
- `FUNCTION` with the methods that key paths read, such as `FUNCTION(name, 'uppercaseString')`, and `CAST` of lists, dictionaries, dates and data to the text that they have on each release.
- `NSRegularExpression` and `compare:options:` in Python, Go, Rust, Ruby, JavaScript, Java, Perl and PHP.
- [`system.compareVersions` of Installer JS](docs/comparing-strings.md#comparing-versions) in Python, Go, Rust, Ruby, JavaScript, Java, Swift, Perl and PHP.
- Constructors for the set expressions, `TERNARY` and `ANYKEY`, under Apple's names, in Python, JavaScript, Go, Java and Swift.
- Batches, and storing a predicate in one language to load it in another.
- Comparing predicates, including the way that Apple's `isEqual:` does it, and printing them in a standard form.
- `MATCHES` with ICU's regular expressions, from a port of ICU 78.1.
- `predicateFormat` in every language, which is the text that Apple's has on each release (all but about 1 in 330 of the recorded ones), and `description` of predicates and expressions, so that printing one gives the same as on a Mac.
- Recorded answers from the real NSPredicate which everything is tested against, and `tools/compare-apple` to compare with the Mac you are on.

[Differences from Apple](docs/differences.md) has what doesn't work, and [Limits and performance](docs/limits.md) has what to look out for with untrusted predicates.
