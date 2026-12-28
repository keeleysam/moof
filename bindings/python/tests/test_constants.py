"""The option and result constants against Apple's numbers."""

import unittest

from moof import foundation

NUMBERS = {
    "NSRegularExpressionCaseInsensitive": 1,
    "NSRegularExpressionAllowCommentsAndWhitespace": 2,
    "NSRegularExpressionIgnoreMetacharacters": 4,
    "NSRegularExpressionDotMatchesLineSeparators": 8,
    "NSRegularExpressionAnchorsMatchLines": 16,
    "NSRegularExpressionUseUnixLineSeparators": 32,
    "NSRegularExpressionUseUnicodeWordBoundaries": 64,
    "NSMatchingAnchored": 4,
    "NSMatchingWithTransparentBounds": 8,
    "NSMatchingWithoutAnchoringBounds": 16,
    "NSCaseInsensitiveSearch": 1,
    "NSLiteralSearch": 2,
    "NSBackwardsSearch": 4,
    "NSAnchoredSearch": 8,
    "NSNumericSearch": 64,
    "NSDiacriticInsensitiveSearch": 128,
    "NSWidthInsensitiveSearch": 256,
    "NSForcedOrderingSearch": 512,
    "NSRegularExpressionSearch": 1024,
    "NSCaseInsensitivePredicateOption": 1,
    "NSDiacriticInsensitivePredicateOption": 2,
    "NSNormalizedPredicateOption": 4,
    "NSOrderedAscending": -1,
    "NSOrderedSame": 0,
    "NSOrderedDescending": 1,
}


class ConstantTests(unittest.TestCase):
    def test_the_constants_have_apple_numbers(self):
        for name, number in NUMBERS.items():
            with self.subTest(name):
                constant = getattr(foundation, name)
                self.assertEqual((int(constant), constant.name), (number, name))


if __name__ == "__main__":
    unittest.main()
