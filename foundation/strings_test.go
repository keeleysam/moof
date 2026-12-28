package foundation

import (
	"errors"
	"testing"
)

func TestCompare(t *testing.T) {
	for _, c := range []struct {
		a, b    string
		options NSStringCompareOptions
		want    NSComparisonResult
		within  []StringOption
	}{
		{"a", "b", 0, NSOrderedAscending, nil},
		{"b", "a", 0, NSOrderedDescending, nil},
		{"a", "a", 0, NSOrderedSame, nil},
		{"a", "A", NSCaseInsensitiveSearch, NSOrderedSame, nil},
		{"file10", "file9", 0, NSOrderedAscending, nil},
		{"file10", "file9", NSNumericSearch, NSOrderedDescending, nil},
		{"e\u0301", "é", 0, NSOrderedSame, nil},
		{"é", "e", NSDiacriticInsensitiveSearch, NSOrderedSame, nil},
		{"Ａ", "A", NSWidthInsensitiveSearch, NSOrderedSame, nil},
		{"😀 v2", "v2", 0, NSOrderedSame, []StringOption{InRange(NSRange{Location: 3, Length: 2})}},
	} {
		got, err := Compare(c.a, c.b, c.options, c.within...)
		if err != nil || got != c.want {
			t.Errorf("%q %q %d %v: %d, %v", c.a, c.b, c.options, c.within, got, err)
		}
	}
	var library *Error
	if _, err := Compare("a", "a", 0, InRange(NSRange{Location: 1, Length: 1})); !errors.As(err, &library) || library.Code != CodeRangeOutsideString {
		t.Error(err)
	}
	if _, err := Compare("a", "a", 1<<20); !errors.As(err, &library) {
		t.Error(err)
	}
	if _, err := Compare("\xed\xa0\x80", "a", 0); err == nil {
		t.Error("half a surrogate pair was taken")
	}
}
