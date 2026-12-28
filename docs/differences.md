# Differences from Apple

This is what works differently from a Mac. Most of it is something that isn't supported, so you get an error and not a wrong answer. Out of about 45,000 questions that were [recorded](testing.md), 384 come out differently than on macOS 27.3. For 259 of those you get an error here, and the other 125 have a different answer. The questions were picked to be hard ones, so with ordinary predicates you should see far fewer.

The ones you are most likely to run into are [P1](#formats-that-dont-parse) (`UTI-CONFORMS-TO`), [E1 to E3](#errors-when-you-evaluate) (other methods for `FUNCTION`, some properties and dates in words), [D11](#sets) (the order of a set) and [D17](#text) (`[l]`).

Comparing versions, as `system.compareVersions` does, has no known differences. In Swift the regular expressions are Foundation's own, and [Swift](swift.md#regular-expressions-and-comparing-strings) has what is different about those on Linux and Windows.

In the tables, "On purpose" is whether it was decided to be this way. "To close it" is what it would take to do the same as a Mac, as an estimate:

- **Small** is a change in one or two places.
- **Medium** is a new kind of value or predicate, or a change in several places.
- **Large** needs a lot of data, or a change in every language.
- **Nothing** means that there is nothing to gain.

## Formats that don't parse

| | What | On a Mac | On purpose | To close it |
| --- | --- | --- | --- | --- |
| P1 | `type UTI-CONFORMS-TO 'public.image'` | True if the type is that one or a kind of it | No | Large. It needs Apple's list of types, which can be different in each release, and a way to add the types that installed apps have. |
| P3 | `a TOKENMATCHES 'two one'` | True if `a` has all of the words, in any order. Apple doesn't document it. | Yes | Medium. It needs Apple's rules for what a word is, and recordings from 10.9 on. |
| P7 | `name hasPrefix: 'a'`, a method call as a predicate | Calls the method | No, but see E1 | Medium for a few methods such as `hasPrefix:`, and large for all of them |
| P8 | An `NSExpression` as an argument for `%@` | Puts it into the predicate | No | Medium. All of the languages have to be able to pass one in. |
| P9 | More than [256 levels](limits.md#nesting) of parentheses, or fewer for some expressions | Works | Yes, so that nobody can crash your program with one | Large. Parsing and evaluating would have to work without using the stack. |

## Errors when you evaluate

These parse, so you can check that a format is valid, but you get an error when you evaluate them.

| | What | On a Mac | On purpose | To close it |
| --- | --- | --- | --- | --- |
| E1 | `FUNCTION` with any other method than `valueForKey:`, `valueForKeyPath:` and [these](predicates.md#calling-a-method) | Calls the Objective-C method | Yes, as there is no Objective-C here | Medium for a list of common methods, and all of them can't be done |
| E2 | Properties which aren't [in this list](predicates.md#properties), such as `localizedUppercaseString`, `hash` and `fastestEncoding` | Reads them | Yes for the ones that depend on the Mac | Small for each one that only depends on the value. The others depend on the language, the disk or the memory of the Mac. |
| E3 | `CAST('tomorrow', 'NSDate')`, and other text than `2013-01-02 00:00:00 +0000` and `2013-01-02T00:00:00Z` | Reads dates in words, in the language and time zone of the Mac. The year 0000 is this year | Yes | Small for a few more fixed forms, and large for words |
| E5 | `distanceToLocation:fromLocation:` | The distance between two locations | No | Medium. It needs a location as a new kind of value in every language. |
| E6 | `CAST` to `NSURL` or `Class` | Gives a URL or a class | No | Medium for `NSURL`, as a new kind of value. For `Class` there is no list of all the classes on a Mac. |
| E7 | `CAST` to `NSString` of a set with several items, or of a list or dictionary with one in it | Its description, with the items in the order of the hash table | Yes, as the text would be another one than on a Mac | Comes with D11 |
| E10 | Other methods after an `@` than [these](predicates.md#properties), such as `aSet.@hash` | Calls the method | Yes, the same as for E1 | The same as for E1 |
| E13 | An expression whose value is the symbol `FIRST`, `LAST` or `SIZE`, such as `size` on its own. If you wanted the key, it is [`#size`](predicates.md#keys-which-are-words-of-the-format). | Gives a private object | No | Medium. It is a new kind of value in every language, for something nobody has a use for. |
| E14 | An expression whose value is a date outside of the [years 0000 to 9999](limits.md#dates). Comparing with one works. | Gives the date | Yes | Large. The date types of some languages, such as Python, don't have those years. |
| E15 | `:=`, or a `SUBQUERY` over a list that the predicate makes, with a value [larger than some megabytes](limits.md#memory) | Works | Yes, so that nobody can fill your memory with one | Nothing |
| E16 | `\N{...}` in a regular expression, to match a character by its name | Works | Yes | Medium. It needs the names of all of Unicode, which would make every package larger. |

## Parts that can't be built

You get an error for these when you [build a predicate from its parts](predicates.md#predicates-from-parts).

| | What | On a Mac | On purpose | To close it |
| --- | --- | --- | --- | --- |
| B2 | Operators, modifiers, types and options with numbers that Apple doesn't have in its headers | Ignores it, is always false, or raises an exception when you evaluate it, depending on which one it is | Yes | Small |
| B3 | A variable with a name that a format can't have, such as `é b` | Works | Yes | Medium. `canonicalFormat` would need a way to write it. |
| B4 | An expression with [`:=`](predicates.md#setting-a-variable) in it, after you took apart a predicate that came from a format. That includes joining it with another one and, outside of Rust, the value of such an `NSExpression`. | Works | No | Medium. The assignment is only a text in the parts, and has to be a part of its own in every language. |

## Different answers

### Numbers

| | What | On a Mac | Here | On purpose | To close it |
| --- | --- | --- | --- | --- | --- |
| D1 | Integers which don't fit in 64 bits, in a format or as a `json.Number` in Go | Are exact up to 18446744073709551615. From -18446744073709551615 to -9223372036854775809 they are another number: -9999999999999999999 is 8446744073709551617. | Are reals. [Passing one in](predicates.md#values) as a number is an error. | No | Medium to large. It is a new kind of number, also in every language. |
| D2 | `10 - (-1).unsignedIntegerValue`, and the same with `unsignedLongValue` and `unsignedLongLongValue` | 11, as it wraps around | About -1.8e19 | No | Comes with D1 |
| D4 | `CAST(0.1.floatValue, 'NSString')`, and `@sum.floatValue`, which adds the text | `0.1` | `0.1000000014901161`. As a number it is the same. | No | Medium. It is a new kind of number, but only while evaluating. |
| D5 | The value of the expression `CAST('0.91', 'NSDecimalNumber')`, or the constant after you take a predicate apart. Inside of a predicate it keeps its digits. | 0.91 with all of its digits | The double 0.9099999999999999, also in `predicateFormat` | No | Large. Every language needs a decimal number, and so does the stored form. |
| D6 | The whole number of an `NSDecimalNumber` which isn't a number, such as the `@sum` of words, for `&`, `\|` and so on | Whatever was in memory | 0 | Yes | Nothing |
| D7 | `median:` and `mode:` with a NaN in the list, and `mode:` with both a 0 and a -0.0 | Depends on how it sorts | Can be another item | No | Medium. It has to sort exactly like Apple. |

### Dates

| | What | On a Mac | Here | On purpose | To close it |
| --- | --- | --- | --- | --- | --- |
| D8 | A `CAST` to `NSDate` and back of a number with more than nine digits after the point | A date is a double, so it keeps them | A date has whole nanoseconds, so the last digits can change | No | Medium. Evaluating would have to use doubles, and the languages have their own date types. |
| D9 | A `CAST` of a number to a date outside of the years 0000 to 9999, after you take the predicate apart | Is a constant | Stays a function expression | Yes | Comes with E14 |

### Nulls

| | What | On a Mac | Here | On purpose | To close it |
| --- | --- | --- | --- | --- | --- |
| D10 | A null that you pass in for `%@`, once you take the predicate apart, in its `canonicalFormat`, for `isEqual`, and outside of Rust as the value of an `NSExpression` | Is an `NSNull`, so `s MINUS %@` raises an exception | Turns into a nil, so `s MINUS nil` is `s`. When you evaluate the predicate itself it is an `NSNull` too. | No | Medium to large. The parts and the stored form need a null next to nil, in every language. |

### Sets

A Mac has the items of a set in the order of a hash table, and here they are sorted. To have the same order everywhere, the library would need the hash function that Apple has for every kind of value, and the way its hash table grows, for each release. That is large, and D11 to D15 would all come with it.

| | What | On a Mac | Here | On purpose | To close it |
| --- | --- | --- | --- | --- | --- |
| D11 | `aSet[FIRST]` and `aSet[LAST]`, `aSet.@anyObject`, and the same two of a dictionary | One of the items | Can be another one of the items | No | Large |
| D12 | The list that a `SUBQUERY` makes of a set, what `@distinctUnionOfObjects`, `@distinctUnionOfArrays` and `@unionOfSets` make of a list, and `@allObjects`, `@allKeys` and `@allValues` | Has the order of the hash table | Is sorted | No | Comes with D11 |
| D13 | Adding up the reals of a set | Depends on the order | The last digit can be different | No | Comes with D11 |
| D14 | `ANY mixed > 1`, if some items of the set give an answer and others an exception | Whichever comes first | Can be the other one | No | Comes with D11 |
| D15 | `items.key` and the `@distinctUnion` operators, if several items of the set have an equal value there, such as 1 and `true` | Keeps one of them | Can keep another one | No | Comes with D11 |
| D16 | Sets in a set, and `==` between two sets, with [a number that is equal to two others](limits.md#sets-with-numbers-that-are-equal-to-two-others), such as a real from 2^53 up | Depends on the hash table | Can be different | No | Comes with D11 |

### Text

| | What | On a Mac | Here | On purpose | To close it |
| --- | --- | --- | --- | --- | --- |
| D17 | `'a' <[l] 'B'` | True, as the language of the Mac orders them | False, as `[l]` is ignored | No | Large. It needs the rules for sorting in each language, and a way to say which language. |
| D18 | `CONTAINS` with हिन्दी in हिंदी, and similar spellings in other Indic scripts | Finds it | Doesn't | No | Medium. Each script has its own rules, which have to be found one by one. |
| D19 | `CONTAINS[c]`, and `BEGINSWITH` and `ENDSWITH`, where a digit is looked for first, with some rare characters, such as the number `፩`, `ł` or a soft hyphen. Also searches with `[c]` or `[d]` for a letter with several marks, and marks next to a letter of another width, such as `ｶﾞ ==[d] ｶ`, also with `<=` and `>` | Compares them with ICU's collation, or ignores a mark | Compares their usual forms, or doesn't ignore it | No | Large. It needs ICU's table for sorting every character, for differences that hardly anyone will see. |
| D20 | Ordering letters with accents from different scripts on top of each other | Has rules of its own | Follows Unicode | No | Medium |
| D21 | A slow `MATCHES`, such as one with a group that can repeat nothing forever, like `'b' MATCHES '(()+?b)*'` | Gives up after about half a second and is false. If it needs too much memory before that, it raises an exception. | Often finds the answer, which can be true. If not, it gives up after a [number of steps](limits.md#time) and is false, or it is the same exception. | Yes, so that the answer is the same on every computer | Nothing |
| D28 | `MATCHES` with letters from Unicode 16 that can be written in two ways, such as U+105C9 and U+105D2 with U+0307 | Doesn't see that they are the same, and changes a few of them into another letter | Sees it | No | Medium, with no gain |

### Filling in variables

| | What | On a Mac | Here | On purpose | To close it |
| --- | --- | --- | --- | --- | --- |
| D22 | [Filling in a variable](predicates.md#filling-in-variables-permanently) with the same name as the variable of a `SUBQUERY` | Since 10.7 the value is written over that one too, and evaluating raises an exception | The `SUBQUERY` keeps its variable | Yes | Small, but then the predicate stops working |
| D23 | Filling in a variable that is set with `:=` | The same as D22 | Is an error right away | Yes | Small, with no gain |

### Printing and comparing predicates

| | What | On a Mac | Here | On purpose | To close it |
| --- | --- | --- | --- | --- | --- |
| D24 | The order of the items of a set and the keys of a dictionary in `predicateFormat` | The order of the hash table | Sorted, with a [warning](predicates.md#the-text-of-a-predicate) | No | Comes with D11 |
| D27 | `isEqual` on 10.6 between lists, sets or dictionaries with numbers of the same value and another type in them, such as `{1}` and `{1.0}` | Depends on how each of them was made | Compares the values | No | Nothing |

## Regular expressions and strings

This is about `NSRegularExpression` and `compare:options:range:`, which behave as on macOS 27.3. There is no other release to choose.

These are an error here:

| | What | On a Mac | On purpose | To close it |
| --- | --- | --- | --- | --- |
| R1 | `regex-too-slow`: a search that takes more than 20 million steps, plus 1,000 for each UTF-16 unit of the string | Has no limit, and some searches never end | Yes | Nothing |
| R2 | `regex-stack-overflow`: a search that takes more memory than ICU allows | Ends as if there were no more matches | Yes, so that you know | Small |
| R3 | `regex-answer-too-large`: matches or a new string that are far larger than the string you searched, such as with a long template and a lot of matches | Works | Yes | Nothing |
| R4 | `range-outside-string`: a range outside of the string | `NSRegularExpression` raises an exception. `compare:options:range:` is documented to, but on 27.3 it compares something anyway. | Yes | Nothing |
| R5 | `range-outside-string` when replacing a match that ends before it starts, which only a range that begins in the middle of an emoji can have | Raises an exception | Yes | Nothing |
| R6 | `options-unknown`: an option bit that doesn't exist | Ignores it | Yes | Small |
| R7 | `options-unknown`: `NSMatchingReportProgress` and `NSMatchingReportCompletion`, which are for blocks | Calls your block while it searches | No | Large. Every language needs a way to call back into your code. |
| R8 | `string-half-pair`: an answer with half of an emoji in it, if your language can't have such a string. You only get one if a range begins or ends in the middle of an emoji. | Gives you the half | Yes | Can't be done in those languages |
| R9 | `replacementStringForResult:inString:offset:template:` with an offset that puts a group before the start of the string | Prints a warning and gives you NUL characters | Yes | Small, with no gain |
| R10 | `\N{...}`, `\p{name=SPACE}` and `[[:name=SPACE:]]` in a pattern, to match a character by its name | Works | Yes | Comes with E16 |

These have a different answer:

| | What | On a Mac | Here | On purpose | To close it |
| --- | --- | --- | --- | --- | --- |
| R12 | A group that repeats nothing forever, such as `(?:)++` or `(?:)*?b\|` | The search ends there without telling you | The search goes on after it | No | Medium. The loops have to run into the same limits as ICU's. |
| R13 | `\b` with `NSRegularExpressionUseUnicodeWordBoundaries`, or with `(?w)` in `MATCHES`, in Thai, Chinese, Japanese and similar text | Finds the words with a dictionary | Follows the general rules of Unicode | No | Large. It needs ICU's dictionaries, which would make every package a lot larger. |
| R15 | Comparing text with more than 32 combining marks in a row, if some of them stand for two marks each, such as U+0F73 for U+0F71 and U+0F72 | Often doesn't see that the two ways to write it are the same | Sees it | No | Medium, with no gain |
| R16 | Comparing a string with itself, as the same object, with a range that leaves out some of it | Is always the same | Is compared like any other | Yes | Nothing. Most languages can't tell if it is the same object. |
| R17 | `rangeAtIndex:` in Rust, with a number that the match doesn't have | Raises an exception | Gives you `None` | Yes, as that is usual in Rust | Nothing |

## Older releases

If you pick a release and the library isn't sure of the answer for it, you get the [warning](predicates.md#warnings) `release-rule-unconfirmed`.

| | What | On that release | Here | On purpose | To close it |
| --- | --- | --- | --- | --- | --- |
| O1 | 10.4 and 10.5 | | About one and a half times as many differences as with newer releases | No | Medium. There are a lot of small ones to go through. |
| O2 | `a & b`, `a \| b` and `a ^ b` as predicates of their own, without comparing them with anything | Only 10.5 has them | Don't parse | Yes | Medium, for one release |
| O3 | A `TERNARY` that you build from parts for 10.6 to 10.10 | Only formats could have one | Works | Yes | Small, with no gain |
| O5 | macOS 13 to 26 | Only the [smaller set of questions](testing.md#what-was-recorded) was asked | Does what the releases around them do, and iOS 17.5 and 26.5 | No | Asking those releases everything, and then fixing what turns up |
| O6 | The text of a set on 10.4, as in `CAST(aSet, 'NSString')` | Begins with where the set is in memory | Is an error | Yes | Nothing |
| O7 | The text of a date up to 10.6, as in `CAST(aDate, 'NSString')` | Is in the time zone of the Mac | Is in UTC | Yes, so that the answer is the same on every computer | Medium. It needs a way to say which time zone. |
| O8 | A real that is too large for an integer, such as `1e20.longLongValue`, up to macOS 12 | The recorded ones are from Intel Macs, which give the lowest number: -9223372036854775808 | 9223372036854775807, as on Apple silicon. On 10.4 it is as on Intel. | No | Small, but which one it is depends on the Mac and not on the release |
| O9 | `CAST` of text to `NSDate` with a year below 0100 or above 4000, as in `CAST('4001-01-01 00:00:00 +0000', 'NSDate')` | Wasn't recorded | Does what 27.3 does | No | Asking the older releases |

## The full list

Every question with a different answer is listed with a reason in [`spec/foundation/nspredicate/recorded-differences.yml`](../spec/foundation/nspredicate/recorded-differences.yml). [How it's tested](testing.md#known-differences) says what is in the other files.
