package foundation

import (
	"context"
	"errors"
	"reflect"
	"strings"
	"sync"
	"testing"
)

func regex(t *testing.T, pattern string, options NSRegularExpressionOptions) *NSRegularExpression {
	t.Helper()
	re, err := RegularExpressionWithPattern(pattern, options)
	if err != nil {
		t.Fatal(err)
	}
	return re
}

func span(location, length int) NSRange {
	return NSRange{Location: location, Length: length}
}

var notFound = span(NSNotFound, 0)

// A string with a character outside of the BMP, one that is two units and four bytes, and a combined one.
const mixed = "😀 cafe\u0301 2024-12 👨‍👩‍👧 1999-01"

func TestPositionsAreInUTF16Units(t *testing.T) {
	re := regex(t, `(?<year>\d{4})-(\d\d)(x)?`, 0)
	if re.NumberOfCaptureGroups() != 3 || re.Pattern() != `(?<year>\d{4})-(\d\d)(x)?` || re.Options() != 0 {
		t.Error(re.NumberOfCaptureGroups(), re.Pattern(), re.Options())
	}
	matches, err := re.MatchesInString(mixed, 0)
	if err != nil || len(matches) != 2 {
		t.Fatal(len(matches), err)
	}
	m := matches[0]
	if m.Range() != span(9, 7) || m.NumberOfRanges() != 4 || m.RangeAtIndex(1) != span(9, 4) || m.RangeAtIndex(2) != span(14, 2) {
		t.Error(m.Range(), m.NumberOfRanges(), m.RangeAtIndex(1), m.RangeAtIndex(2))
	}
	if m.RangeAtIndex(3) != notFound || m.RangeWithName("year") != span(9, 4) || m.RangeWithName("month") != notFound {
		t.Error(m.RangeAtIndex(3), m.RangeWithName("year"), m.RangeWithName("month"))
	}
	if matches[1].Range() != span(26, 7) {
		t.Error(matches[1].Range())
	}
	for i, want := range []string{"2024-12", "1999-01"} {
		text, ok := matches[i].Text(0)
		start, end, spanned := matches[i].Span(0)
		if !ok || !spanned || text != want || mixed[start:end] != want {
			t.Error(text, ok, start, end, spanned)
		}
	}
	for _, group := range []int{-1, 3, 4} {
		if text, ok := m.Text(group); ok || text != "" {
			t.Error(group, text)
		}
	}
	defer func() {
		if recover() == nil {
			t.Error("there is no range 4")
		}
	}()
	m.RangeAtIndex(4)
}

func TestManyMatchesInALongStringAreReadOnce(t *testing.T) {
	const count = 20000
	s := strings.Repeat("😀é ab ", count)
	matches, err := regex(t, `(a)(b)`, 0).MatchesInString(s, 0)
	if err != nil || len(matches) != count {
		t.Fatal(len(matches), err)
	}
	for i, m := range matches {
		text, ok := m.Text(2)
		start, _, _ := m.Span(0)
		if !ok || text != "b" || start != i*len("😀é ab ")+len("😀é ") || m.Range().Location != i*7+4 {
			t.Fatal(i, text, ok, start, m.Range())
		}
	}
	if passes := matches[0].positions.passes; passes != 1 || matches[count-1].positions != matches[0].positions {
		t.Errorf("the string was gone through %d times", passes)
	}
}

func TestTheWholeStringOrARange(t *testing.T) {
	re := regex(t, "a+", 0)
	s := "aa 😀 aaa a"
	for _, c := range []struct {
		within []StringOption
		count  int
		first  NSRange
	}{
		{nil, 3, span(0, 2)},
		{[]StringOption{InRange(span(1, 8))}, 2, span(1, 1)},
		{[]StringOption{InRange(span(2, 4))}, 0, notFound},
		{[]StringOption{InRange(span(len("aa x aaa a")+1, 0))}, 0, notFound},
		// of two ranges the last counts
		{[]StringOption{InRange(span(2, 4)), InRange(span(1, 8))}, 2, span(1, 1)},
	} {
		count, err := re.NumberOfMatchesInString(s, 0, c.within...)
		first, firstErr := re.RangeOfFirstMatchInString(s, 0, c.within...)
		match, matchErr := re.FirstMatchInString(s, 0, c.within...)
		if err != nil || firstErr != nil || matchErr != nil || count != c.count || first != c.first || (match == nil) != (c.count == 0) || match != nil && match.Range() != c.first {
			t.Error(c.within, count, first, match, err, firstErr, matchErr)
		}
	}
	if count, err := re.NumberOfMatchesInString(s, NSMatchingAnchored); count != 1 || err != nil {
		t.Error(count, err)
	}
}

// Every method that takes a range says that one outside of the string is that, and not something else.
func TestARangeOutsideOfTheString(t *testing.T) {
	re := regex(t, "a+", 0)
	s := "aa 😀 aaa a"
	for name, outside := range outsideRanges {
		t.Run(name, func(t *testing.T) {
			in := InRange(outside)
			for method, err := range map[string]error{
				"matches": second(re.MatchesInString(s, 0, in)),
				"first":   second(re.FirstMatchInString(s, 0, in)),
				"range":   second(re.RangeOfFirstMatchInString(s, 0, in)),
				"count":   second(re.NumberOfMatchesInString(s, 0, in)),
				"replace": second(re.StringByReplacingMatchesInString(s, 0, "x", in)),
				"compare": second(Compare(s, s, 0, in)),
			} {
				var library *Error
				if !errors.As(err, &library) || library.Code != CodeRangeOutsideString || !errors.Is(err, ErrRangeOutsideString) {
					t.Error(method, err)
				}
			}
		})
	}
}

var outsideRanges = map[string]NSRange{
	"too long":            {Location: 0, Length: 100},
	"starting after":      {Location: 100, Length: 0},
	"negative location":   {Location: -1, Length: 1},
	"negative length":     {Location: 1, Length: -1},
	"NSNotFound":          {Location: NSNotFound, Length: 0},
	"location of 33 bits": {Location: 1 << 32, Length: 0},
	"length of 33 bits":   {Location: 0, Length: 1 << 32},
}

func TestRangeOfFirstMatchInStringTakesTheOptions(t *testing.T) {
	re := regex(t, "b", 0)
	for options, want := range map[NSMatchingOptions]NSRange{0: span(1, 1), NSMatchingAnchored: notFound} {
		if got, err := re.RangeOfFirstMatchInString("ab", options); err != nil || got != want {
			t.Error(options, got, err)
		}
	}
}

func TestAnAnswerWithHalfOfASurrogatePair(t *testing.T) {
	_, err := regex(t, ".", 0).StringByReplacingMatchesInString("😀😀", 0, "x", InRange(span(0, 3)))
	var library *Error
	if !errors.As(err, &library) || library.Code != CodeStringHalfPair || !errors.Is(err, ErrStringHalfPair) {
		t.Error(err)
	}
}

func TestAGroupByItsName(t *testing.T) {
	re := regex(t, `(?<digit>\d)(?<letter>x)?`, 0)
	m, err := re.FirstMatchInString("é1", 0)
	if err != nil || m == nil {
		t.Fatal(m, err)
	}
	if text, ok := m.TextWithName("digit"); text != "1" || !ok {
		t.Error(text, ok)
	}
	if start, end, ok := m.SpanWithName("digit"); start != 2 || end != 3 || !ok {
		t.Error(start, end, ok)
	}
	// a group that took no part, and names that there is no group of
	for _, name := range []string{"letter", "other", ""} {
		text, ok := m.TextWithName(name)
		start, end, found := m.SpanWithName(name)
		if text != "" || ok || start != 0 || end != 0 || found || m.RangeWithName(name).Location != NSNotFound {
			t.Error(name, text, ok, start, end, found, m.RangeWithName(name))
		}
	}
}

func TestRangeOfSpan(t *testing.T) {
	s := "é😀a"
	for _, c := range []struct {
		start, end int
		want       NSRange
	}{{0, len(s), span(0, 4)}, {2, 6, span(1, 2)}, {6, 7, span(3, 1)}, {7, 7, span(4, 0)}, {0, 0, span(0, 0)}} {
		if got, err := RangeOfSpan(s, c.start, c.end); err != nil || got != c.want {
			t.Error(c.start, c.end, got, err)
		}
	}
	// outside of the string, backwards, and inside of é and of the emoji
	for _, c := range [][2]int{{-1, 0}, {0, 8}, {8, 8}, {2, 0}, {1, 2}, {0, 1}, {3, 6}, {2, 5}} {
		if got, err := RangeOfSpan(s, c[0], c[1]); err == nil {
			t.Error(c, got)
		}
	}
	if _, err := RangeOfSpan("\xff", 0, 1); err == nil {
		t.Error("it isn't UTF-8")
	}
}

func TestOneMatchInManyGoroutinesConcurrently(t *testing.T) {
	s := strings.Repeat("😀 ", 200) + "end"
	m, err := regex(t, "end", 0).FirstMatchInString(s, 0)
	if err != nil || m == nil {
		t.Fatal(m, err)
	}
	var wg sync.WaitGroup
	start := make(chan struct{})
	for range 16 {
		wg.Go(func() {
			<-start
			if text, ok := m.Text(0); text != "end" || !ok {
				t.Error(text, ok)
			}
		})
	}
	close(start)
	wg.Wait()
}

func TestReplacing(t *testing.T) {
	re := regex(t, `(\w+)@(\w+)`, 0)
	s := "😀 ana@example, bo@test"
	got, err := re.StringByReplacingMatchesInString(s, 0, `$2 \$1 $1`)
	if err != nil || got != "😀 example $1 ana, test $1 bo" {
		t.Error(got, err)
	}
	got, err = re.StringByReplacingMatchesInString(s, 0, "x", InRange(span(0, 14)))
	if err != nil || got != "😀 x, bo@test" {
		t.Error(got, err)
	}
	m, err := re.FirstMatchInString(s, 0)
	if err != nil {
		t.Fatal(err)
	}
	one, err := re.ReplacementStringForResult(m, s, 0, "<$0|$2>")
	if err != nil || one != "<ana@example|example>" {
		t.Error(one, err)
	}
	// the string has two units more in front of the match than it had
	moved, err := re.ReplacementStringForResult(m, "> "+s, 2, "$1")
	if err != nil || moved != "ana" {
		t.Error(moved, err)
	}
	if _, err := re.ReplacementStringForResult(nil, s, 0, "x"); err == nil {
		t.Error("there is no result")
	}
}

func TestEscaping(t *testing.T) {
	const s = `a.b*c$1\d(😀)`
	pattern, err := EscapedPatternForString(s)
	if err != nil {
		t.Fatal(err)
	}
	if got, err := regex(t, pattern, 0).RangeOfFirstMatchInString(s, 0); err != nil || got != span(0, 13) {
		t.Error(pattern, got, err)
	}
	template, err := EscapedTemplateForString(s)
	if err != nil {
		t.Fatal(err)
	}
	if got, err := regex(t, "x", 0).StringByReplacingMatchesInString("x", 0, template); err != nil || got != s {
		t.Error(template, got, err)
	}
}

func TestOptionsOfAPattern(t *testing.T) {
	for _, c := range []struct {
		pattern string
		options NSRegularExpressionOptions
		s       string
		want    int
	}{
		{"a", NSRegularExpressionCaseInsensitive, "aA", 2},
		{"a # b", NSRegularExpressionAllowCommentsAndWhitespace, "a", 1},
		{"a.b", NSRegularExpressionIgnoreMetacharacters, "a.b axb", 1},
		{"a.b", NSRegularExpressionDotMatchesLineSeparators, "a\nb", 1},
		{"^a", NSRegularExpressionAnchorsMatchLines, "a\na", 2},
		{"a.b", NSRegularExpressionUseUnixLineSeparators, "a\rb", 1},
		{`\b`, NSRegularExpressionUseUnicodeWordBoundaries, "can't", 2},
	} {
		if got, err := regex(t, c.pattern, c.options).NumberOfMatchesInString(c.s, 0); err != nil || got != c.want {
			t.Error(c.pattern, c.options, got, err)
		}
	}
}

func TestErrors(t *testing.T) {
	var library *Error
	if _, err := RegularExpressionWithPattern("(", 0); !errors.As(err, &library) || library.Code != "regex-invalid" {
		t.Error(err)
	}
	if _, err := RegularExpressionWithPattern("a", 1<<20); !errors.As(err, &library) {
		t.Error(err)
	}
	re := regex(t, "a", 0)
	if _, err := re.MatchesInString("a", 1<<20); !errors.As(err, &library) {
		t.Error(err)
	}
	// half of a surrogate pair, as the bytes that would encode it
	const half = "\xed\xa0\x80"
	for name, err := range map[string]error{
		"pattern":  second(RegularExpressionWithPattern(half, 0)),
		"string":   second(re.MatchesInString(half, 0)),
		"count":    second(re.NumberOfMatchesInString(half, 0)),
		"template": second(re.StringByReplacingMatchesInString("a", 0, half)),
		"escape":   second(EscapedPatternForString(half)),
	} {
		if err == nil || !strings.Contains(err.Error(), "not valid UTF-8") {
			t.Error(name, err)
		}
	}
	var none *NSRegularExpression
	if _, err := none.MatchesInString("a", 0); err == nil {
		t.Error("there is no expression")
	}
}

// A pattern that would take too long ends with an error, as MATCHES does.
func TestAPatternThatTakesTooLong(t *testing.T) {
	var library *Error
	s := strings.Repeat("a", 5000) + "!"
	// a back reference is what makes the search go back to try again
	if _, err := regex(t, `(a+)\1+$`, 0).NumberOfMatchesInString(s, 0); !errors.As(err, &library) || library.Code != CodeRegexTooSlow {
		t.Error(err)
	}
}

func TestAContextThatIsDone(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	re := regex(t, "a", 0)
	e, err := SharedEngine()
	if err != nil {
		t.Fatal(err)
	}
	for name, err := range map[string]error{
		"new":         second(e.RegularExpressionWithPattern(ctx, "a", 0)),
		"matches":     second(e.MatchesInString(ctx, re, "a", 0)),
		"first":       second(e.FirstMatchInString(ctx, re, "a", 0)),
		"range":       second(e.RangeOfFirstMatchInString(ctx, re, "a", 0)),
		"count":       second(e.NumberOfMatchesInString(ctx, re, "a", 0)),
		"replace":     second(e.StringByReplacingMatchesInString(ctx, re, "a", 0, "b")),
		"replacement": second(e.ReplacementStringForResult(ctx, re, &NSTextCheckingResult{ranges: []int{0, 1}}, "a", 0, "b")),
		"compare":     second(e.Compare(ctx, "a", "b", 0)),
	} {
		if !errors.Is(err, context.Canceled) {
			t.Error(name, err)
		}
	}
}

func second[T any](_ T, err error) error { return err }

func TestOneExpressionInManyGoroutinesConcurrently(t *testing.T) {
	re := regex(t, `\d+`, 0)
	var wg sync.WaitGroup
	for range 16 {
		wg.Go(func() {
			matches, err := re.MatchesInString("1 22 333", 0)
			if err != nil {
				t.Error(err)
				return
			}
			var texts []string
			for _, m := range matches {
				text, _ := m.Text(0)
				texts = append(texts, text)
			}
			if !reflect.DeepEqual(texts, []string{"1", "22", "333"}) {
				t.Error(texts)
			}
		})
	}
	wg.Wait()
}
