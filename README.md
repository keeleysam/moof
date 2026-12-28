# moof

moof helps you know what Apple will say. It has parts of macOS and iOS that are useful in other places too, such as predicates and regular expressions, and gives you the answers that Apple's own code would. It works on macOS, Linux and Windows.

It doesn't use any of Apple's code. Instead it is tested against answers that were recorded from Macs and from iOS.

It has:

| | What it does | Where |
| --- | --- | --- |
| [`NSPredicate`](#predicates) | Parses predicate format strings and evaluates them against your own data, as any macOS release since 10.4 does, or the iOS release that goes with it | Every language |
| [`NSRegularExpression`](#regular-expressions) | Finds and replaces text with the regular expressions that Apple's systems have | Python, Go, Rust, Ruby, JavaScript, Java, Perl, PHP |
| [`compare:options:`](#comparing-strings-and-versions) | Compares strings the way `NSString` does, including by the numbers in them | Python, Go, Rust, Ruby, JavaScript, Java, Perl, PHP |
| [`system.compareVersions`](#comparing-strings-and-versions) | Compares versions the way the scripts in an installer package do | Python, Go, Rust, Ruby, JavaScript, Java, Swift, Perl, PHP |

The first three are part of Apple's Foundation, so they are in `foundation`, and the last one is part of Installer JS, so it is in `installerjs`. They have the names that Apple gave them. Swift has the second and third in its own Foundation, [on Linux and Windows too](docs/swift.md#regular-expressions-and-comparing-strings).

This project isn't made by Apple or affiliated with it.

## Installing

Python 3.10 or newer:

```sh
pip install moof
```

Go 1.25 or newer, without cgo or dependencies:

```sh
go get github.com/keeleysam/moof/foundation
```

Rust:

```sh
cargo add moof
```

Ruby 3.0 or newer, and [with one more step](docs/installing.md#ruby) also the Ruby 2.6 that comes with macOS:

```sh
gem install moof
```

Node 22 or newer, from the release on GitHub:

```sh
npm install https://github.com/keeleysam/moof/releases/download/v0.1.0/keeleysam-moof-0.1.0.tgz
```

There are also packages for Swift, Java, Perl and PHP and a C library, which you have to build yourself. [Installing](docs/installing.md) has how to do that, and a complete program in each language.

## Predicates

NSPredicate format strings turn up all over the place: Munki conditions, `log show --predicate`, Spotlight searches, iOS and Mac apps, app configs and all kinds of MDM products. They are hard to do anything with outside of Apple's systems though, because Foundation on Linux and Windows has the `NSPredicate` class but can't parse a format string.

```python
from moof.foundation import NSPredicate

p = NSPredicate.predicate_with_format('machine_type == "laptop" AND os_vers BEGINSWITH "14."')
print(p.evaluate_with_object({"machine_type": "laptop", "os_vers": "14.8.7"}))  # True
```

The same in Go:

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
	ok, err := p.EvaluateWithObject(map[string]any{"machine_type": "laptop", "os_vers": "14.8.7"})
	fmt.Println(ok, err) // true <nil>
}
```

NSPredicate also changes between releases, so a predicate which works on your Mac may not even parse on an older one. You can pick the macOS release to behave as. For iOS, pick the macOS release that goes with it, such as 14 for iOS 17, since they have the same Foundation.

```python
NSPredicate.predicate_with_format('name ==[c] "ana"', release="10.5.8")
# PredicateParseError: NSPredicate on 10.5.8-9L31a doesn't parse this predicate
```

You can also take a predicate apart, build one from parts, get the value of an `NSExpression`, or store a predicate in one language and load it in another. [Predicates](docs/predicates.md) has all of that, and what doesn't work.

## Regular expressions

A pattern that works in a Mac or iOS app doesn't always do the same in Python's `re` or Go's `regexp`. `NSRegularExpression` uses ICU's syntax, and so does this one:

```python
from moof.foundation import NSRegularExpression

re = NSRegularExpression(r"(?<major>\d+)\.(\d+)")
for match in re.matches_in_string("macOS 14.8 and 15.4"):
    print(match.text("major"), match.text(2))
# 14 8
# 15 4
```

Ranges are in UTF-16 units, as they are in an `NSRange`, and you can also get the text or the positions that your language uses. See [Regular expressions](docs/regular-expressions.md).

## Comparing strings and versions

A lot of code for Apple's systems compares version strings with `NSNumericSearch`, while the scripts in installer packages use `system.compareVersions`. The two don't always agree:

```python
from moof.foundation import NSNumericSearch, compare
from moof.installerjs import compare_versions

print(compare("10.9", "10.10", NSNumericSearch).name, compare_versions("10.9", "10.10"))  # NSOrderedAscending -1
print(compare("1.0", "1", NSNumericSearch).name, compare_versions("1.0", "1"))  # NSOrderedDescending 0
```

[Comparing strings](docs/comparing-strings.md) has the other options, and [more about versions](docs/comparing-strings.md#comparing-versions).

## Does it really match Apple?

Mostly, and where it doesn't, that is [written down](docs/differences.md).

For predicates, about 45,000 questions were put to the real NSPredicate on 16 macOS releases from 10.4.11 to 27.3 RC and on iOS 17.5 and 26.5, and the tests compare moof with the answers. On 10.6 and newer about 1% of them are different, and most of those are syntax and functions that aren't supported, so you get an error and not a wrong answer. On 10.4 and 10.5 it is about 1.7%. [How it's tested](docs/testing.md) has the details, including which releases weren't recorded.

Regular expressions and comparing strings behave as on macOS 27.3. Those were compared with a Mac using millions of random patterns and strings, and the few differences that turned up are fixed or written down as well.

## Documentation

- [Installing](docs/installing.md), with a program to start from in each language
- [Predicates](docs/predicates.md): arguments, variables, values, errors and warnings
- [Choosing a macOS release](docs/releases.md) for a predicate
- [Beyond Apple's API](docs/beyond-apple.md): batches, storing, comparing and printing predicates, engines in Go, C
- [Regular expressions](docs/regular-expressions.md)
- [Comparing strings and versions](docs/comparing-strings.md)
- [Swift](docs/swift.md), including Apple's own classes on Linux and Windows
- [Differences from Apple](docs/differences.md)
- [Limits and performance](docs/limits.md), which you should read before using predicates or patterns from people you don't trust
- [How it's tested](docs/testing.md)
- [Contributing](docs/contributing.md)

## License

MIT. The regular expression engine is a port of ICU, so ICU's licenses apply to it as well, and to anything you build with this library. `THIRD-PARTY-NOTICES.txt` has those and the licenses of the other code which is compiled in. The Python wheels also have [UniFFI](https://github.com/mozilla/uniffi-rs) in them, which is MPL-2.0. Its terms only cover UniFFI's own code.

The predicates in `spec/foundation/nspredicate/examples/`, and the test fixtures made from them, come from other projects and documentation and belong to them. [Its README](spec/foundation/nspredicate/examples/README.md#licenses) has where each one is from and its license. They are only for testing and aren't in any of the packages.
