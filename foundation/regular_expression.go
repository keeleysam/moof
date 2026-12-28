package foundation

import (
	"context"
	"errors"
	"fmt"
)

// NSRegularExpressionOptions are how a pattern is read, joined with |.
type NSRegularExpressionOptions uint64

// The values of NSRegularExpressionOptions.
const (
	NSRegularExpressionCaseInsensitive            NSRegularExpressionOptions = 1
	NSRegularExpressionAllowCommentsAndWhitespace NSRegularExpressionOptions = 2
	NSRegularExpressionIgnoreMetacharacters       NSRegularExpressionOptions = 4
	NSRegularExpressionDotMatchesLineSeparators   NSRegularExpressionOptions = 8
	NSRegularExpressionAnchorsMatchLines          NSRegularExpressionOptions = 16
	NSRegularExpressionUseUnixLineSeparators      NSRegularExpressionOptions = 32
	NSRegularExpressionUseUnicodeWordBoundaries   NSRegularExpressionOptions = 64
)

// String is the names of the constants that are in v, joined with |.
func (v NSRegularExpressionOptions) String() string {
	return joinedNames("NSRegularExpressionOptions", uint64(v), []bitName{
		{1, "NSRegularExpressionCaseInsensitive"}, {2, "NSRegularExpressionAllowCommentsAndWhitespace"}, {4, "NSRegularExpressionIgnoreMetacharacters"}, {8, "NSRegularExpressionDotMatchesLineSeparators"},
		{16, "NSRegularExpressionAnchorsMatchLines"}, {32, "NSRegularExpressionUseUnixLineSeparators"}, {64, "NSRegularExpressionUseUnicodeWordBoundaries"},
	})
}

// NSMatchingOptions are how one call matches, joined with |.
type NSMatchingOptions uint64

// The values of NSMatchingOptions. The two that are about reporting progress to a block aren't here.
const (
	NSMatchingAnchored               NSMatchingOptions = 4
	NSMatchingWithTransparentBounds  NSMatchingOptions = 8
	NSMatchingWithoutAnchoringBounds NSMatchingOptions = 16
)

// String is the names of the constants that are in v, joined with |.
func (v NSMatchingOptions) String() string {
	return joinedNames("NSMatchingOptions", uint64(v), []bitName{{4, "NSMatchingAnchored"}, {8, "NSMatchingWithTransparentBounds"}, {16, "NSMatchingWithoutAnchoringBounds"}})
}

// NSRegularExpression is a pattern that has been checked. It never changes.
type NSRegularExpression struct {
	pattern string
	options NSRegularExpressionOptions
	groups  int
	names   map[string]int
}

/*
RegularExpressionWithPattern is regularExpressionWithPattern:options:error:.

A pattern that isn't a regular expression is an *Error with the code regex-invalid.
*/
func RegularExpressionWithPattern(pattern string, options NSRegularExpressionOptions) (*NSRegularExpression, error) {
	e, err := SharedEngine()
	if err != nil {
		return nil, err
	}
	return e.RegularExpressionWithPattern(context.Background(), pattern, options)
}

// RegularExpressionWithPattern is the function of that name with a context.
func (e *Engine) RegularExpressionWithPattern(ctx context.Context, pattern string, options NSRegularExpressionOptions) (*NSRegularExpression, error) {
	if err := valid("pattern", pattern); err != nil {
		return nil, err
	}
	request := struct {
		Pattern string                     `json:"pattern"`
		Options NSRegularExpressionOptions `json:"options,omitempty"`
	}{pattern, options}
	var response struct {
		Groups int            `json:"groups"`
		Names  map[string]int `json:"names"`
	}
	if err := e.ask(ctx, "regex_info", request, &response); err != nil {
		return nil, err
	}
	return &NSRegularExpression{pattern: pattern, options: options, groups: response.Groups, names: response.Names}, nil
}

// EscapedPatternForString is escapedPatternForString:, a pattern that matches the string itself.
func EscapedPatternForString(s string) (string, error) { return escape(s, false) }

// EscapedTemplateForString is escapedTemplateForString:, a template that puts in the string itself.
func EscapedTemplateForString(s string) (string, error) { return escape(s, true) }

func escape(s string, template bool) (string, error) {
	if err := valid("string", s); err != nil {
		return "", err
	}
	request := struct {
		String   string `json:"string"`
		Template bool   `json:"template,omitempty"`
	}{s, template}
	var response struct {
		String string `json:"string"`
	}
	e, err := SharedEngine()
	if err != nil {
		return "", err
	}
	err = e.ask(context.Background(), "regex_escape", request, &response)
	return response.String, err
}

// Pattern is pattern.
func (re *NSRegularExpression) Pattern() string { return re.pattern }

// Options is options.
func (re *NSRegularExpression) Options() NSRegularExpressionOptions { return re.options }

// NumberOfCaptureGroups is numberOfCaptureGroups.
func (re *NSRegularExpression) NumberOfCaptureGroups() int { return re.groups }

// request is the request of a call that matches.
type regexRequest struct {
	Pattern         string                     `json:"pattern"`
	Options         NSRegularExpressionOptions `json:"options,omitempty"`
	String          string                     `json:"string"`
	MatchingOptions NSMatchingOptions          `json:"matchingOptions,omitempty"`
	Range           *wireRange                 `json:"range,omitempty"`
	Limit           int                        `json:"limit,omitempty"`
	Template        *string                    `json:"template,omitempty"`
}

var errNil = errors.New("foundation: the regular expression is nil or was never made")

func (re *NSRegularExpression) request(s string, options NSMatchingOptions, opts []StringOption) (regexRequest, error) {
	if re == nil {
		return regexRequest{}, errNil
	}
	if err := valid("string", s); err != nil {
		return regexRequest{}, err
	}
	return regexRequest{Pattern: re.pattern, Options: re.options, String: s, MatchingOptions: options, Range: stringOptions(opts).within}, nil
}

// with runs a method on the shared engine.
func with[T any](f func(e *Engine) (T, error)) (T, error) {
	e, err := SharedEngine()
	if err != nil {
		var none T
		return none, err
	}
	return f(e)
}

// MatchesInString is matchesInString:options:range:, every match from the first to the last.
func (re *NSRegularExpression) MatchesInString(s string, options NSMatchingOptions, opts ...StringOption) ([]*NSTextCheckingResult, error) {
	return with(func(e *Engine) ([]*NSTextCheckingResult, error) {
		return e.MatchesInString(context.Background(), re, s, options, opts...)
	})
}

// MatchesInString is the method of that name of an NSRegularExpression, with a context.
func (e *Engine) MatchesInString(ctx context.Context, re *NSRegularExpression, s string, options NSMatchingOptions, opts ...StringOption) ([]*NSTextCheckingResult, error) {
	return e.matches(ctx, re, 0, s, options, opts)
}

func (e *Engine) matches(ctx context.Context, re *NSRegularExpression, limit int, s string, options NSMatchingOptions, opts []StringOption) ([]*NSTextCheckingResult, error) {
	r, err := re.request(s, options, opts)
	if err != nil {
		return nil, err
	}
	r.Limit = limit
	var response struct {
		Matches [][]int `json:"matches"`
	}
	if err := e.ask(ctx, "regex_matches", r, &response); err != nil {
		return nil, err
	}
	shared := &positions{s: s}
	all := make([]NSTextCheckingResult, len(response.Matches))
	results := make([]*NSTextCheckingResult, len(response.Matches))
	for i, ranges := range response.Matches {
		if len(ranges) != 2*(re.groups+1) {
			return nil, fmt.Errorf("foundation: unreadable response: a match of %d numbers for %d groups", len(ranges), re.groups)
		}
		all[i] = NSTextCheckingResult{ranges: ranges, names: re.names, positions: shared}
		results[i] = &all[i]
	}
	return results, nil
}

// FirstMatchInString is firstMatchInString:options:range:. The result is nil if nothing matches.
func (re *NSRegularExpression) FirstMatchInString(s string, options NSMatchingOptions, opts ...StringOption) (*NSTextCheckingResult, error) {
	return with(func(e *Engine) (*NSTextCheckingResult, error) {
		return e.FirstMatchInString(context.Background(), re, s, options, opts...)
	})
}

// FirstMatchInString is the method of that name of an NSRegularExpression, with a context.
func (e *Engine) FirstMatchInString(ctx context.Context, re *NSRegularExpression, s string, options NSMatchingOptions, opts ...StringOption) (*NSTextCheckingResult, error) {
	results, err := e.matches(ctx, re, 1, s, options, opts)
	if err != nil || len(results) == 0 {
		return nil, err
	}
	return results[0], nil
}

// RangeOfFirstMatchInString is rangeOfFirstMatchInString:options:range:. The location is NSNotFound if nothing matches.
func (re *NSRegularExpression) RangeOfFirstMatchInString(s string, options NSMatchingOptions, opts ...StringOption) (NSRange, error) {
	return with(func(e *Engine) (NSRange, error) {
		return e.RangeOfFirstMatchInString(context.Background(), re, s, options, opts...)
	})
}

// RangeOfFirstMatchInString is the method of that name of an NSRegularExpression, with a context.
func (e *Engine) RangeOfFirstMatchInString(ctx context.Context, re *NSRegularExpression, s string, options NSMatchingOptions, opts ...StringOption) (NSRange, error) {
	result, err := e.FirstMatchInString(ctx, re, s, options, opts...)
	if err != nil || result == nil {
		return NSRange{Location: NSNotFound}, err
	}
	return result.Range(), nil
}

// NumberOfMatchesInString is numberOfMatchesInString:options:range:.
func (re *NSRegularExpression) NumberOfMatchesInString(s string, options NSMatchingOptions, opts ...StringOption) (int, error) {
	return with(func(e *Engine) (int, error) {
		return e.NumberOfMatchesInString(context.Background(), re, s, options, opts...)
	})
}

// NumberOfMatchesInString is the method of that name of an NSRegularExpression, with a context.
func (e *Engine) NumberOfMatchesInString(ctx context.Context, re *NSRegularExpression, s string, options NSMatchingOptions, opts ...StringOption) (int, error) {
	r, err := re.request(s, options, opts)
	if err != nil {
		return 0, err
	}
	var response struct {
		Count int `json:"count"`
	}
	err = e.ask(ctx, "regex_count", r, &response)
	return response.Count, err
}

/*
StringByReplacingMatchesInString is stringByReplacingMatchesInString:options:range:withTemplate:, the string with every match replaced by the template. In a template $1 is the text of the first group, and \ takes the next character as it is.
*/
func (re *NSRegularExpression) StringByReplacingMatchesInString(s string, options NSMatchingOptions, template string, opts ...StringOption) (string, error) {
	return with(func(e *Engine) (string, error) {
		return e.StringByReplacingMatchesInString(context.Background(), re, s, options, template, opts...)
	})
}

// StringByReplacingMatchesInString is the method of that name of an NSRegularExpression, with a context.
func (e *Engine) StringByReplacingMatchesInString(ctx context.Context, re *NSRegularExpression, s string, options NSMatchingOptions, template string, opts ...StringOption) (string, error) {
	r, err := re.request(s, options, opts)
	if err != nil {
		return "", err
	}
	if err := valid("template", template); err != nil {
		return "", err
	}
	r.Template = &template
	var response struct {
		String string `json:"string"`
	}
	err = e.ask(ctx, "regex_replace", r, &response)
	return response.String, err
}

// ReplacementStringForResult is replacementStringForResult:inString:offset:template:, the template filled in for one match. The offset is added to the positions of the result, for a string that has changed before the match since it was matched.
func (re *NSRegularExpression) ReplacementStringForResult(result *NSTextCheckingResult, s string, offset int, template string) (string, error) {
	return with(func(e *Engine) (string, error) {
		return e.ReplacementStringForResult(context.Background(), re, result, s, offset, template)
	})
}

// ReplacementStringForResult is the method of that name of an NSRegularExpression, with a context.
func (e *Engine) ReplacementStringForResult(ctx context.Context, re *NSRegularExpression, result *NSTextCheckingResult, s string, offset int, template string) (string, error) {
	r, err := re.request(s, 0, nil)
	if err != nil {
		return "", err
	}
	if result == nil {
		return "", errors.New("foundation: the result is nil")
	}
	if err := valid("template", template); err != nil {
		return "", err
	}
	replacement := struct {
		Pattern  string                     `json:"pattern"`
		Options  NSRegularExpressionOptions `json:"options,omitempty"`
		String   string                     `json:"string"`
		Match    []int                      `json:"match"`
		Offset   int                        `json:"offset"`
		Template string                     `json:"template"`
	}{r.Pattern, r.Options, r.String, result.ranges, offset, template}
	var response struct {
		String string `json:"string"`
	}
	err = e.ask(ctx, "regex_replacement", replacement, &response)
	return response.String, err
}
