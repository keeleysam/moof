# Choosing a macOS release

NSPredicate has changed a lot since Mac OS X 10.4. For example, `name ==[c] "ana"` doesn't parse on 10.5, and `os_vers > 14` where `os_vers` is a string is true from 10.10.5 to 12.7.6 but raises an exception on newer releases. If you are checking predicates which will run on somebody's Mac, tell the library which release that Mac has:

| Language | Make a predicate for 14.8.7 |
| --- | --- |
| Python | `NSPredicate.predicate_with_format(format, *arguments, release="14.8.7")` |
| JavaScript | `NSPredicate.predicateWithFormat(format, args, { release: "14.8.7" })` |
| Go | `engine.PredicateWithFormat(ctx, format, args, foundation.ForRelease("14.8.7"))` |
| Java | `NSPredicate.predicateWithFormat(format, args, "14.8.7")` |
| Swift | `CompiledPredicate(format: format, argument, release: "14.8.7")` |
| Ruby | `NSPredicate.predicate_with_format(format, *arguments, release: "14.8.7")` |
| Perl | `NSPredicate->predicate_with_format($format, \@arguments, release => "14.8.7")` |
| PHP | `NSPredicate::predicateWithFormat($format, $arguments, release: "14.8.7")` |
| Rust | `NSPredicate::predicate_with_format(format, &arguments, &ReleaseRequest::Named("14.8.7".into()))` |

In Go you need an engine for this, which you get from `foundation.SharedEngine()` ([more about engines](beyond-apple.md#engines-in-go)).

For a predicate that will run on iOS, name the macOS release that goes with it, such as 14.8.7 for iOS 17 or 26.6.2 for iOS 26. They have the same Foundation. iOS 27.0 was asked everything that macOS 27.0.1 was, and [all of the answers were the same](testing.md#what-was-recorded).

If you don't say, you get 27.2.1, which is the newest one in the list below that isn't a beta or release candidate. The default will move when newer releases are added, so name one if you need the same behavior after an upgrade of this library.

If the format doesn't parse on that release you get an error, with the phase `parse` and usually no position.

Every known change between releases is listed in [`spec/foundation/nspredicate/apple-version-differences.yml`](../spec/foundation/nspredicate/apple-version-differences.yml), with examples.

## Releases you can name

These are the ones which answers were recorded from. On macOS 13 through 26 that was a smaller set of questions, and the larger set was recorded on iOS 17.5 and 26.5 in place of macOS 14 and 26 ([more about that](testing.md#what-was-recorded)):

| Mac OS X, OS X, macOS 10 | macOS 11 to 15 | macOS 26 and 27 |
| --- | --- | --- |
| 10.4.11, 10.5.8, 10.6.8, 10.7.5, 10.8.5, 10.9.5, 10.10.5, 10.11.6, 10.12.6, 10.13.6, 10.14.6, 10.15.8 | 11.7.11, 12.7.6, 13.7.4, 14.8.7, 15.4, 15.6.1 | 26.0, 26.3.1, 26.6.2, 27.0.1, 27.2.1, 27.3 RC |

Each has a version, a build and a full name with both, such as `14.8.7-23J520`, and any of them will work. The `releases` function lists them all.

You can name a release that isn't in the list and you'll get the closest one:

| You ask for | You get |
| --- | --- |
| Just the major version, such as `15` | The newest recorded one, 15.6.1. `27` is 27.2.1, because the release candidate has to be named exactly. |
| `27.0` | 27.0.1 |
| A release between two recorded ones, or newer than all of them, such as `15.5` | The recorded one before it, 15.4, with the warning `release-not-recorded` |
| `10.4.1` to `10.4.10` | 10.4.11, with the warning `release-older-than-recordings` |
| Anything before 10.4 | The error `release-before-nspredicate`, since NSPredicate was new in 10.4 |
| Something which isn't a version | The error `release-invalid` |

Watch out for `15.0`, which is a specific release older than 15.4, so you get 14.8.7 for it. `27.3` is the release candidate, build 26C60.

The warnings are on the predicate as `warnings`. [Warnings](predicates.md#warnings) has an example.

## Changing the release of a predicate

`withRelease` (`with_release` in Python and Rust) gives you a copy of a predicate which behaves as another release. If that release can't parse the format, it fails with `release-doesnt-parse`. This is an easy way to check one predicate against every macOS release you support:

```python
from moof.foundation import NSPredicate, PredicateParseError

p = NSPredicate.predicate_with_format("name ==[c] 'ana'")
for release in ["10.5.8", "10.6.8", "14.8.7"]:
    try:
        print(release, p.with_release(release).evaluate_with_object({"name": "Ana"}))
    except PredicateParseError as e:
        print(release, e.code)
```

This prints:

```
10.5.8 release-doesnt-parse
10.6.8 True
14.8.7 True
```

Keep the original if you want to try several releases, and don't go from one copy to the next. A predicate that is [built from parts](predicates.md#predicates-from-parts) has no format to start again from, so what an older release drops is gone. For example, 10.5.8 ignores the `[c]` in `a ==[c] "B"`, and it is still missing if you then change that copy to 27.3.
