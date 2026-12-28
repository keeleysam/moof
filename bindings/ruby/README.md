# moof

moof helps you know what Apple will say. It has parts of macOS and iOS that are useful in other places too, and gives you the answers that Apple's own code would, on macOS, Linux and Windows:

- `NSPredicate`, which parses predicate format strings and evaluates them against your own data, as any macOS release since 10.4 does, or the iOS release that goes with it
- `NSRegularExpression`, which finds and replaces text with the regular expressions that Apple's systems have
- `compare:options:` of `NSString`, including comparing by the numbers in a string
- `system.compareVersions` of Installer JS, which is how the scripts in an installer package compare versions

It doesn't use any of Apple's code, and is tested against answers that were recorded from Macs and from iOS. It isn't made by Apple or affiliated with it.

```sh
gem install moof
```

It needs Ruby 3.0 or newer, or 2.6 or 2.7 with [one more step](https://github.com/keeleysam/moof/blob/main/docs/installing.md#ruby), so the one that comes with macOS works too. There are gems for macOS, Linux (with glibc 2.28 or newer) and Windows (Ruby 3.1 or newer).

## Predicates

```ruby
require "moof"
include Moof::Foundation

p = NSPredicate.predicate_with_format('machine_type == "laptop" AND os_vers BEGINSWITH "14."')
puts p.evaluate_with_object({ "machine_type" => "laptop", "os_vers" => "14.8.7" }) # true
```

The keys of a hash can be symbols too, and a predicate can be used as a block:

```ruby
macs = [{ name: "a", ram: 16 }, { name: "b", ram: 64 }]
puts macs.select(&NSPredicate.predicate_with_format("ram >= %@", 32)).inspect # only b
```

Variables come after the object:

```ruby
p = NSPredicate.predicate_with_format("ram >= $least")
puts p.evaluate_with_object({ ram: 64 }, { least: 32 }) # true
```

NSPredicate changes between macOS releases, and you can pick the one to behave as, from Mac OS X 10.4 on:

```ruby
NSPredicate.predicate_with_format('name ==[c] "ana"', release: "10.5.8")
# PredicateParseError: NSPredicate on 10.5.8-9L31a doesn't parse this predicate
```

`evaluate_with_object` raises a `PredicateEvaluationError` where NSPredicate would raise an exception. `evaluate_detailed` returns the error, and has the warnings.

## Regular expressions

```ruby
re = NSRegularExpression.new('(?<major>\d+)\.(\d+)')
puts re.first_match_in_string("macOS 14.8").text("major") # 14
```

## Comparing versions

`NSNumericSearch` and Installer JS don't always agree:

```ruby
puts Moof::InstallerJS.compare_versions("1.0", "1") # 0
puts compare("1.0", "1", NSNumericSearch) # 1, which is NSOrderedDescending
```

## What it doesn't have

Building a predicate from its parts, taking one apart and evaluating many at once are in the other languages, but not in Ruby.

## Documentation

These don't have examples in Ruby, but the names are the same as in Python.

- [Predicates](https://github.com/keeleysam/moof/blob/main/docs/predicates.md)
- [Regular expressions](https://github.com/keeleysam/moof/blob/main/docs/regular-expressions.md)
- [Comparing strings and versions](https://github.com/keeleysam/moof/blob/main/docs/comparing-strings.md)
- [Differences from Apple](https://github.com/keeleysam/moof/blob/main/docs/differences.md)
