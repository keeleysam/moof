/*
Package foundation does what parts of Apple's Foundation do: NSPredicate and NSExpression, NSRegularExpression, and the comparison of strings that compare:options: does. It is the Rust library translated to Go, so it needs no cgo, no native libraries and no other modules.

# Predicates

PredicateWithFormat parses a format once, and NSPredicate.EvaluateWithObject answers it for an object, from any number of goroutines. These and the other names of Apple's API run on an engine that the program shares, made when it is first needed.

NSPredicate.Subclass takes a predicate apart into Apple's shapes (NSComparisonPredicate, NSCompoundPredicate and NSExpression), and functions such as PredicateWithLeftExpression and ExpressionForKeyPath make them from parts. ExpressionWithFormat and NSExpression.ExpressionValueWithObject work with an expression on its own.

What the library adds to Apple's API has a context and options, and is a method of Engine. SharedEngine is the shared one, and NewEngine makes another. Engine.PredicateWithFormat takes the macOS release to behave as, and Engine.EvaluatePredicate parses and evaluates in one call, for a format that is used once.

Objects, arguments and variables are Go values of these types:

  - nil, bool, string, integers that fit an int64, float32 and float64, and named types of those
  - time.Time, and []byte for data; any slice of a type of the kind uint8 is data too, a named one such as []Level included
  - slices, and maps with string keys (nil ones are empty)
  - NSSet, and a map whose values are struct{}, such as map[string]struct{}, which are sets
  - json.Number, which is an integer if it has no fraction or exponent and fits an int64, and a real otherwise
  - json.RawMessage, for any JSON, with its numbers read in the same way
  - pointers to these, where nil is null

An integer and a real are different: 7 / 2 is 3 and 7.0 / 2 is 3.5. An integer in a json.Number or a json.RawMessage that doesn't fit an int64 becomes a real, which rounds it, where a Go integer of that size is an error. So decode JSON for an object with json.Decoder.UseNumber, or pass it as a json.RawMessage: plain json.Unmarshal makes every number a real. A struct is an error.

# Regular expressions

RegularExpressionWithPattern is NSRegularExpression, as it behaves on macOS 27.3. The patterns and templates are those of ICU. It is made once, and its methods can be called from any number of goroutines. Engine has the same methods with a context, which take the expression.

A method takes the whole string, or with InRange the part of it that an NSRange names, and RangeOfSpan makes one from byte offsets. Apple's methods raise an exception for a range outside of the string, and here that is an error.

# Strings

Compare is compare:options:, as on macOS 27.3.

Positions in an NSRange are what NSString has, UTF-16 code units, and not bytes. Don't slice a Go string with one. NSTextCheckingResult.Text and NSTextCheckingResult.Span, which Apple doesn't have, give the text of a group and where it is in bytes.
*/
package foundation
