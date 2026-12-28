"""NSRegularExpression, as it behaves on macOS 27.3. The patterns and templates are those of ICU. Positions in an NSRange are counted in UTF-16 code units, and a result's text() and span(), which Apple doesn't have, are for a str."""

from __future__ import annotations

import re
from bisect import bisect_left
from enum import IntFlag
from typing import List, Optional, Tuple, Union

from ._foundation import NSNotFound, NSRange, Range, _call, _integer, _options, _range, _string

__all__ = [
    "NSRegularExpression",
    "NSTextCheckingResult",
    "NSRegularExpressionOptions",
    "NSRegularExpressionCaseInsensitive",
    "NSRegularExpressionAllowCommentsAndWhitespace",
    "NSRegularExpressionIgnoreMetacharacters",
    "NSRegularExpressionDotMatchesLineSeparators",
    "NSRegularExpressionAnchorsMatchLines",
    "NSRegularExpressionUseUnixLineSeparators",
    "NSRegularExpressionUseUnicodeWordBoundaries",
    "NSMatchingOptions",
    "NSMatchingAnchored",
    "NSMatchingWithTransparentBounds",
    "NSMatchingWithoutAnchoringBounds",
]


class NSRegularExpressionOptions(IntFlag):
    NSRegularExpressionCaseInsensitive = 1
    NSRegularExpressionAllowCommentsAndWhitespace = 2
    NSRegularExpressionIgnoreMetacharacters = 4
    NSRegularExpressionDotMatchesLineSeparators = 8
    NSRegularExpressionAnchorsMatchLines = 16
    NSRegularExpressionUseUnixLineSeparators = 32
    NSRegularExpressionUseUnicodeWordBoundaries = 64


class NSMatchingOptions(IntFlag):
    """The two that are about reporting progress to a block aren't here."""

    NSMatchingAnchored = 4
    NSMatchingWithTransparentBounds = 8
    NSMatchingWithoutAnchoringBounds = 16


NSRegularExpressionCaseInsensitive = NSRegularExpressionOptions.NSRegularExpressionCaseInsensitive
NSRegularExpressionAllowCommentsAndWhitespace = NSRegularExpressionOptions.NSRegularExpressionAllowCommentsAndWhitespace
NSRegularExpressionIgnoreMetacharacters = NSRegularExpressionOptions.NSRegularExpressionIgnoreMetacharacters
NSRegularExpressionDotMatchesLineSeparators = NSRegularExpressionOptions.NSRegularExpressionDotMatchesLineSeparators
NSRegularExpressionAnchorsMatchLines = NSRegularExpressionOptions.NSRegularExpressionAnchorsMatchLines
NSRegularExpressionUseUnixLineSeparators = NSRegularExpressionOptions.NSRegularExpressionUseUnixLineSeparators
NSRegularExpressionUseUnicodeWordBoundaries = NSRegularExpressionOptions.NSRegularExpressionUseUnicodeWordBoundaries
NSMatchingAnchored = NSMatchingOptions.NSMatchingAnchored
NSMatchingWithTransparentBounds = NSMatchingOptions.NSMatchingWithTransparentBounds
NSMatchingWithoutAnchoringBounds = NSMatchingOptions.NSMatchingWithoutAnchoringBounds

# The characters which are two UTF-16 units and one of a str.
_PAIRS = re.compile("[\U00010000-\U0010ffff]")


class _Positions:
    """Turns positions in UTF-16 units into positions in a str. It goes through the string once, when it is first asked, and the results of one call share one."""

    __slots__ = ("string", "pairs", "passes")

    def __init__(self, string: str) -> None:
        self.string = string
        self.pairs: Optional[List[int]] = None
        self.passes = 0

    def index(self, unit: int) -> Optional[int]:
        """The index of the character that starts at a unit, and None inside of a surrogate pair."""
        pairs = self.pairs
        if pairs is None:
            self.passes += 1
            # the unit that each pair starts at
            self.pairs = pairs = [] if self.string.isascii() else [m.start() + i for i, m in enumerate(_PAIRS.finditer(self.string))]
        before = bisect_left(pairs, unit)
        if before and pairs[before - 1] + 1 == unit:
            return None
        return unit - before


class NSTextCheckingResult:
    """One match of a regular expression."""

    __slots__ = ("_ranges", "_names", "_positions")

    def __init__(self) -> None:
        raise TypeError("moof: an NSTextCheckingResult comes from an NSRegularExpression")

    @classmethod
    def _new(cls, ranges: List[int], names: dict, positions: _Positions) -> NSTextCheckingResult:
        self = object.__new__(cls)
        self._ranges, self._names, self._positions = ranges, names, positions
        return self

    @property
    def range(self) -> NSRange:
        """range, that of the whole match."""
        return self.range_at_index(0)

    @property
    def number_of_ranges(self) -> int:
        """numberOfRanges: one for the whole match and one for each group."""
        return len(self._ranges) // 2

    def range_at_index(self, index: int) -> NSRange:
        """rangeAtIndex:, the range of a group, and of the whole match for 0. The location is NSNotFound for a group that took no part. Raises IndexError for an index that there is no range for."""
        if not 0 <= index < self.number_of_ranges:
            raise IndexError("moof: range_at_index(%d) of a result with %d ranges" % (index, self.number_of_ranges))
        location = self._ranges[2 * index]
        return NSRange(location if location >= 0 else NSNotFound, self._ranges[2 * index + 1])

    def range_with_name(self, name: str) -> NSRange:
        """rangeWithName:, the range of the group with that name. The location is NSNotFound if there is no such group, or if it took no part."""
        index = self._names.get(name)
        return NSRange(NSNotFound, 0) if index is None else self.range_at_index(index)

    def span(self, group: Union[int, str] = 0) -> Optional[Tuple[int, int]]:
        """Where a group is in the string that was matched, so that string[start:end] is its text. The group is its number or its name. It is an extra, which Apple's doesn't have.

        None for a group that took no part, for an index or a name that there is no group for, and for a range that starts or ends in the middle of a character, which a range that was given to the match can lead to.
        """
        if isinstance(group, str):
            index = self._names.get(group)
            if index is None:
                return None
            group = index
        if not 0 <= group < self.number_of_ranges:
            return None
        location, length = self._ranges[2 * group], self._ranges[2 * group + 1]
        if location < 0:
            return None
        start, end = self._positions.index(location), self._positions.index(location + length)
        return None if start is None or end is None else (start, end)

    def text(self, group: Union[int, str] = 0) -> Optional[str]:
        """The text of a group in the string that was matched, and None where span() is. It is an extra, which Apple's doesn't have."""
        span = self.span(group)
        return None if span is None else self._positions.string[span[0] : span[1]]

    def __repr__(self) -> str:
        return "<NSTextCheckingResult %s>" % ", ".join(str(tuple(self.range_at_index(i))) for i in range(self.number_of_ranges))


class NSRegularExpression:
    """A pattern that has been checked. It never changes, and can be shared between threads.

    A method takes the whole string, or the part of it that a range names. Apple's methods raise an exception for a range outside of the string, and here that is a FoundationError.
    """

    __slots__ = ("_pattern", "_options", "_groups", "_names", "_head")

    def __init__(self, pattern: str, options: int = 0) -> None:
        """initWithPattern:options:error:. A pattern that isn't a regular expression raises FoundationError with the code regex-invalid."""
        head = '{"pattern":%s,"options":%d' % (_string("pattern", pattern), _options(options))
        info = _call("regex_info", head + "}")
        self._pattern, self._options = pattern, NSRegularExpressionOptions(options)
        self._groups, self._names, self._head = info["groups"], info["names"], head

    @classmethod
    def regular_expression_with_pattern(cls, pattern: str, options: int = 0) -> NSRegularExpression:
        """regularExpressionWithPattern:options:error:."""
        return cls(pattern, options)

    @staticmethod
    def escaped_pattern_for_string(string: str) -> str:
        """escapedPatternForString:, a pattern that matches the string itself."""
        return _call("regex_escape", '{"string":%s}' % _string("string", string))["string"]

    @staticmethod
    def escaped_template_for_string(string: str) -> str:
        """escapedTemplateForString:, a template that puts in the string itself."""
        return _call("regex_escape", '{"string":%s,"template":true}' % _string("string", string))["string"]

    @property
    def pattern(self) -> str:
        return self._pattern

    @property
    def options(self) -> NSRegularExpressionOptions:
        return self._options

    @property
    def number_of_capture_groups(self) -> int:
        """numberOfCaptureGroups."""
        return self._groups

    def _request(self, string: str, options: int, range: Range) -> str:
        return '%s,"string":%s,"matchingOptions":%d%s' % (self._head, _string("string", string), _options(options), _range(range))

    def _matches(self, string: str, options: int, range: Range, more: str) -> List[NSTextCheckingResult]:
        matches = _call("regex_matches", self._request(string, options, range) + more + "}")["matches"]
        positions = _Positions(string)
        return [NSTextCheckingResult._new(ranges, self._names, positions) for ranges in matches]

    def matches_in_string(self, string: str, options: int = 0, range: Range = None) -> List[NSTextCheckingResult]:
        """matchesInString:options:range:, every match from the first to the last."""
        return self._matches(string, options, range, "")

    def first_match_in_string(self, string: str, options: int = 0, range: Range = None) -> Optional[NSTextCheckingResult]:
        """firstMatchInString:options:range:. None if nothing matches."""
        matches = self._matches(string, options, range, ',"limit":1')
        return matches[0] if matches else None

    def range_of_first_match_in_string(self, string: str, options: int = 0, range: Range = None) -> NSRange:
        """rangeOfFirstMatchInString:options:range:. The location is NSNotFound if nothing matches."""
        match = self.first_match_in_string(string, options, range)
        return NSRange(NSNotFound, 0) if match is None else match.range

    def number_of_matches_in_string(self, string: str, options: int = 0, range: Range = None) -> int:
        """numberOfMatchesInString:options:range:."""
        return _call("regex_count", self._request(string, options, range) + "}")["count"]

    def string_by_replacing_matches_in_string(self, string: str, options: int = 0, range: Range = None, *, template: str) -> str:
        """stringByReplacingMatchesInString:options:range:withTemplate:, the string with every match replaced by the template. In a template $1 is the text of the first group, and \\ takes the next character as it is."""
        request = '%s,"template":%s}' % (self._request(string, options, range), _string("template", template))
        return _call("regex_replace", request)["string"]

    def replacement_string_for_result(self, result: NSTextCheckingResult, string: str, offset: int, template: str) -> str:
        """replacementStringForResult:inString:offset:template:, the template filled in for one match. The offset is added to the positions of the result, for a string that has changed before the match since it was matched."""
        if not isinstance(result, NSTextCheckingResult):
            raise TypeError("moof: result must be an NSTextCheckingResult, not %s" % type(result).__name__)
        match = ",".join(map(str, result._ranges))
        request = '%s,"string":%s,"match":[%s],"offset":%d,"template":%s}' % (self._head, _string("string", string), match, _integer("offset", offset), _string("template", template))
        return _call("regex_replacement", request)["string"]

    def __eq__(self, other: object) -> bool:
        """As isEqual:, whether the other has the same pattern and options."""
        if not isinstance(other, NSRegularExpression):
            return NotImplemented
        return (self._pattern, self._options) == (other._pattern, other._options)

    def __hash__(self) -> int:
        return hash((self._pattern, int(self._options)))

    def __repr__(self) -> str:
        return "NSRegularExpression(%r, %d)" % (self._pattern, self._options)
