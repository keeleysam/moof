package foundation

import (
	"context"
	"fmt"
	"math"
	"strconv"
	"strings"
	"unicode/utf8"
)

// NSNotFound is the location of a range that isn't there.
const NSNotFound = math.MaxInt

// NSRange is a part of a string: where it starts and how long it is, both in UTF-16 code units.
type NSRange struct {
	Location int
	Length   int
}

/*
RangeOfSpan is the NSRange of s[start:end], for a part of a string that was found in Go, such as with strings.Index, and is to be searched or compared. It is an extra, which Apple's doesn't have, and the other way round from NSTextCheckingResult.Span.

It is an error for start or end to be outside of s or inside of a character, for end to be before start, and for s not to be valid UTF-8.
*/
func RangeOfSpan(s string, start, end int) (NSRange, error) {
	if err := valid("string", s); err != nil {
		return NSRange{}, err
	}
	if start < 0 || end > len(s) || start > end {
		return NSRange{}, fmt.Errorf("foundation: [%d:%d] isn't a part of a string of %d bytes", start, end, len(s))
	}
	for _, at := range [2]int{start, end} {
		if at < len(s) && !utf8.RuneStart(s[at]) {
			return NSRange{}, fmt.Errorf("foundation: the byte %d is inside of a character", at)
		}
	}
	location := units(s[:start])
	return NSRange{Location: location, Length: units(s[start:end])}, nil
}

// units is how many UTF-16 code units s has.
func units(s string) int {
	n := 0
	for _, r := range s {
		n += width(r)
	}
	return n
}

// StringOption is an option of a method that works on a string: Compare and the methods of an NSRegularExpression.
type StringOption func(*stringConfig)

type stringConfig struct {
	within *wireRange
}

// wireRange is an NSRange as a request has it: [location, length].
type wireRange [2]int

// InRange is the range: argument of Apple's methods, the part of the string to work on. Without it that is the whole string, and of more than one the last counts.
func InRange(r NSRange) StringOption {
	return func(c *stringConfig) { c.within = &wireRange{r.Location, r.Length} }
}

func stringOptions(opts []StringOption) stringConfig {
	var config stringConfig
	for _, opt := range opts {
		opt(&config)
	}
	return config
}

// NSComparisonResult is the order of two things.
type NSComparisonResult int

// The values of NSComparisonResult.
const (
	NSOrderedAscending  NSComparisonResult = -1
	NSOrderedSame       NSComparisonResult = 0
	NSOrderedDescending NSComparisonResult = 1
)

// String is the name of the constant.
func (v NSComparisonResult) String() string {
	switch v {
	case NSOrderedAscending:
		return "NSOrderedAscending"
	case NSOrderedSame:
		return "NSOrderedSame"
	case NSOrderedDescending:
		return "NSOrderedDescending"
	}
	return "NSComparisonResult(" + strconv.Itoa(int(v)) + ")"
}

// NSStringCompareOptions are how two strings are compared, joined with |.
type NSStringCompareOptions uint64

// The values of NSStringCompareOptions.
const (
	NSCaseInsensitiveSearch NSStringCompareOptions = 1
	NSLiteralSearch         NSStringCompareOptions = 2
	// NSBackwardsSearch has no effect in Compare, as on a Mac.
	NSBackwardsSearch NSStringCompareOptions = 4
	// NSAnchoredSearch has no effect in Compare, as on a Mac.
	NSAnchoredSearch             NSStringCompareOptions = 8
	NSNumericSearch              NSStringCompareOptions = 64
	NSDiacriticInsensitiveSearch NSStringCompareOptions = 128
	NSWidthInsensitiveSearch     NSStringCompareOptions = 256
	NSForcedOrderingSearch       NSStringCompareOptions = 512
	// NSRegularExpressionSearch has no effect in Compare, as on a Mac.
	NSRegularExpressionSearch NSStringCompareOptions = 1024
)

// String is the names of the constants that are in v, joined with |.
func (v NSStringCompareOptions) String() string {
	return joinedNames("NSStringCompareOptions", uint64(v), []bitName{
		{1, "NSCaseInsensitiveSearch"}, {2, "NSLiteralSearch"}, {4, "NSBackwardsSearch"}, {8, "NSAnchoredSearch"}, {64, "NSNumericSearch"},
		{128, "NSDiacriticInsensitiveSearch"}, {256, "NSWidthInsensitiveSearch"}, {512, "NSForcedOrderingSearch"}, {1024, "NSRegularExpressionSearch"},
	})
}

type bitName struct {
	bit  uint64
	name string
}

// joinedNames is the String of a type of options, with the number of the bits that have no name.
func joinedNames(kind string, v uint64, bits []bitName) string {
	var names []string
	for _, b := range bits {
		if v&b.bit != 0 {
			names = append(names, b.name)
			v &^= b.bit
		}
	}
	if v != 0 {
		names = append(names, strconv.FormatUint(v, 10))
	}
	if names == nil {
		return kind + "(0)"
	}
	return strings.Join(names, "|")
}

/*
Compare is compare:options:, or compare:options:range: with InRange, whose range is the part of a that is compared with all of b.

It returns an *Error for options that don't exist and for a range outside of a, where NSString raises an exception.
*/
func Compare(a, b string, options NSStringCompareOptions, opts ...StringOption) (NSComparisonResult, error) {
	e, err := SharedEngine()
	if err != nil {
		return 0, err
	}
	return e.Compare(context.Background(), a, b, options, opts...)
}

// Compare is the function of that name with a context.
func (e *Engine) Compare(ctx context.Context, a, b string, options NSStringCompareOptions, opts ...StringOption) (NSComparisonResult, error) {
	if err := valid("a", a); err != nil {
		return 0, err
	}
	if err := valid("b", b); err != nil {
		return 0, err
	}
	request := struct {
		A       string                 `json:"a"`
		B       string                 `json:"b"`
		Options NSStringCompareOptions `json:"options,omitempty"`
		Range   *wireRange             `json:"range,omitempty"`
	}{A: a, B: b, Options: options, Range: stringOptions(opts).within}
	var response struct {
		Result NSComparisonResult `json:"result"`
	}
	err := e.ask(ctx, "string_compare", request, &response)
	return response.Result, err
}
