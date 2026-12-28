package foundation

import (
	"fmt"
	"testing"
)

// The constants against Apple's numbers, with the names that String gives.
func TestTheConstantsHaveAppleNumbers(t *testing.T) {
	for _, c := range []struct {
		constant fmt.Stringer
		number   uint64
		name     string
	}{
		{NSRegularExpressionCaseInsensitive, 1, "NSRegularExpressionCaseInsensitive"},
		{NSRegularExpressionAllowCommentsAndWhitespace, 2, "NSRegularExpressionAllowCommentsAndWhitespace"},
		{NSRegularExpressionIgnoreMetacharacters, 4, "NSRegularExpressionIgnoreMetacharacters"},
		{NSRegularExpressionDotMatchesLineSeparators, 8, "NSRegularExpressionDotMatchesLineSeparators"},
		{NSRegularExpressionAnchorsMatchLines, 16, "NSRegularExpressionAnchorsMatchLines"},
		{NSRegularExpressionUseUnixLineSeparators, 32, "NSRegularExpressionUseUnixLineSeparators"},
		{NSRegularExpressionUseUnicodeWordBoundaries, 64, "NSRegularExpressionUseUnicodeWordBoundaries"},
		{NSMatchingAnchored, 4, "NSMatchingAnchored"},
		{NSMatchingWithTransparentBounds, 8, "NSMatchingWithTransparentBounds"},
		{NSMatchingWithoutAnchoringBounds, 16, "NSMatchingWithoutAnchoringBounds"},
		{NSCaseInsensitiveSearch, 1, "NSCaseInsensitiveSearch"},
		{NSLiteralSearch, 2, "NSLiteralSearch"},
		{NSBackwardsSearch, 4, "NSBackwardsSearch"},
		{NSAnchoredSearch, 8, "NSAnchoredSearch"},
		{NSNumericSearch, 64, "NSNumericSearch"},
		{NSDiacriticInsensitiveSearch, 128, "NSDiacriticInsensitiveSearch"},
		{NSWidthInsensitiveSearch, 256, "NSWidthInsensitiveSearch"},
		{NSForcedOrderingSearch, 512, "NSForcedOrderingSearch"},
		{NSRegularExpressionSearch, 1024, "NSRegularExpressionSearch"},
		{NSCaseInsensitivePredicateOption, 1, "NSCaseInsensitivePredicateOption"},
		{NSDiacriticInsensitivePredicateOption, 2, "NSDiacriticInsensitivePredicateOption"},
		{NSNormalizedPredicateOption, 4, "NSNormalizedPredicateOption"},
	} {
		if got := fmt.Sprintf("%d", c.constant); got != fmt.Sprint(c.number) || c.constant.String() != c.name {
			t.Errorf("%s is %s with the name %s, want %d", c.name, got, c.constant, c.number)
		}
	}
	for result, want := range map[NSComparisonResult]string{-1: "NSOrderedAscending", 0: "NSOrderedSame", 1: "NSOrderedDescending", 2: "NSComparisonResult(2)"} {
		if result.String() != want {
			t.Error(int(result), result)
		}
	}
	if NSOrderedAscending != -1 || NSOrderedSame != 0 || NSOrderedDescending != 1 {
		t.Error("the values of NSComparisonResult")
	}
	for got, want := range map[fmt.Stringer]string{
		NSRegularExpressionOptions(0):   "NSRegularExpressionOptions(0)",
		NSRegularExpressionOptions(129): "NSRegularExpressionCaseInsensitive|128",
		NSMatchingAnchored | 16:         "NSMatchingAnchored|NSMatchingWithoutAnchoringBounds",
		NSMatchingOptions(0):            "NSMatchingOptions(0)",
		NSStringCompareOptions(0):       "NSStringCompareOptions(0)",
		NSStringCompareOptions(64 | 1):  "NSCaseInsensitiveSearch|NSNumericSearch",
		NSStringCompareOptions(1 << 40): "1099511627776",
	} {
		if got.String() != want {
			t.Error(got, "want", want)
		}
	}
}
