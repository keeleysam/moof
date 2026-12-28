# Regular expressions

`NSRegularExpression` is here in Python, Go, Rust, Ruby, JavaScript, Java, Perl and PHP, in `moof.foundation`, the `foundation` package, `moof::foundation`, `Moof::Foundation`, `@keeleysam/moof/foundation`, `net.keeley.moof.foundation`, `Moof::Foundation` again and `Moof\Foundation`, with Apple's names in each language's casing. It behaves as on macOS 27.3. The patterns and templates are ICU's, as they are on a Mac.

In Swift use the one in Foundation, which gives the same answers on Linux and Windows [with a few exceptions](swift.md#regular-expressions-and-comparing-strings).

Python:

```python
from moof.foundation import NSRegularExpression, NSRegularExpressionCaseInsensitive

re = NSRegularExpression(r"(?<major>\d+)\.(\d+)", NSRegularExpressionCaseInsensitive)
for match in re.matches_in_string("macOS 14.8 and 15.4"):
    print(match.text(0), match.text("major"), match.text(2))
# 14.8 14 8
# 15.4 15 4
print(re.string_by_replacing_matches_in_string("macOS 14.8", template="$2 of $1"))  # macOS 8 of 14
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
	re, err := foundation.RegularExpressionWithPattern(`(?<major>\d+)\.(\d+)`, foundation.NSRegularExpressionCaseInsensitive)
	if err != nil {
		log.Fatal(err)
	}
	matches, err := re.MatchesInString("macOS 14.8 and 15.4", 0)
	if err != nil {
		log.Fatal(err)
	}
	for _, match := range matches {
		major, _ := match.TextWithName("major")
		minor, _ := match.Text(2)
		fmt.Println(major, minor)
	}
	// 14 8
	// 15 4
}
```

Rust:

```rust
use moof::foundation::{NSMatchingOptions, NSRegularExpression, NSRegularExpressionOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let re = NSRegularExpression::regular_expression_with_pattern(r"(?<major>\d+)\.(\d+)", NSRegularExpressionOptions::CASE_INSENSITIVE)?;
    let replaced = re.string_by_replacing_matches_in_string("macOS 14.8", NSMatchingOptions::default(), None, "$2 of $1")?;
    println!("{replaced}"); // macOS 8 of 14
    Ok(())
}
```

JavaScript:

```js
import { NSRegularExpression, NSRegularExpressionCaseInsensitive } from "@keeleysam/moof/foundation";

const re = new NSRegularExpression(String.raw`(?<major>\d+)\.(\d+)`, NSRegularExpressionCaseInsensitive);
for (const match of re.matchesInString("macOS 14.8 and 15.4")) console.log(match.text("major"), match.text(2));
// 14 8
// 15 4
console.log(re.stringByReplacingMatchesInString("macOS 14.8", 0, null, "$2 of $1")); // macOS 8 of 14
```

Java:

```java
import net.keeley.moof.foundation.NSRegularExpression;
import net.keeley.moof.foundation.NSRegularExpressionOptions;
import net.keeley.moof.foundation.NSTextCheckingResult;

public class Demo {
  public static void main(String[] args) {
    NSRegularExpression re = NSRegularExpression.regularExpressionWithPattern("(?<major>\\d+)\\.(\\d+)", NSRegularExpressionOptions.NSRegularExpressionCaseInsensitive);
    for (NSTextCheckingResult match : re.matchesInString("macOS 14.8 and 15.4")) {
      System.out.println(match.text("major") + " " + match.text(2));
    }
    // 14 8
    // 15 4
    System.out.println(re.stringByReplacingMatchesInString("macOS 14.8", "$2 of $1")); // macOS 8 of 14
  }
}
```

`matches_in_string` returns a list, so you loop over that. In Rust `enumerate_matches_in_string` gives you one match at a time, which is what to use if you may not need all of them. There is also `first_match_in_string`, `range_of_first_match_in_string`, `number_of_matches_in_string`, `replacement_string_for_result`, `escaped_pattern_for_string` and `escaped_template_for_string`, and `FirstMatchInString` and so on in Go, and `firstMatchInString` and so on in JavaScript and Java.

## Ranges and emoji

An `NSRange` counts UTF-16 code units, because `NSString` does. JavaScript and Java strings count them too, so there a range is one of the string's own, such as `s.slice(r.location, r.location + r.length)`. A Python `str` counts characters and a Go string counts bytes, so don't slice either one with a range. An emoji such as 😀 is one character in Python, four bytes in Go and two units in a range.

```python
from moof.foundation import NSRegularExpression

string = "😀 v2"
match = NSRegularExpression(r"v\d").first_match_in_string(string)
print(tuple(match.range))  # (3, 2)
print(match.span())  # (2, 4)
print(match.text())  # v2
```

`text(n)` and `span(n)` aren't Apple's. They give the text of a group and where it is, counted the way your language counts. For a group with a name you can give the name instead, as in `match.text("major")`. In Go they are `Text(n)` and `Span(n)`, with `TextWithName` and `SpanWithName` for a name, and the positions are in bytes. All of them give nothing for a group or a name that the pattern doesn't have, for a group that took no part in the match, and for a range that starts or ends in the middle of a character.

In JavaScript and Java there is only `text`, which takes a number or a name, since a range there needs no converting and `span` would say nothing new. A range that cuts an emoji in half gives the half.

`range_with_name` is `rangeWithName:`, the `NSRange` of a group with a name, and `RangeWithName` in Go and `rangeWithName` in JavaScript and Java. Its location is `NSNotFound` if the group took no part or if there is no group with that name.

The methods that search take a range as well as a string, to search a part of it, and without one it is the whole string. It is `(location, length)` in Python, `{ location, length }` in JavaScript and `new NSRange(location, length)` in Java, where it comes after the options. In Go it is an option, `foundation.InRange(r)`. A range outside of the string is an error, where a Mac raises an exception.

If you found the part in your own language, `range_of_span(string, start, end)` in Python and `RangeOfSpan(s, start, end)` in Go turn its positions into an `NSRange`. Python's count characters and Go's count bytes. These aren't Apple's either.

```python
from moof.foundation import NSRegularExpression, range_of_span

string = "😀 v1, v2"
within = range_of_span(string, string.index(","), len(string))
print(tuple(within))  # (5, 4)
print(NSRegularExpression(r"v\d").first_match_in_string(string, range=within).text())  # v2
```

## Invalid patterns

A pattern that ICU can't read is an error when you make the `NSRegularExpression`. Its code is `regex-invalid`, and the message ends in ICU's name for what is wrong. There is no position, since a Mac doesn't give one.

Python:

```python
from moof.foundation import FoundationError, NSRegularExpression

try:
    NSRegularExpression("(a")
except FoundationError as e:
    print(e.code)  # regex-invalid
    print(e.values["error"])  # U_REGEX_MISMATCHED_PAREN
```

Go:

```go
package main

import (
	"errors"
	"fmt"

	"github.com/keeleysam/moof/foundation"
)

func main() {
	_, err := foundation.RegularExpressionWithPattern("(a", 0)
	var invalid *foundation.Error
	if errors.As(err, &invalid) && errors.Is(err, foundation.ErrRegexInvalid) {
		fmt.Println(invalid.Values["error"]) // U_REGEX_MISMATCHED_PAREN
	}
}
```

JavaScript:

```js
import { FoundationError, NSRegularExpression } from "@keeleysam/moof/foundation";

try {
  new NSRegularExpression("(a");
} catch (e) {
  if (!(e instanceof FoundationError)) throw e;
  console.log(e.code); // regex-invalid
  console.log(e.values.error); // U_REGEX_MISMATCHED_PAREN
}
```

Java:

```java
import net.keeley.moof.foundation.NSRegularExpression;
import net.keeley.moof.foundation.StringException;

public class Demo {
  public static void main(String[] args) {
    try {
      NSRegularExpression.regularExpressionWithPattern("(a");
    } catch (StringException e) {
      System.out.println(e.code()); // regex-invalid
      System.out.println(e.values().get("error")); // U_REGEX_MISMATCHED_PAREN
    }
  }
}
```

## Options

| `NSRegularExpressionOptions` | What it does |
| --- | --- |
| `NSRegularExpressionCaseInsensitive` | Ignores case |
| `NSRegularExpressionAllowCommentsAndWhitespace` | Ignores spaces in the pattern, and `#` starts a comment |
| `NSRegularExpressionIgnoreMetacharacters` | The pattern is plain text |
| `NSRegularExpressionDotMatchesLineSeparators` | `.` matches the end of a line too |
| `NSRegularExpressionAnchorsMatchLines` | `^` and `$` match at every line |
| `NSRegularExpressionUseUnixLineSeparators` | Only `\n` ends a line |
| `NSRegularExpressionUseUnicodeWordBoundaries` | `\b` finds words the way Unicode does |

| `NSMatchingOptions` | What it does |
| --- | --- |
| `NSMatchingAnchored` | The first match has to start where the search does, and each one after it where the last ended |
| `NSMatchingWithTransparentBounds` | Lookahead and `\b` can see past the end of the range. Lookbehind sees what is before it either way |
| `NSMatchingWithoutAnchoringBounds` | `^` and `$` don't match at the ends of a range |

## Templates

In a template `$0` is the whole match and `$1` the first group. A backslash takes the next character as it is, so `\$` is a dollar sign. Use `escaped_template_for_string` for text that you didn't write yourself.

## Limits

A search that takes more than 20 million steps, plus 1,000 for each UTF-16 unit of the string, ends with the error `regex-too-slow`. A Mac has no limit and keeps going. In Go, the same methods on an [engine](beyond-apple.md#engines-in-go) take a context, such as `engine.MatchesInString(ctx, re, s, 0)`, and stop when it is done.

## Differences

- It behaves as macOS 27.3. There is no choice of release as there is for predicates.
- `NSDataDetector`, `replaceMatchesInString:` on a mutable string, the block that goes over matches and its two matching options aren't here.
- A Go string is UTF-8, so it can't hold half of a surrogate pair. Where the answer would have one you get an error.

The [other differences](differences.md#regular-expressions-and-strings) are ones you aren't likely to run into.
