# Installing

Python and Go are the ones to start with. Rust, Ruby and JavaScript can be installed the same way. For the others you have to build the package yourself. They have the same predicates, checked against the same answers, but their APIs are more likely to change. Java, Perl and PHP have the [regular expressions](regular-expressions.md) and the [comparisons](comparing-strings.md) too.

## Python

Python 3.10 or newer.

```sh
pip install moof
```

There are wheels for Linux, macOS and Windows. Anywhere else, such as on Alpine, pip builds it and you need [Rust](https://rustup.rs) for that.

```python
from moof.foundation import NSPredicate

p = NSPredicate.predicate_with_format('machine_type == "laptop" AND os_vers BEGINSWITH "14."')
print(p.evaluate_with_object({"machine_type": "laptop", "os_vers": "14.8.7"}))  # True
```

## Go

Go 1.25 or newer. It doesn't use cgo, and has no dependencies.

```sh
go get github.com/keeleysam/moof/foundation
```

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

## Rust

```sh
cargo add moof
```

```rust
use moof::foundation::{NSPredicate, ReleaseRequest, Value, Variables};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let p = NSPredicate::predicate_with_format("machine_type == 'laptop' AND os_vers BEGINSWITH '14.'", &[], &ReleaseRequest::LatestStable)?;
    let mac = Value::Dictionary([("machine_type".into(), Value::String("laptop".into())), ("os_vers".into(), Value::String("14.8.7".into()))].into());
    println!("{}", p.evaluate_with_object(&mac, &Variables::new())?); // true
    Ok(())
}
```

## Ruby

Ruby 3.0 or newer:

```sh
gem install moof
```

Ruby 2.6 and 2.7 work too, but they come with a RubyGems older than 3.2, which says that it could not find a valid gem. For the Ruby 2.6 that comes with macOS, download the gem and install the file:

```sh
curl -LO https://github.com/keeleysam/moof/releases/download/v0.1.0/moof-0.1.0-universal-darwin.gem
gem install --user-install ./moof-0.1.0-universal-darwin.gem
```

For Ruby 2.7, update RubyGems first, with `gem update --system 3.4.22`.

With Bundler you need a C compiler, because it installs the newest `fiddle`, which is what moof uses to call its library.

There are gems for macOS, for Linux with glibc 2.28 or newer, and for Windows with Ruby 3.1 or newer. There is none for Alpine.

```ruby
require "moof"

p = Moof::Foundation::NSPredicate.predicate_with_format('machine_type == "laptop" AND os_vers BEGINSWITH "14."')
puts p.evaluate_with_object({ "machine_type" => "laptop", "os_vers" => "14.8.7" }) # true
```

The Ruby API is smaller than the others. It has predicates with arguments, variables, releases and warnings, and storing, comparing and printing them, and it has the [regular expressions](regular-expressions.md) and the [comparisons](comparing-strings.md). It can't build a predicate from its parts, take one apart or evaluate a batch. The names are those of Python, except that `now` and `random` are the third and fourth argument of `evaluate_with_object`. [Its README](../bindings/ruby/README.md) has more examples.

## JavaScript

Node 22 or newer. It doesn't run in browsers. The package isn't on npm, but npm can install it from the release on GitHub.

```sh
npm install https://github.com/keeleysam/moof/releases/download/v0.1.0/keeleysam-moof-0.1.0.tgz
```

```js
import { NSPredicate } from "@keeleysam/moof/foundation";

const p = NSPredicate.predicateWithFormat('machine_type == "laptop" AND os_vers BEGINSWITH "14."');
console.log(p.evaluateWithObject({ machine_type: "laptop", os_vers: "14.8.7" })); // true
```

## Building the others

These need a checkout. You need [Rust](https://rustup.rs) for all of them. Replace `/path/to/moof` with wherever your checkout is.

### Swift

Swift 6.2 or newer. On a Mac you already have NSPredicate, so this is mostly for Linux and Windows, where it also makes `NSPredicate(format:)`, `NSComparisonPredicate`, `NSCompoundPredicate` and `NSExpression` work with one import. The module `InstallerJS` in the same package [compares versions](swift.md#comparing-versions). See [Swift](swift.md) for how to add the package, and what is still different from a Mac.

```swift
import NSPredicateFormat

let p = try CompiledPredicate(format: "machine_type == 'laptop' AND os_vers BEGINSWITH '14.'")
print(try p.evaluate(with: ["machine_type": "laptop", "os_vers": "14.8.7"])) // true
```

### Java

Java 25 or newer ([why](limits.md#why-java-needs-version-25)).

```sh
/path/to/moof/tools/build-shared-library.sh /path/to/moof/bindings/java/native
cd /path/to/moof/bindings/java
mvn install -DskipTests
```

Then depend on `net.keeley:moof:0.1.0-SNAPSHOT`. The jar has the native library for the computer you built it on.

Java prints a warning the first time that a program calls native code. Start yours with `--enable-native-access=ALL-UNNAMED` to say that it may, since a later version of Java is going to need that.

```java
import java.util.Map;
import net.keeley.moof.foundation.NSPredicate;

public class Demo {
  public static void main(String[] args) {
    NSPredicate p = NSPredicate.predicateWithFormat("machine_type == 'laptop' AND os_vers BEGINSWITH '14.'");
    System.out.println(p.evaluateWithObject(Map.of("machine_type", "laptop", "os_vers", "14.8.7"))); // true
  }
}
```

### Perl

Perl 5.36 or newer, on macOS and Linux. You also need a C compiler. The Perl that comes with macOS is too old.

```sh
cd /path/to/moof/bindings/perl
perl Makefile.PL
make
make install
```

```perl
use v5.36;
use Moof::Foundation qw(:all);

my $p = NSPredicate->predicate_with_format('machine_type == "laptop" AND os_vers BEGINSWITH "14."');
say 'yes' if $p->evaluate_with_object({ machine_type => 'laptop', os_vers => '14.8.7' });
```

Perl and PHP have the same smaller API as [Ruby](#ruby). [Perl's README](../bindings/perl/README.md) has more examples.

### PHP

PHP 8.2 or newer, with the extensions FFI and mbstring. On a web server FFI is [usually turned off](../bindings/php/README.md).

```sh
/path/to/moof/tools/build-shared-library.sh /path/to/moof/bindings/php/native
```

```php
<?php

require '/path/to/moof/bindings/php/autoload.php';

use Moof\Foundation\NSPredicate;

$p = NSPredicate::predicateWithFormat('machine_type == "laptop" AND os_vers BEGINSWITH "14."');
var_dump($p->evaluateWithObject(['machine_type' => 'laptop', 'os_vers' => '14.8.7'])); // bool(true)
```

### C

The C library is described in [Beyond Apple's API](beyond-apple.md#c-and-raw-json).
