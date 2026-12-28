# moof for PHP

NSPredicate, NSRegularExpression and the comparisons of strings and versions, with the answers that Apple's own code would give. It needs PHP 8.2 or newer with the extensions FFI and mbstring, and [Rust](https://rustup.rs) to build the library. It isn't on Packagist, so you build it from a checkout:

```sh
tools/build-shared-library.sh bindings/php/native
```

```php
<?php

require '/path/to/moof/bindings/php/autoload.php';

use Moof\Foundation\{NSPredicate, NSRegularExpression};
use Moof\InstallerJS;
use function Moof\Foundation\compare;
use const Moof\Foundation\NSNumericSearch;

$macs = [['name' => 'a', 'ram' => 16], ['name' => 'b', 'ram' => 64]];
$p = NSPredicate::predicateWithFormat('ram >= %@', [32], release: '14.8.7');
echo implode(', ', array_column(array_filter($macs, $p), 'name')), "\n"; // b

$re = new NSRegularExpression('(?<major>\d+)\.(\d+)');
echo $re->firstMatchInString('macOS 14.8')->text('major'), "\n"; // 14

echo compare('1.0', '1', NSNumericSearch), "\n"; // 1, which is NSOrderedDescending
echo InstallerJS::compareVersions('1.0', '1'), "\n"; // 0
```

PHP only lets scripts on the command line use FFI, unless `ffi.enable` is `true` in `php.ini`. On a web server that lets every script call any C function, so think about who can put scripts there.

An array with names is a dictionary and one without is a list. An empty array is a list, so use `new stdClass()` for an empty dictionary. Dates are a `DateTimeInterface`, `new NSData($bytes)` is data and `new NSSet(1, 2)` is a set. Strings have to be UTF-8.

A predicate that can't be made throws a `PredicateParseException`, and one that can't answer a `PredicateEvaluationException`. Both have an `errorCode`, a `phase` and a message.

It can't build a predicate from its parts, take one apart or evaluate many at once. The names are those of JavaScript, and [the documentation](../../docs/predicates.md) has what everything does.
