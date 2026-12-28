# Swift

The Swift package has two things in it. `CompiledPredicate` is the same API that the other languages have, and works the same on macOS, Linux and Windows. On Linux and Windows the package also has Apple's own API, `NSPredicate(format:)`, `NSComparisonPredicate`, `NSCompoundPredicate` and `NSExpression`, so that code written for a Mac works there.

There is also a small module, `InstallerJS`, which [compares versions](#comparing-versions). [Regular expressions and comparing strings](#regular-expressions-and-comparing-strings) aren't in the package, since Foundation has them everywhere.

It needs Swift 6.2, and macOS 11 if you use it on a Mac. There is no build for iOS or Apple's other systems.

## Adding the package

The package links a static library which is built from the Rust code and isn't in git, so build that first:

```sh
/path/to/moof/tools/build-swift-library.sh
```

This builds it for the machine you are on. Run it again whenever you update the checkout, since the package would otherwise keep using the old library. If that one is too old for the package, the process ends at the first call with a message that says so, or the package doesn't compile. Then add the checkout as a dependency in your `Package.swift`:

```swift
// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "demo",
    platforms: [.macOS(.v11)],
    dependencies: [.package(path: "/path/to/moof")],
    targets: [
        .executableTarget(name: "demo", dependencies: [.product(name: "NSPredicateFormat", package: "moof")])
    ]
)
```

`NSPredicateFormat` is the module to import. `InstallerJS` is a product of its own, so add `.product(name: "InstallerJS", package: "moof")` if you want that one. `_NSPredicateFormatCore`, which you can see in an error message or in what a debugger prints, is how the package is put together and can change.

## CompiledPredicate

```swift
import NSPredicateFormat

let p = try CompiledPredicate(format: "name BEGINSWITH[c] %@", "a", release: "14.8.7")
print(try p.evaluate(with: ["name": "Ana"]))  // true

do {
    _ = try CompiledPredicate(format: "age >=")
} catch let error as CompiledPredicate.Error {
    print(error.code.rawValue, error.position!)  // expected-value 6
}
```

Unlike Apple's class, errors are thrown so you can catch them. It is a struct, and is `Sendable`, `Hashable` and `Codable`.

To evaluate a type of your own, adopt `PredicateObject` and return the values of its keys:

```swift
struct Person: PredicateObject {
    var name: String
    var age: Int
    var predicateValues: [String: Any?] { ["name": name, "age": age] }
}

let adult = try CompiledPredicate(format: "age >= 18")
print(try adult.evaluate(with: Person(name: "Ana", age: 34)))  // true
```

`predicateValues` is asked for in every evaluation that reads a key of the object, and only what the predicate reads is taken from it. So it doesn't matter how much is in the others, or if it is something that a predicate can't read. A key which isn't in it is nil, where Apple's NSPredicate would raise an exception. This is only for this package: Apple's NSPredicate on a Mac [doesn't know about it](#one-class-for-a-mac-and-linux).

Objects can lead back to each other, such as a parent and its children. `parent.name == 'Ana'`, `parent != nil` and `children.@count > 2` all work then. A `CompiledPredicate` compares two objects by all of their values though, so `parent == $p` throws an error which says that the value holds itself. Compare a key such as `parent.id` instead. A predicate with a [`:=`](predicates.md#setting-a-variable) reads all of the object, so it throws that error too. `withSubstitutionVariables(_:)` throws it as well, whatever the predicate reads of the object, because the whole value becomes a part of the predicate. The same goes for objects that many others share, since each of them is written in full wherever it is.

`predicateFormat` is the text that a Mac has for the predicate on its release, on every platform, and `predicateFormatWarnings` says if it may be [another one](predicates.md#the-text-of-a-predicate). It is also the `description`, so you get it when you print a predicate. `canonicalFormat` is the [standard form](beyond-apple.md#printing-a-predicate), which can always be parsed again.

```swift
let p = try CompiledPredicate(format: "SELF.a==1 && b IN {1,2}")
print(p.predicateFormat)  // a == 1 AND b IN {1, 2}
```

### Taking one apart and building one

`node` is what a predicate is made of. It is an enum, so you can go through it with a `switch`:

```swift
func keyPaths(_ node: CompiledPredicate.Node) -> [String] {
    switch node {
    case .compound(let compound): return compound.subpredicates.flatMap(keyPaths)
    case .comparison(let comparison):
        guard case .keyPath(let key) = comparison.leftExpression else { return [] }
        return [key]
    default: return []
    }
}

let laptops = try CompiledPredicate(format: "model BEGINSWITH 'MacBook' AND memory >= 16")
print(keyPaths(laptops.node))  // ["model", "memory"]
```

You can also build one without a format, with the same names and labels that Apple's classes have:

```swift
let enoughMemory = CompiledPredicate.Node.comparison(.init(leftExpression: .keyPath("memory"), rightExpression: .constantValue(32), type: .greaterThanOrEqualTo))
let both = try CompiledPredicate(node: .compound(.init(andPredicateWithSubpredicates: [laptops.node, enoughMemory])))
print(both)  // (model BEGINSWITH "MacBook" AND memory >= 16) AND memory >= 32
```

`init(node:release:)` throws if the parts can't be a predicate, such as a `NOT` of no predicates or a function that doesn't exist. A value that you only know when it runs is `.constantValue(try .init(value))`.

`CompiledPredicate.Expression` is one side of a comparison, and you can get its value without a predicate:

```swift
let half = try CompiledPredicate.Expression(format: "memory / 2")
print(try half.expressionValue(with: ["memory": 64])!)  // 32
```

## NSPredicate on Linux and Windows

Foundation on Linux and Windows has an `NSPredicate` class, but only for closures and constants. `NSPredicate(format:)` is marked unavailable, and so is everything that makes an `NSComparisonPredicate` or an `NSExpression`, so your code won't even compile. Importing this package fixes that:

```swift
import Foundation
#if !canImport(Darwin)
import NSPredicateFormat
#endif

let adults = NSPredicate(format: "%K >= %d AND name BEGINSWITH[c] %@", "age", 18, "a")
print(adults.evaluate(with: ["name": "Ana", "age": 34]))  // true
```

The import does nothing to `NSPredicate` on a Mac, where it is always Apple's, so you can also leave out the `#if`.

Predicates can be taken apart and built with Apple's classes too:

```swift
let recent = NSComparisonPredicate(leftExpression: NSExpression(forKeyPath: "os"), rightExpression: NSExpression(forConstantValue: 26), modifier: .direct, type: .greaterThanOrEqualTo, options: [])
let both = NSCompoundPredicate(andPredicateWithSubpredicates: [adults, recent])
print(both.evaluate(with: ["name": "Ana", "age": 34, "os": 27]))  // true

if let first = (adults as? NSCompoundPredicate)?.subpredicates.first as? NSComparisonPredicate {
    print(first.leftExpression.keyPath, first.rightExpression.constantValue!)  // age 18
}
```

This includes `NSExpression(forUnionSet:with:)`, `NSExpression(forIntersectSet:with:)` and `NSExpression(forMinusSet:with:)`. It also includes `NSExpression(forConditional:trueExpression:falseExpression:)` and `NSExpression.expressionForAnyKey()`.

They work with `filtered(using:)` on Foundation's collections, and a compound can have a predicate with a closure in it.

Import the package in every file that uses these classes. A file which only imports Foundation gets Foundation's `NSCompoundPredicate`. A cast to it still finds the ones that this package makes, but if you make one in that file, it isn't an `NSCompoundPredicate` to your other files. If you have a lot of files, put this in one of them and it counts for the whole module:

```swift
@_exported import NSPredicateFormat
```

The underscore means that Swift doesn't promise to keep it.

It always behaves as the [default release](releases.md). If you want another one, use `CompiledPredicate`.

### URLs, UUIDs and objects of your own

A predicate can compare any object, as on a Mac. A `URL`, a `UUID` or something of your own isn't nil, and it is equal to another one if `isEqual:` or `==` says so. It can be under a key, in a list, in a variable or an argument, or be the object itself:

```swift
struct Badge: Hashable { var number: Int }

let id = UUID()
let devices: [[String: Any]] = [
    ["id": id, "page": URL(string: "https://example.com/1")!, "badges": [Badge(number: 1), Badge(number: 7)]],
    ["id": UUID(), "page": URL(string: "https://example.com/2")!, "badges": [Badge(number: 1)]],
]
let mine = NSPredicate(format: "id == %@ AND %@ IN badges AND page.host == 'example.com'", argumentArray: [id, Badge(number: 7)])
print(devices.filter { mine.evaluate(with: $0) }.count)  // 1
```

These can also be read:

- `absoluteString`, `relativeString`, `relativePath`, `scheme`, `host`, `port`, `user`, `password`, `path`, `fragment`, `query`, `lastPathComponent`, `pathExtension`, `pathComponents`, `isFileURL`, `hasDirectoryPath`, `baseURL` and `absoluteURL` of a `URL`
- `UUIDString` of a `UUID`
- which one of two comes first, for a `UUID`, an `IndexPath` and a `DateInterval`, with `<` and the other operators for that
- `description` of anything but Foundation's other types, which is also what `CAST(x, 'NSString')` gives

Anything else would have to look inside of the object, so the process ends with a message such as ``can't use the key "name" with owner, which has a value of type Person that this library can't read``. A Mac can read the `@objc` properties of an `NSObject`, and order objects which have a `compare:`. Here you adopt `PredicateObject` to give the values of the keys.

An object which does is still an object, as on a Mac. It is equal to what its `isEqual:` or `==` says and otherwise only to itself, a struct that isn't `Equatable` isn't equal to anything, and its text in a predicate is its `description`. An `NSExpression` gives you back the object itself:

```swift
final class Host: NSObject, PredicateObject {
    let name: String
    var parent: Host?
    init(_ name: String) { self.name = name }
    var predicateValues: [String: Any?] { ["name": name, "parent": parent] }
}

let (rack, blade) = (Host("rack"), Host("blade"))
blade.parent = rack
print(NSPredicate(format: "parent == %@ AND parent.parent == nil", rack).evaluate(with: blade))  // true
print(NSExpression(format: "hosts[LAST]").expressionValue(with: ["hosts": [rack, blade]], context: nil) as? Host === blade)  // true
```

Only the keys on the paths of the predicate are read, so objects can lead back to each other here too, and you can also compare them. A key path can go through up to 31 objects of your own, such as `parent.parent.parent`, and the process ends with a message after that. In a `CompiledPredicate` it can go through 62.

### One class for a Mac and Linux

`PredicateObject` does nothing on a Mac if you use Apple's `NSPredicate`, which reads the `@objc` properties of an `NSObject` and raises an exception for anything else. On Linux and Windows there is no `@objc`, so there `PredicateObject` is what gives the keys. A class that has to work with `NSPredicate` on both needs both:

```swift
#if canImport(ObjectiveC)
@objcMembers
#endif
final class Computer: NSObject, PredicateObject {
    let name: String
    let memory: Int
    init(name: String, memory: Int) { (self.name, self.memory) = (name, memory) }

    var predicateValues: [String: Any?] { ["name": name, "memory": memory] }
}

let computers = [Computer(name: "studio", memory: 64), Computer(name: "mini", memory: 16)]
print(computers.filter { NSPredicate(format: "memory > 32").evaluate(with: $0) }.map(\.name))  // ["studio"]
```

Two things to look out for:

- Every key has to be of a type that Objective-C has. `@objcMembers` leaves out a property such as an `Int?` or a struct without a warning, and a predicate with that key then stops the program on a Mac only.
- A key that is missing from `predicateValues` is nil on Linux and Windows, and an exception on a Mac.

A struct can't be read by Apple's `NSPredicate` at all. Use a dictionary, or `CompiledPredicate`, which works the same everywhere.

### What is read as a value

Only types that Foundation has as an object of its own are read as a list, a number or a string, as on a Mac. A `Notification.Name`, a `URLResourceKey` or a `Substring` is a string. An enum with a raw value, a `Character`, an `Int128`, a range, an `ArraySlice` and an `IndexSet` are objects, so `x == 'a'` is false for the `Character` "a". Pass `String(character)`, `Array(slice)` or the `rawValue` if you want to compare those. A `CompiledPredicate` does read any collection as a list and a `Character` as a string.

Give your types a hash, which means `Hashable` for a type that is only `Equatable`, and `hash` for a class with an `isEqual:`. An object without one can only be found by comparing it with one after the other. That is no problem for a constant or a variable and a list, such as `%@ IN badges`. But it takes long for a large list in a variable, and when the predicate compares what is in the object with each other, such as `badge IN badges`. With 10,000 objects in a list that is 50 million comparisons. The same goes for a class with neither an `isEqual:` nor a `hash`. It also takes long to read a key of what the items of a set have, such as `boss` in `ANY people.boss.name == 'Ana'`, since equal ones count once there. `SUBQUERY(people, $p, $p.boss.name == 'Ana')` takes as long. With 10,000 people in the set either one takes 2.7 seconds for a class with an `isEqual:` and no `hash`, 1 second for one with neither, and 0.08 seconds with a `hash`.

If you filter by a long list of objects, put it into the predicate and not into the variables of each evaluation. A list in an argument or from `withSubstitutionVariables(_:)` is read once, but one that you pass to `evaluate(with:substitutionVariables:)` is read every time. With 1,000 UUIDs and 5,000 devices the first two of these take about 0.03 seconds and the last one 7 seconds:

```swift
let ids = devices.map { $0["id"]! }
let known = NSPredicate(format: "id IN %@", ids)
let filled = NSPredicate(format: "id IN $ids").withSubstitutionVariables(["ids": ids])
print(devices.filter { known.evaluate(with: $0) && filled.evaluate(with: $0) }.count)  // 2

let slow = NSPredicate(format: "id IN $ids")
print(devices.filter { slow.evaluate(with: $0, substitutionVariables: ["ids": ids]) }.count)  // 2
```

If an object in the predicate changes later, the next evaluation sees it, as on a Mac. Because of that, some lists in an argument are still read every time: an `NSMutableArray` or another mutable collection with objects in it, a list of `PredicateObject`s if the predicate reads their keys, objects of your own if it reads their `description`, and objects of your own if it compares two arguments with each other, as in `%@ IN %@`. If an `NSMutableArray` isn't going to change, pass `list.copy()` and it is read once. Lists of errors and an `NSExpression` in the variables of an evaluation are slow too, at 1 to 2 milliseconds for each object that you evaluate if there are 1,000 things in the list.

### Differences from a Mac

There are some differences to know about:

- If the format doesn't parse, or the predicate can't give an answer, the process ends with a message. Swift can't catch the exception on a Mac either. Use `CompiledPredicate` for predicates that you didn't write yourself.
- Key paths can read the keys of dictionaries and of a `PredicateObject`, the ones in the list above, and [these properties](predicates.md#properties) of strings, numbers, dates and data. So `name.length` works but `name.hash` ends the process.
- An integer which doesn't fit in 64 bits with a sign, a date outside of the years 0000 to 9999 and a dictionary with keys that aren't strings can only be where the predicate doesn't read it, which is also anywhere inside of a list or a dictionary that it only counts or compares with nil. If it does read it, the process ends with a message that has the key in it. `SELF == $x` and a dictionary that is compared read all of the keys. An argument of a format and a value from `withSubstitutionVariables(_:)` are a part of the predicate, so all of them has to be in range: the text is right, and an evaluation ends the process.
- If a class has a `hash` of its own, two objects of it that are equal have to have the same one. A Mac looks at the hash only where it makes a set or looks in one. There it mostly takes two equal objects for different ones if their class has an `isEqual:` and no `hash`, and this library takes them for one. So write both.
- A list, a set or a dictionary that holds itself, such as an `NSMutableArray` that was added to itself, ends the process without a message once anything looks inside of it. Foundation on Linux and Windows does that before the library gets to see the value. A Mac can evaluate a predicate with one, but its text ends the process there too.
- An `isEqual:` is only asked about objects that have a class in common with it, other than `NSObject`. On a Mac one that accepts a string can be equal to a string.
- Two values of an enum or an option set of Foundation, such as `NumberFormatter.Style`, are equal if they are the same. On a Mac that depends on whether something else in your program needs to compare them.
- The counts of an `NSCountedSet` aren't compared, only what is in it. So `NSCountedSet(array: [1, 1])` is equal to `NSCountedSet(array: [1])` and to `NSSet(array: [1])`, which it isn't on a Mac.
- Arguments keep their value whatever the specifier is. On a Mac `%d` is 32 bits, so if you pass 5,000,000,000 it becomes 705,032,704, but here it stays 5,000,000,000.
- A `Decimal` is compared as a `Double`.
- Arguments are read when you make the predicate. If you pass an `NSMutableArray`, an `NSMutableDictionary`, an `NSMutableSet`, an `NSMutableString` or `NSMutableData` and change it later, a Mac sees the change and this doesn't, neither in the answer nor in the text, unless there was an object in it that can only be compared. `NSExpression(forConstantValue:)` is the same, and its `constantValue` is a copy.
- An `NSExpression` gives you your own objects back wherever they come from. An `NSCountedSet`, a `Decimal`, a `Float`, an `NSMutableArray` or another collection is only given back as it was if it is the constant, a variable or what is at a key path that doesn't go through a list. If it comes out of anything else, such as a function or `lists[0]`, a set is an `NSSet`, a number is an integer or a `Double`, and a collection is a copy.
- A key path whose keys are only known during the evaluation, such as `FUNCTION(host, 'valueForKeyPath:', $key)`, reads all keys of `host` and of everything in it. The same goes for a subscript like `hosts[$key]` if `hosts` is a dictionary. If it is a list, only what the predicate reads of its items is read. If those objects lead back to each other, the process ends with a message once such a key is read.
- A predicate with a [`:=`](predicates.md#setting-a-variable) in it reads everything in the object, and in the variables that it names. If there is an `NSOrderedSet` anywhere in there, an integer or a date out of range or a dictionary with keys that aren't strings, the process ends with a message. It also does if there are objects of your own that lead back to each other, once the predicate reads a key of one.
- You can't build another predicate with one that has a `:=` in it, and you can't get the value of an `NSExpression` with a `:=`. Write all of it as one format.
- The arguments of a format with a `:=`, and what you give to `withSubstitutionVariables(_:)` for it, can be strings, numbers, dates, data and lists, sets or dictionaries of those, but not an `NSNull`. For an object of your own, a `Decimal` or a `Float` pass a variable to `evaluate(with:substitutionVariables:)`.
- Only some questions about an `NSOrderedSet` can be answered, and the process ends with a message for the others: see [NSOrderedSet](#nsorderedset).
- A Mac looks in a Swift `Set` by Swift's own rule for what is equal, and this library by NSPredicate's. So with an `Int` 10 in `price`, `price IN prices` is false on a Mac if `prices` is a `Set<Decimal>` with 10 in it, and true here. A `Set<AnyHashable>` with `true` in it mostly isn't equal to one with 1 there, and it is here. An `NSSet` gives the same answers in both, and so does `ANY prices == price`.
- `predicateFormat` and `description` are the [text that a Mac has](predicates.md#the-text-of-a-predicate), of an `NSExpression` too. A `Float`, a `Decimal` and an `NSOrderedSet` are written as on a Mac too, except that a list or a set inside of an ordered set may be laid out otherwise. An object of your own is written as its `description`, and one that isn't an `NSObject` as `String(reflecting:)` has it. A closure is written as Swift prints it. A subclass that overrides `description` or `predicateFormat` is written the way it writes itself, also inside of another predicate. There are no warnings here, so use `CompiledPredicate` if you need to know where the text may be different. `NSPredicate(value:)` and a predicate with a closure are Foundation's own, so their `description` is the address of the object, though their `predicateFormat` is right. `NSPredicate(format: "TRUEPREDICATE")` prints itself. Foundation marks `predicateFormat` as deprecated there, so you get a warning if you use it on an `NSPredicate`.
- `subpredicates` is `[NSPredicate]` and not `[Any]`, which is how Foundation has it on Linux and Windows. Code that casts each of them compiles with a warning.
- Two predicates are equal when they have the same parts. One that is just TRUEPREDICATE or FALSEPREDICATE is still Foundation's own, though, and `NSPredicate(value: false)` says that it is equal to any compound. Ask the compound instead.
- An `NSExpression` with a function that doesn't exist can be made and read. The process ends when you use it in an evaluation, where a Mac refuses it straight away.
- The `operand` of one of Apple's own functions, such as `sum:`, is a constant with nil in it. On a Mac it is a private class.
- `NSExpression.ExpressionType` has three cases that Apple's doesn't, `_keyPathSpecifier` (10), `_symbolic` (11) and `_variableAssignment` (12). They are for the expressions in the `arguments` of a key path, for `FIRST`, `LAST` and `SIZE`, and for `$x := 1`. On a Mac their type is the same number without a name, so compare the `rawValue`, or have a `default` in your `switch`.
- You can make a subclass of `NSPredicate`, `NSComparisonPredicate` or `NSCompoundPredicate`, but not of `NSExpression`. A subclass of `NSPredicate` has to call `super.init(value:)` or `super.init(block:)`. `YourPredicate(format:)` ends the process with a message, because a format makes one of the classes above.
- `withSubstitutionVariables(_:)` can't make another object of your own subclass of `NSComparisonPredicate` or `NSCompoundPredicate`. If the variable is declared as an `NSPredicate`, or yours is inside of a compound, you get a predicate that calls your `evaluate(with:substitutionVariables:)` with the values. If it is declared as your subclass, the process ends with a message.
- A subclass of `NSCompoundPredicate` can override `compoundPredicateType` and `subpredicates`, but they need a `set` as well as a `get`, because Foundation has them as variables there. A Mac has them as read-only. An empty `set {}` is enough, since nothing calls it.
- A predicate can be up to [16 MiB](limits.md#compiled-predicates), so an `IN` with 600,000 ids ends the process. Its values are in there up to three times. A compound that you build from Apple's classes can have any number of levels. One with subclasses of your own can't, since each of those calls the next one and takes some of the stack: on a thread with 512 KB that is a few hundred levels. An expression has the [same limit](limits.md#nesting) as in a format.
- These aren't there: `NSExpression(block:arguments:)`, `init(format:arguments:)` with a `CVaListPointer`, a comparison with a custom selector (`.customSelector` as the operator ends the process, as on a Mac), archives (`NSSecureCoding`), and the initializers that take a Swift `KeyPath` or a `#Predicate`.

### Sets

`Set`, `NSSet` and `NSCountedSet` are [sets](predicates.md#sets) to a predicate, as on a Mac. `CompiledPredicate` gives you one back as a `Set<AnyHashable>`, and `NSExpression` as an `NSSet`.

If a property of a `PredicateObject` is an `NSNull`, and the object is in a set, Apple's classes end the process with a message once the predicate reads that key. A Mac has the `NSNull` in `team.age` and leaves out a nil, and the library can't tell those two apart in an object. Use nil, or give a dictionary instead of the object. In a list it makes no difference to most predicates.

These end with that message for such a key too, because a Mac has another answer for an `NSNull` than for nil, or raises an exception for one of them:

- `UNION`, `INTERSECT` and `MINUS`, with the property itself or with objects whose key is read afterwards
- `@unionOfObjects.age` and the operators like it
- anything in a predicate with a `:=`
- the value of an `NSExpression`, unless that is only a key path: `ana.age` gives you the `NSNull`, and `TERNARY(old, ana.age, 0)` ends the process

An `NSNull` in the predicate, to the right of `UNION`, `INTERSECT` or `MINUS`, ends in a message as well. A Mac raises an exception for that.

Two objects of your own are one item in what `UNION` or `@distinctUnionOfObjects` makes if `isEqual:` or `==` says that they are equal. The same goes for what the items of a set have under a key, such as `people.boss`. On a Mac that needs a `hash` too: without one it mostly takes the two for different ones. If two equal objects have other values under their keys, which of the two is kept isn't the same everywhere.

#### NSOrderedSet

The library has no ordered sets, so an `NSOrderedSet` gets there as an array. These work as on a Mac:

- `ANY`, `ALL` and `NONE` with the items themselves, `1 IN steps` and `steps CONTAINS 1`
- `ANY steps.age == 30`, `30 IN steps.age` and `SUBQUERY(steps, $x, $x.age > 30).@count`
- `tags UNION steps`, `INTERSECT` and `MINUS`, on either side
- `steps.@count`, `(steps)[0]`, `(steps)[LAST]`, `(steps)[$i]`, `steps.@sum.age`, `@avg`, `@min` and `@max`, and `sum:(steps)`, `average:` and `stddev:`
- `steps == nil`, and asking an `NSExpression` for `steps`

Anything else ends with a message, such as `==` with another list, `ALL steps.age > 30`, and one that is anywhere in the object of a predicate with a `:=`. So does one in an argument of a `CompiledPredicate`. With Apple's classes one can be in an argument, or in a value for `withSubstitutionVariables`, and what the predicate doesn't read of it doesn't matter, unless the ordered set is inside of a set. The message ends the process with Apple's classes, and `CompiledPredicate` throws it as a `ValueError`. Give the `array` or the `set` of the ordered set instead.

## Comparing versions

`compareVersions` in the module `InstallerJS` is [`system.compareVersions`](comparing-strings.md#comparing-versions) of the scripts in an installer package. It gives -1 if the first version is older, 0 if they are the same and 1 if it is newer, on macOS, Linux and Windows:

```swift
import InstallerJS

print(compareVersions("10.9", "10.10"), compareVersions("1.0", "1"))  // -1 0
print(["1.10", "1.9", "1.2.10"].sorted { compareVersions($0, $1) < 0 })  // ["1.2.10", "1.9", "1.10"]
```

## Regular expressions and comparing strings

Use Foundation's own `NSRegularExpression` and `compare(_:options:range:)` on Linux and Windows. This was checked with Swift 6.2.0 and 6.4.3 on Linux and 6.4.3 on Windows, by asking the [recorded questions](testing.md) and 9,200 more ordinary ones and comparing the answers with macOS 27.3.

`compare(_:options:range:)` always gave the answer that `NSString` gives on a Mac. On a Mac itself a Swift `String` doesn't always agree with `NSString`: `"v2".compare("été")` is ascending, and `("v2" as NSString).compare("été")` is descending. So use `NSString` in code that has to give the same order on both.

`NSRegularExpression` gave the same answers for ordinary patterns, options and templates, with one exception. `.anchored` doesn't work with a range that starts after the beginning of the string. Put the pattern in `\G(?:…)` and leave out the option, which works everywhere:

```swift
import Foundation

let text = "let x = 10"
let range = NSRange(location: 4, length: 6)

let number = try NSRegularExpression(pattern: "[0-9]+")
print(number.numberOfMatches(in: text, options: .anchored, range: range))  // 0 on a Mac, 5 on Linux and Windows

let anchored = try NSRegularExpression(pattern: "\\G(?:[0-9]+)")
print(anchored.numberOfMatches(in: text, range: range))  // 0
```

These are also different from a Mac:

- A lookbehind doesn't see what is before the range, so `(?<=v)[0-9]+` finds nothing in `v10` from 1. It does with `.withTransparentBounds`, but then a lookahead and `\b` see what is after the range too.
- A range that starts or ends in the middle of an emoji, of `\r\n` or of a letter and its accent can give another answer. Replacing with one can end the process, and a search with one can run until there is no memory left.
- `replaceMatches(in:options:range:withTemplate:)` of an `NSMutableString` gets the text wrong if a match is only a part of a character, such as one person of 👨‍👩‍👧. `stringByReplacingMatches(in:options:range:withTemplate:)` doesn't.
- A range outside of the string finds nothing. A Mac raises an exception.
- `escapedTemplate(for:)` puts a backslash before more characters, which makes no difference to the result.
- The characters are those of Unicode 16, and of 17 on a Mac. Apple's logo, U+F8FF, isn't in `\p{S}`.
