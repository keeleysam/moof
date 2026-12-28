"""NSRegularExpression and compare:options:."""

import concurrent.futures
import unittest

from moof.foundation import (
    FoundationError,
    NSCaseInsensitiveSearch,
    NSDiacriticInsensitiveSearch,
    NSMatchingAnchored,
    NSNotFound,
    NSNumericSearch,
    NSOrderedAscending,
    NSOrderedDescending,
    NSOrderedSame,
    NSRange,
    NSRegularExpression,
    NSRegularExpressionAllowCommentsAndWhitespace,
    NSRegularExpressionAnchorsMatchLines,
    NSRegularExpressionCaseInsensitive,
    NSRegularExpressionDotMatchesLineSeparators,
    NSRegularExpressionIgnoreMetacharacters,
    NSRegularExpressionUseUnicodeWordBoundaries,
    NSRegularExpressionUseUnixLineSeparators,
    NSTextCheckingResult,
    NSWidthInsensitiveSearch,
    _regex,
    compare,
    range_of_span,
)

NOT_FOUND = NSRange(NSNotFound, 0)

# A character outside of the BMP, which is two UTF-16 units and one of a str, and a combined one.
MIXED = "\U0001f600 cafe\u0301 2024-12 \U0001f468\u200d\U0001f469\u200d\U0001f467 1999-01"


class RegexTests(unittest.TestCase):
    def test_positions_are_in_utf16_units(self):
        re = NSRegularExpression.regular_expression_with_pattern(r"(?<year>\d{4})-(\d\d)(x)?")
        self.assertEqual((re.number_of_capture_groups, re.pattern, re.options), (3, r"(?<year>\d{4})-(\d\d)(x)?", 0))
        first, second = re.matches_in_string(MIXED)
        self.assertEqual((first.range, first.number_of_ranges, first.range_at_index(1), first.range_at_index(2)), (NSRange(9, 7), 4, NSRange(9, 4), NSRange(14, 2)))
        self.assertEqual((first.range_at_index(3), first.range_with_name("year"), first.range_with_name("month")), (NOT_FOUND, NSRange(9, 4), NOT_FOUND))
        self.assertEqual(second.range, NSRange(26, 7))
        for match, text in ((first, "2024-12"), (second, "1999-01")):
            start, end = match.span()
            self.assertEqual((match.text(), MIXED[start:end]), (text, text))
        self.assertEqual(first.span(), (8, 15))
        self.assertEqual([first.text(group) for group in (-1, 3, 4)], [None, None, None])
        for index in (-1, 4):
            self.assertRaises(IndexError, first.range_at_index, index)
        self.assertRaises(TypeError, NSTextCheckingResult)

    def test_many_matches_in_a_long_string_are_read_once(self):
        count = 20000
        matches = NSRegularExpression("(a)(b)").matches_in_string("\U0001f600\u00e9 ab " * count)
        self.assertEqual(len(matches), count)
        for i, match in enumerate(matches):
            self.assertEqual((match.text(2), match.span()[0], match.range.location), ("b", i * 6 + 3, i * 7 + 4))
        self.assertEqual((matches[0]._positions.passes, matches[0]._positions is matches[-1]._positions), (1, True))

    def test_positions_inside_of_a_pair(self):
        positions = _regex._Positions("a\U0001f600b\U0001f600")
        self.assertEqual([positions.index(unit) for unit in range(7)], [0, 1, None, 2, 3, None, 4])
        self.assertEqual(positions.passes, 1)

    def test_the_whole_string_or_a_range(self):
        re, string = NSRegularExpression("a+"), "aa \U0001f600 aaa a"
        for within, count, first in ((None, 3, NSRange(0, 2)), (NSRange(1, 8), 2, NSRange(1, 1)), ((2, 4), 0, NOT_FOUND), ((11, 0), 0, NOT_FOUND)):
            with self.subTest(within):
                match = re.first_match_in_string(string, 0, within)
                self.assertEqual((re.number_of_matches_in_string(string, range=within), re.range_of_first_match_in_string(string, range=within)), (count, first))
                self.assertEqual(None if match is None else match.range, first if count else None)
        self.assertEqual(re.number_of_matches_in_string(string, NSMatchingAnchored), 1)

    def test_a_range_outside_of_the_string(self):
        re, string = NSRegularExpression("a+"), "aa \U0001f600 aaa a"
        calls = (
            ("matches", lambda outside: re.matches_in_string(string, range=outside)),
            ("first", lambda outside: re.first_match_in_string(string, range=outside)),
            ("range", lambda outside: re.range_of_first_match_in_string(string, range=outside)),
            ("count", lambda outside: re.number_of_matches_in_string(string, range=outside)),
            ("replace", lambda outside: re.string_by_replacing_matches_in_string(string, range=outside, template="x")),
            ("compare", lambda outside: compare(string, string, range=outside)),
        )
        for outside in ((0, 100), (100, 0), (-1, 1), (1, -1), NOT_FOUND, (1 << 32, 0), (0, 1 << 32)):
            for name, call in calls:
                with self.subTest(name, range=outside):
                    with self.assertRaises(FoundationError) as raised:
                        call(outside)
                    self.assertEqual(raised.exception.code, "range-outside-string")

    def test_the_first_range_takes_the_options(self):
        re = NSRegularExpression("b")
        self.assertEqual(re.range_of_first_match_in_string("ab"), NSRange(1, 1))
        self.assertEqual(re.range_of_first_match_in_string("ab", NSMatchingAnchored), NOT_FOUND)

    def test_a_group_by_its_name(self):
        match = NSRegularExpression(r"(?<digit>\d)(?<letter>x)?").first_match_in_string("\U0001f6001")
        self.assertEqual((match.text("digit"), match.span("digit"), match.range_with_name("digit")), ("1", (1, 2), NSRange(2, 1)))
        # a group that took no part, and names that there is no group of
        for name in ("letter", "other", ""):
            with self.subTest(name):
                self.assertEqual((match.text(name), match.span(name), match.range_with_name(name).location), (None, None, NSNotFound))

    def test_range_of_span(self):
        string = "\u00e9\U0001f600a"
        for start, end, want in ((0, 3, (0, 4)), (1, 2, (1, 2)), (2, 3, (3, 1)), (3, 3, (4, 0)), (0, 0, (0, 0))):
            self.assertEqual(range_of_span(string, start, end), NSRange(*want))
        for start, end in ((-1, 0), (0, 4), (4, 4), (2, 1)):
            with self.subTest((start, end)):
                self.assertRaises(ValueError, range_of_span, string, start, end)
        self.assertRaises(TypeError, range_of_span, b"a", 0, 1)
        self.assertRaises(TypeError, range_of_span, "a", 0.0, 1)

    def test_one_match_in_many_threads(self):
        match = NSRegularExpression("end").first_match_in_string("\U0001f600 " * 200 + "end")
        with concurrent.futures.ThreadPoolExecutor(16) as pool:
            self.assertEqual(set(pool.map(lambda _: match.text(), range(64))), {"end"})

    def test_replacing(self):
        re, string = NSRegularExpression(r"(\w+)@(\w+)"), "\U0001f600 ana@example, bo@test"
        replace = re.string_by_replacing_matches_in_string
        self.assertEqual(replace(string, template=r"$2 \$1 $1"), "\U0001f600 example $1 ana, test $1 bo")
        self.assertEqual(replace(string, 0, (0, 14), template="x"), "\U0001f600 x, bo@test")
        match = re.first_match_in_string(string)
        self.assertEqual(re.replacement_string_for_result(match, string, 0, "<$0|$2>"), "<ana@example|example>")
        self.assertEqual(re.replacement_string_for_result(match, "> " + string, 2, "$1"), "ana")
        # the template has to be there, and by its name
        self.assertRaises(TypeError, replace, string)
        self.assertRaises(TypeError, replace, string, 0, None, "x")
        self.assertRaises(TypeError, replace, string, template=None)
        self.assertRaises(TypeError, re.replacement_string_for_result, None, string, 0, "x")

    def test_escaping(self):
        string = "a.b*c$1\\d(\U0001f600)"
        pattern = NSRegularExpression.escaped_pattern_for_string(string)
        self.assertEqual(NSRegularExpression(pattern).range_of_first_match_in_string(string), NSRange(0, 13))
        template = NSRegularExpression.escaped_template_for_string(string)
        self.assertEqual(NSRegularExpression("x").string_by_replacing_matches_in_string("x", template=template), string)

    def test_options_of_a_pattern(self):
        for pattern, options, string, count in (
            ("a", NSRegularExpressionCaseInsensitive, "aA", 2),
            ("a # b", NSRegularExpressionAllowCommentsAndWhitespace, "a", 1),
            ("a.b", NSRegularExpressionIgnoreMetacharacters, "a.b axb", 1),
            ("a.b", NSRegularExpressionDotMatchesLineSeparators, "a\nb", 1),
            ("^a", NSRegularExpressionAnchorsMatchLines, "a\na", 2),
            ("a.b", NSRegularExpressionUseUnixLineSeparators, "a\rb", 1),
            (r"\b", NSRegularExpressionUseUnicodeWordBoundaries, "can't", 2),
        ):
            with self.subTest(pattern, options=options):
                re = NSRegularExpression(pattern, options)
                self.assertEqual((re.number_of_matches_in_string(string), re.options), (count, options))

    def test_errors(self):
        with self.assertRaises(FoundationError) as raised:
            NSRegularExpression("(")
        self.assertEqual(raised.exception.code, "regex-invalid")
        re = NSRegularExpression("a")
        self.assertRaises(FoundationError, NSRegularExpression, "a", 1 << 20)
        self.assertRaises(FoundationError, re.matches_in_string, "a", 1 << 20)
        for wrong in (lambda: NSRegularExpression(b"a"), lambda: re.matches_in_string(None), lambda: re.matches_in_string("a", "i"), lambda: re.matches_in_string("a", 0, (0.0, 1))):
            self.assertRaises(TypeError, wrong)

    def test_half_of_a_surrogate_pair(self):
        # An NSString can hold one, and so can these strings, unlike those of a predicate.
        self.assertEqual([m.span() for m in NSRegularExpression("\ud83d").matches_in_string("a\ud83db")], [(1, 2)])
        self.assertEqual(NSRegularExpression.escaped_pattern_for_string(".\udc00"), "\\.\udc00")
        self.assertEqual(NSRegularExpression("a").string_by_replacing_matches_in_string("\ud800a", template="\U0001f600"), "\ud800\U0001f600")
        self.assertIs(compare("\ud800", "\ud800"), NSOrderedSame)

    def test_a_pattern_that_takes_too_long(self):
        self.assertRaises(FoundationError, NSRegularExpression(r"(a+)\1+$").number_of_matches_in_string, "a" * 5000 + "!")

    def test_one_expression_in_many_threads(self):
        re = NSRegularExpression(r"\d+")
        with concurrent.futures.ThreadPoolExecutor(16) as pool:
            for texts in pool.map(lambda _: [m.text() for m in re.matches_in_string("1 22 333")], range(64)):
                self.assertEqual(texts, ["1", "22", "333"])


class CompareTests(unittest.TestCase):
    def test_compare(self):
        for a, b, options, within, want in (
            ("a", "b", 0, None, NSOrderedAscending),
            ("b", "a", 0, None, NSOrderedDescending),
            ("a", "A", NSCaseInsensitiveSearch, None, NSOrderedSame),
            ("file10", "file9", 0, None, NSOrderedAscending),
            ("file10", "file9", NSNumericSearch, None, NSOrderedDescending),
            ("e\u0301", "\u00e9", 0, None, NSOrderedSame),
            ("\u00e9", "e", NSDiacriticInsensitiveSearch, None, NSOrderedSame),
            ("\uff21", "A", NSWidthInsensitiveSearch, None, NSOrderedSame),
            ("\U0001f600 v2", "v2", 0, (3, 2), NSOrderedSame),
        ):
            with self.subTest((a, b, options)):
                self.assertIs(compare(a, b, options, within), want)
        self.assertRaises(FoundationError, compare, "a", "a", 0, (1, 1))
        self.assertRaises(FoundationError, compare, "a", "a", 1 << 20)


class OptionsAndEquality(unittest.TestCase):
    def test_expressions_are_equal_by_pattern_and_options(self):
        expression = NSRegularExpression("a+", NSRegularExpressionCaseInsensitive)
        same = NSRegularExpression("a+", 1)
        self.assertEqual(expression, same)
        self.assertEqual(hash(expression), hash(same))
        self.assertEqual(len({expression, same}), 1)
        self.assertNotEqual(expression, NSRegularExpression("a+"))
        self.assertNotEqual(expression, NSRegularExpression("b+", 1))
        self.assertNotEqual(expression, "a+")

    def test_options_that_are_no_nsuinteger_are_unknown(self):
        expression = NSRegularExpression("a")
        for options in (-1, 1 << 64):
            calls = [
                lambda: NSRegularExpression("a", options),
                lambda: compare("a", "b", options),
                lambda: expression.matches_in_string("a", options),
                lambda: expression.first_match_in_string("a", options),
                lambda: expression.range_of_first_match_in_string("a", options),
                lambda: expression.number_of_matches_in_string("a", options),
                lambda: expression.string_by_replacing_matches_in_string("a", options, template="b"),
            ]
            for call in calls:
                with self.assertRaises(FoundationError) as raised:
                    call()
                self.assertEqual(raised.exception.code, "options-unknown")


if __name__ == "__main__":
    unittest.main()
