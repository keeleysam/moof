"""What more than one part of the package needs from Apple's Foundation, such as NSRange, and the comparison of strings that compare:options: does. It behaves as on macOS 27.3, and positions are counted in UTF-16 code units, as NSString counts them."""

from __future__ import annotations

import json
from enum import IntEnum, IntFlag
from json.encoder import encode_basestring as _quote, encode_basestring_ascii as _quote_ascii
from typing import NamedTuple, Optional, Tuple, Union

from .. import _bridge
from ._codes import ErrorCode
from ._compiled import _code
from .errors import FoundationError

__all__ = [
    "FoundationError",
    "NSRange",
    "NSNotFound",
    "NSComparisonResult",
    "NSOrderedAscending",
    "NSOrderedSame",
    "NSOrderedDescending",
    "NSStringCompareOptions",
    "NSCaseInsensitiveSearch",
    "NSLiteralSearch",
    "NSBackwardsSearch",
    "NSAnchoredSearch",
    "NSNumericSearch",
    "NSDiacriticInsensitiveSearch",
    "NSWidthInsensitiveSearch",
    "NSForcedOrderingSearch",
    "NSRegularExpressionSearch",
    "compare",
    "range_of_span",
]

NSNotFound = 2**63 - 1


class NSRange(NamedTuple):
    """A part of a string: where it starts and how long it is, both in UTF-16 code units. Don't slice a str with one."""

    location: int
    length: int


Range = Union[NSRange, Tuple[int, int], None]


class NSComparisonResult(IntEnum):
    NSOrderedAscending = -1
    NSOrderedSame = 0
    NSOrderedDescending = 1


class NSStringCompareOptions(IntFlag):
    NSCaseInsensitiveSearch = 1
    NSLiteralSearch = 2
    # NSBackwardsSearch has no effect in compare, as on a Mac.
    NSBackwardsSearch = 4
    # NSAnchoredSearch has no effect in compare, as on a Mac.
    NSAnchoredSearch = 8
    NSNumericSearch = 64
    NSDiacriticInsensitiveSearch = 128
    NSWidthInsensitiveSearch = 256
    NSForcedOrderingSearch = 512
    # NSRegularExpressionSearch has no effect in compare, as on a Mac.
    NSRegularExpressionSearch = 1024


NSOrderedAscending = NSComparisonResult.NSOrderedAscending
NSOrderedSame = NSComparisonResult.NSOrderedSame
NSOrderedDescending = NSComparisonResult.NSOrderedDescending
NSCaseInsensitiveSearch = NSStringCompareOptions.NSCaseInsensitiveSearch
NSLiteralSearch = NSStringCompareOptions.NSLiteralSearch
NSBackwardsSearch = NSStringCompareOptions.NSBackwardsSearch
NSAnchoredSearch = NSStringCompareOptions.NSAnchoredSearch
NSNumericSearch = NSStringCompareOptions.NSNumericSearch
NSDiacriticInsensitiveSearch = NSStringCompareOptions.NSDiacriticInsensitiveSearch
NSWidthInsensitiveSearch = NSStringCompareOptions.NSWidthInsensitiveSearch
NSForcedOrderingSearch = NSStringCompareOptions.NSForcedOrderingSearch
NSRegularExpressionSearch = NSStringCompareOptions.NSRegularExpressionSearch


def _string(name: str, value: object) -> str:
    """The JSON text of a string of the caller's. It can hold half of a surrogate pair, which an NSString can too."""
    if not isinstance(value, str):
        raise TypeError("moof: %s must be a str, not %s" % (name, type(value).__name__))
    text = _quote(value)
    if text.isascii():
        return text
    try:
        text.encode("utf-8")
    except UnicodeEncodeError:
        return _quote_ascii(value)
    return text


def _integer(name: str, value: object) -> int:
    if not isinstance(value, int):
        raise TypeError("moof: %s must be an int, not %s" % (name, type(value).__name__))
    return value


def _options(value: object) -> int:
    """Options as an NSUInteger, so a negative int is the bits of its two's complement, and the library says which bits it doesn't know. An int that no NSUInteger has the bits of is sent as all of them."""
    options = _integer("options", value)
    return options & 0xFFFFFFFFFFFFFFFF if -(1 << 63) <= options < 1 << 64 else 0xFFFFFFFFFFFFFFFF


def _range(range: Range) -> str:
    """The member for a range, which there is none for where it is the whole string."""
    if range is None:
        return ""
    location, length = range
    return ',"range":[%d,%d]' % (_integer("range location", location), _integer("range length", length))


def _call(op: str, request: str) -> dict:
    response = json.loads(_bridge.call_json(op, request))
    error = response.get("error")
    if error is None:
        return response
    if error["code"] == ErrorCode.INTERNAL_ERROR:
        raise RuntimeError("moof: " + error["message"])
    raise FoundationError(_code(error["code"]), error["message"], error.get("phase"), error.get("values"))


def range_of_span(string: str, start: int, end: int) -> NSRange:
    """The NSRange of string[start:end], for a part of a string that was found in Python, such as with str.find, and is to be searched or compared. It is an extra, which Apple's doesn't have, and the other way round from NSTextCheckingResult.span().

    Raises ValueError for a start or end outside of the string, and for an end before the start.
    """
    if not isinstance(string, str):
        raise TypeError("moof: string must be a str, not %s" % type(string).__name__)
    if not 0 <= _integer("start", start) <= _integer("end", end) <= len(string):
        raise ValueError("moof: [%d:%d] isn't a part of a string of %d characters" % (start, end, len(string)))
    location = _units(string[:start])
    return NSRange(location, _units(string[start:end]))


def _units(string: str) -> int:
    """How many UTF-16 code units a str has."""
    return len(string) if string.isascii() else len(string) + sum(1 for c in string if c > "\uffff")


def compare(a: str, b: str, options: int = 0, range: Range = None) -> NSComparisonResult:
    """compare:options:, or compare:options:range: with a range, which is the part of a that is compared with all of b.

    Raises FoundationError for options that don't exist and for a range outside of a, where NSString raises an exception.
    """
    request = '{"a":%s,"b":%s,"options":%d%s}' % (_string("a", a), _string("b", b), _options(options), _range(range))
    return NSComparisonResult(_call("string_compare", request)["result"])
