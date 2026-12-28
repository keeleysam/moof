# uregex

This is a port of the regular expression engine from ICU 78.1 to Rust. `NSRegularExpression` and NSPredicate's `MATCHES` use ICU, so this is for when you need the same answer that they give. If you just need regular expressions, use the `regex` crate, which is faster and never backtracks.

It has no dependencies and no unsafe code, and doesn't need `std`.

The source is in `rust/core/src/uregex`, because the core has it as a module. This crate is built from the same files.

```rust
use uregex::{Flags, Limits, Regex};

let regex = Regex::new(r"(?<year>\d{4})-(?<month>\d{2})", Flags::NONE)?;
let found = regex.find_at("due 2025-11-30", 0, Limits::default())?.unwrap();
assert_eq!(found.range(), 4..11);
assert_eq!(found.group(regex.group_number("month").unwrap()), Some(9..11));

// This has to match all of the text, the same as uregex_matches.
assert!(Regex::new(r"stra(ss|ß)e", Flags::CASE_INSENSITIVE)?.is_full_match("STRASSE", Limits::default())?);

// Errors have ICU's names.
assert_eq!(Regex::new("(a", Flags::NONE).unwrap_err().kind.icu_name(), "U_REGEX_MISMATCHED_PAREN");
# Ok::<(), uregex::Error>(())
```

`is_full_match_utf16` and `find_at_utf16` take UTF-16, including unpaired surrogates. `Limits` sets when to give up on a match. The stack size is limited by default, to the same size as ICU's, and the number of steps isn't. `Set`, `property` and some other functions give you the Unicode 17 properties that the character classes use.

`matches_utf16` gives you every match in a `Region`, which can have anchoring and transparent bounds. It searches as `NSRegularExpression` does, which has consequences where a region divides a surrogate pair: ICU has one matcher for text that is all in memory and another for text that isn't, and Foundation gets the second one until ICU has seen the text. The two don't agree about half a pair, so the first match can take in a whole character that the region divides, and later ones don't. There is no replacing and no splitting.

## Older versions of ICU

`Regex::for_icu(40, pattern, flags)` reads a pattern the way ICU 4.0 does. This works back to ICU 3.2, and covers which escapes and properties exist, how sets in brackets are read, what ignoring case does with `ß` and `ﬁ`, what `\X` and `\b` do, which characters were in its version of Unicode, and what Apple's own characters were with `Flags::APPLE_CHARACTERS`. A character that was there has its properties from Unicode 17, so changes to a property over the years aren't covered. This was checked with about 5,000 patterns and texts against the ICU in 16 releases of macOS, from 10.4 to 27.3.

## Where it differs from ICU

- **Slow patterns.** ICU tries every possible way to match. `(a+)+b` on 30 `a`s takes it about 20 seconds, and twice as long for each `a` after that. This engine starts to remember what has failed after a number of steps, so it takes a few hundredths of a second and gives the same answer.
- **Endless loops.** ICU never gets out of a loop such as `(?:)++`, and reports `U_REGEX_STACK_OVERFLOW`. A full match does the same here with very few exceptions, but a search ends the loop and gives an answer.
- **`\N{...}`.** There is no table of character names, so a pattern with `\N{LATIN SMALL LETTER A}` is refused with `U_UNSUPPORTED_ERROR`.
- **`(?w)`.** ICU has dictionaries to find the words in Thai, Lao, Khmer, Burmese, Chinese and Japanese. Here nearly every character of those is a word.
- **Empty patterns** are accepted, like in ICU's C++ class. The C function `uregex_open` refuses them.

## Patterns you don't trust

There are still patterns which take forever, so set a limit such as `Limits::default().steps(20_000_000)`, which stops after a second or so. The ones to worry about have a backreference, look-arounds inside of look-arounds such as `(?=a*?(?=a*?(?=a*?b)))`, or counted loops inside of counted loops such as `((a{1,100}){1,100}){1,100}b`.

## How it is tested

`cargo test` runs ICU's own test file, `regextst.txt`. `tools/uregex-compare/run.sh` asks ICU 78 and this crate the same random questions, and two million of those gave no differences other than the ones above. It gives ICU the text for a search in the same way that Foundation does. `tools/uregex-tables/build.sh` makes the Unicode tables from ICU's data.

## License

The engine is a translation of ICU's source code and the tables come from its data. Those parts are under the Unicode license, and the ICU license for the code from before 2016 (`LICENSE-UNICODE` and `LICENSE-ICU`). The rest is MIT.
