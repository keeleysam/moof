# moof

moof helps you know what Apple will say. It has parts of macOS and iOS that are useful in other places too, and gives you the answers that Apple's own code would, on macOS, Linux and Windows:

- `NSPredicate`, which parses predicate format strings and evaluates them against your own data, as any macOS release since 10.4 does, or the iOS release that goes with it
- `NSRegularExpression`, which finds and replaces text with the regular expressions that Apple's systems have
- `compare:options:` of `NSString`, including comparing by the numbers in a string
- `system.compareVersions` of Installer JS, which is how the scripts in an installer package compare versions

It doesn't use any of Apple's code, and is tested against answers that were recorded from Macs and from iOS. It isn't made by Apple or affiliated with it.

```sh
pip install moof
```

## Predicates

```python
from moof.foundation import NSPredicate

p = NSPredicate.predicate_with_format('machine_type == "laptop" AND os_vers BEGINSWITH "14."')
print(p.evaluate_with_object({"machine_type": "laptop", "os_vers": "14.8.7"}))  # True
```

NSPredicate changes between macOS releases, and you can pick the one to behave as, from Mac OS X 10.4 on:

```python
NSPredicate.predicate_with_format('name ==[c] "ana"', release="10.5.8")
# PredicateParseError: NSPredicate on 10.5.8-9L31a doesn't parse this predicate
```

## Regular expressions

```python
from moof.foundation import NSRegularExpression

re = NSRegularExpression(r"(?<major>\d+)\.(\d+)")
print(re.first_match_in_string("macOS 14.8").text("major"))  # 14
```

## Comparing versions

`NSNumericSearch` and Installer JS don't always agree:

```python
from moof.foundation import NSNumericSearch, compare
from moof.installerjs import compare_versions

print(compare_versions("1.0", "1"))  # 0
print(compare("1.0", "1", NSNumericSearch).name)  # NSOrderedDescending
```

## Documentation

- [Predicates](https://github.com/keeleysam/moof/blob/main/docs/predicates.md)
- [Regular expressions](https://github.com/keeleysam/moof/blob/main/docs/regular-expressions.md)
- [Comparing strings and versions](https://github.com/keeleysam/moof/blob/main/docs/comparing-strings.md)
- [Differences from Apple](https://github.com/keeleysam/moof/blob/main/docs/differences.md)
