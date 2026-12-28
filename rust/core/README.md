# moof

moof helps you know what Apple will say. It has parts of macOS and iOS that are useful in other places too, and gives you the answers that Apple's own code would. It works on macOS, Linux and Windows.

| | What it does |
| --- | --- |
| `foundation::NSPredicate` | Parses predicate format strings and evaluates them against your own data, as any macOS release since 10.4 does, or the iOS release that goes with it |
| `foundation::NSRegularExpression` | Finds and replaces text with the regular expressions that Apple's systems have |
| `foundation::compare` | Compares strings the way `NSString` does, including by the numbers in them |
| `installerjs::compare_versions` | Compares versions the way the scripts in an installer package do |

It doesn't use any of Apple's code. Instead it is tested against answers that were recorded from Macs and from iOS. This project isn't made by Apple or affiliated with it.

```sh
cargo add moof
```

## Predicates

```rust
use moof::foundation::{NSPredicate, ReleaseRequest, Value, Variables};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let p = NSPredicate::predicate_with_format("machine_type == 'laptop' AND os_vers BEGINSWITH '14.'", &[], &ReleaseRequest::LatestStable)?;
    let mac = Value::Dictionary([("machine_type".into(), Value::String("laptop".into())), ("os_vers".into(), Value::String("14.8.7".into()))].into());
    assert!(p.evaluate_with_object(&mac, &Variables::new())?);
    Ok(())
}
```

With `ReleaseRequest::Named("10.9".into())` in place of `LatestStable` it behaves as OS X 10.9 does.

## Regular expressions

```rust
use moof::foundation::{NSMatchingOptions, NSRegularExpression, NSRegularExpressionOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let re = NSRegularExpression::regular_expression_with_pattern(r"(?<major>\d+)\.(\d+)", NSRegularExpressionOptions::CASE_INSENSITIVE)?;
    let replaced = re.string_by_replacing_matches_in_string("macOS 14.8", NSMatchingOptions::default(), None, "$2 of $1")?;
    assert_eq!(replaced, "macOS 8 of 14");
    Ok(())
}
```

## Comparing versions

`NSNumericSearch` and Installer JS don't always agree:

```rust
use moof::foundation::{compare, NSComparisonResult, NSStringCompareOptions};
use moof::installerjs::compare_versions;
use std::cmp::Ordering;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(compare_versions("1.0", "1"), Ordering::Equal);
    assert_eq!(compare("1.0", "1", NSStringCompareOptions::NUMERIC, None)?, NSComparisonResult::OrderedDescending);
    Ok(())
}
```

## Documentation

- [Predicates](https://github.com/keeleysam/moof/blob/main/docs/predicates.md)
- [Regular expressions](https://github.com/keeleysam/moof/blob/main/docs/regular-expressions.md)
- [Comparing strings and versions](https://github.com/keeleysam/moof/blob/main/docs/comparing-strings.md)
- [Differences from Apple](https://github.com/keeleysam/moof/blob/main/docs/differences.md)
- [Limits and performance](https://github.com/keeleysam/moof/blob/main/docs/limits.md), which you should read before using predicates that you don't trust

The regular expressions are a port of ICU's, so the crate has ICU's licenses next to its own, which is MIT.
