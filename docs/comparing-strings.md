# Comparing strings

`compare:options:` of `NSString` is here in Python, Go, Rust, Ruby, JavaScript, Java, Perl and PHP. It behaves as on macOS 27.3. The one you are most likely to want is `NSNumericSearch`, which compares the numbers in a string as numbers, so that `10.9` comes before `10.10`.

Python:

```python
from moof.foundation import NSNumericSearch, compare

print(compare("10.9", "10.10").name)  # NSOrderedDescending
print(compare("10.9", "10.10", NSNumericSearch).name)  # NSOrderedAscending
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
	order, err := foundation.Compare("10.9", "10.10", foundation.NSNumericSearch)
	if err != nil {
		log.Fatal(err)
	}
	fmt.Println(order == foundation.NSOrderedAscending) // true
}
```

Rust:

```rust
use moof::foundation::{compare, NSComparisonResult, NSStringCompareOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let order = compare("10.9", "10.10", NSStringCompareOptions::NUMERIC, None)?;
    println!("{}", order == NSComparisonResult::OrderedAscending); // true
    Ok(())
}
```

JavaScript:

```js
import { compare, NSNumericSearch, NSOrderedAscending } from "@keeleysam/moof/foundation";

console.log(compare("10.9", "10.10", NSNumericSearch) === NSOrderedAscending); // true
```

Java:

```java
import net.keeley.moof.foundation.NSString;
import net.keeley.moof.foundation.NSStringCompareOptions;

public class Demo {
  public static void main(String[] args) {
    System.out.println(NSString.compare("10.9", "10.10", NSStringCompareOptions.NSNumericSearch)); // NSOrderedAscending
  }
}
```

In Swift use `compare(_:options:range:)` of Foundation, which [gives the same answers](swift.md#regular-expressions-and-comparing-strings) on Linux and Windows.

The options are joined with `|`:

| `NSStringCompareOptions` | What it does |
| --- | --- |
| `NSCaseInsensitiveSearch` | Ignores case |
| `NSDiacriticInsensitiveSearch` | Ignores accents |
| `NSWidthInsensitiveSearch` | A full width `Ａ` is an `A` |
| `NSNumericSearch` | Compares numbers as numbers |
| `NSLiteralSearch` | Compares code units, so a composed `é` isn't a decomposed one |
| `NSForcedOrderingSearch` | Strings that are only equal because of another option still get an order |
| `NSBackwardsSearch`, `NSAnchoredSearch`, `NSRegularExpressionSearch` | Nothing in a comparison, as on a Mac |

A range is the part of the first string that is compared with all of the second. It is the fourth argument in Python, Rust, JavaScript and Java, and `foundation.InRange(r)` in Go. It counts UTF-16 code units, as described in [Regular expressions](regular-expressions.md#ranges-and-emoji).

There are no locales here, and no sorting the way Finder does it.

## Comparing versions

`NSNumericSearch` is what a lot of code uses to compare version strings. Installer JS, the JavaScript in a distribution package, has its own [`system.compareVersions`](https://developer.apple.com/documentation/installer_js/system/1812314-compareversions), and the two don't always agree. That one is in `installerjs` in Python, Go, Rust, JavaScript and Java, and in the module `InstallerJS` in Swift. It gives -1 if the first version is older, 0 if they are the same and 1 if it is newer.

Python:

```python
from moof.foundation import NSNumericSearch, compare
from moof.installerjs import compare_versions

for a, b in (("10.9", "10.10"), ("1.0", "1"), ("1.0-beta", "1.0.0")):
    print(a, b, compare_versions(a, b), int(compare(a, b, NSNumericSearch)))
# 10.9 10.10 -1 -1
# 1.0 1 0 1
# 1.0-beta 1.0.0 1 -1
```

Go:

```go
package main

import (
	"fmt"
	"log"

	"github.com/keeleysam/moof/installerjs"
)

func main() {
	order, err := installerjs.CompareVersions("1.0", "1")
	if err != nil {
		log.Fatal(err)
	}
	fmt.Println(order) // 0
}
```

JavaScript:

```js
import { compareVersions } from "@keeleysam/moof/installerjs";

console.log(compareVersions("1.0", "1")); // 0
```

Java:

```java
import net.keeley.moof.installerjs.InstallerJS;

public class Demo {
  public static void main(String[] args) {
    System.out.println(InstallerJS.compareVersions("1.0", "1")); // 0
  }
}
```

Swift:

```swift
import InstallerJS

print(compareVersions("1.0", "1"))  // 0
```

Some examples of where they differ, on macOS 27.3:

| First | Second | `compareVersions` | `NSNumericSearch` |
| --- | --- | --- | --- |
| `1.0` | `1` | The same | Newer |
| `1.0.0` | `1.0` | The same | Newer |
| `1.0-beta` | `1.0.0` | Newer | Older |
| `1.0 (123)` | `1.0.0` | Newer | Older |

The table is about the first version compared with the second. `compareVersions` drops every `.0` at the end before it compares, so `1.0.0` is just `1`. Neither one knows what a beta is, so both put `1.0b1` after `1.0`.
