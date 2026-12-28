"""NSPredicate format strings, NSRegularExpression and compare:options:, by a library written in Rust.

The native module takes and returns the JSON text of spec/foundation/wire.md. This file builds requests from Python values and reads the responses into frozen dataclasses. It has no dependencies beyond the standard library.
"""

import base64
import collections.abc
import datetime as _dt
import json
import math
import re
import time
from dataclasses import dataclass
from decimal import Decimal
from functools import lru_cache
from itertools import chain, repeat
from json.encoder import encode_basestring as _quote
from typing import Any, Iterable, Iterator, Mapping, Optional, Sequence

from .. import _bridge, _native
from ._codes import ErrorCode
from ._set import NSSet
from .errors import PredicateEvaluationError, PredicateParseError, PredicateError

__all__ = [
    "ErrorCode",
    "PredicateErrorInfo",
    "PredicateResult",
    "PredicateEvaluationError",
    "KeyPath",
    "NSComparisonPredicate",
    "NSCompoundPredicate",
    "NSExpression",
    "NSPredicate",
    "NSSet",
    "PredicateParseError",
    "PredicateParseResult",
    "PredicateError",
    "PredicateWarning",
    "Release",
    "evaluate_predicate",
    "parse_predicate",
    "releases",
]

# Deepest nesting of lists, sets and dictionaries accepted when encoding, so a self-referencing value is a clean error and never a RecursionError.
_MAX_DEPTH = 1000
# The most keys a dictionary may have, and the most characters they may have in all, for the text of its keys to be kept.
_KEPT_KEYS = 64
_KEPT_CHARS = 4096
_I64_MIN = -(2**63)
_I64_MAX = 2**63 - 1


class KeyPath(str):
    """Marks an argument as the key path of a `%K` placeholder rather than a value."""

    __slots__ = ()

    def __repr__(self) -> str:
        return "%s(%s)" % (type(self).__name__, str.__repr__(self))


class _ExactDate(_dt.datetime):
    """A date of a canonical format that is finer than a datetime holds: cut to microseconds, it keeps the library's text, to be written back as it came.

    A datetime made from it, as by arithmetic or replace(), is another date and has no text.
    """

    __slots__ = ("_text",)

    def __repr__(self) -> str:
        return repr(_dt.datetime.combine(self.date(), self.timetz()))

    def __reduce_ex__(self, protocol: Any) -> Any:
        # A datetime is otherwise rebuilt from its own fields alone.
        text = getattr(self, "_text", None)
        return super().__reduce_ex__(protocol) if text is None else (_wire_date, (text,))


_RFC3339 = re.compile(r"(\d{4})-(\d\d)-(\d\d)[Tt](\d\d):(\d\d):(\d\d)(?:\.(\d{1,9}))?(?:[Zz]|([+-])(\d\d):(\d\d))", re.ASCII)


def _normal_date(text: str) -> str:
    """A date as the library writes it: in UTC, with a Z, and without zeros at the end of the fraction (spec/foundation/wire.md, 'Values'). Text that isn't a date comes back as it is."""
    match = _RFC3339.fullmatch(text)
    if match is None:
        return text
    year, month, day, hour, minute, second = map(int, match.groups()[:6])
    fraction, sign, hours, minutes = match.groups()[6:]
    offset = 0 if sign is None else (int(hours) * 3600 + int(minutes) * 60) * (-1 if sign == "-" else 1)
    if not (1 <= month <= 12 and 1 <= day <= 31 and hour <= 23 and minute <= 59 and second <= 60):
        return text
    # a datetime has no year 0, so this counts 400 years off, after which the calendar is the same again
    shift = 400 if year < 5000 else -400
    u = _dt.datetime(year + shift, month, 1) + _dt.timedelta(days=day - 1, hours=hour, minutes=minute, seconds=second - offset)
    if not 0 <= u.year - shift <= 9999:
        return text
    out = "%04d-%02d-%02dT%02d:%02d:%02d" % (u.year - shift, u.month, u.day, u.hour, u.minute, u.second)
    fraction = (fraction or "").rstrip("0")
    return out + ("." + fraction if fraction else "") + "Z"


# Stored pickles refer to _wire_date by name (_ExactDate.__reduce_ex__), so it keeps its name and argument.
def _wire_date(text: str) -> _dt.datetime:
    """The datetime of a date of the wire format, such as 2001-01-01T00:00:00.5Z. One that is finer than a datetime holds keeps its text."""
    whole, _, fraction = _normal_date(text)[:-1].partition(".")
    parsed = _dt.datetime.strptime(whole, "%Y-%m-%dT%H:%M:%S")
    kind = _ExactDate if fraction[6:].strip("0") else _dt.datetime
    date = kind(*parsed.timetuple()[:6], int(fraction[:6].ljust(6, "0")), tzinfo=_dt.timezone.utc)
    if kind is _ExactDate:
        date._text = text
    return date


@dataclass(frozen=True)
class PredicateErrorInfo:
    """An error the library reports for a predicate, as opposed to a failure of the call itself."""

    code: str
    message: str
    phase: Optional[str] = None
    position: Optional[int] = None


@dataclass(frozen=True)
class PredicateWarning:
    """A note about how a predicate was evaluated."""

    code: str
    message: str


@dataclass(frozen=True)
class PredicateParseResult:
    ok: bool
    error: Optional[PredicateErrorInfo] = None
    # those that a predicate compiled from the format has, such as bare-word
    warnings: tuple[PredicateWarning, ...] = ()


@dataclass(frozen=True)
class PredicateResult:
    """The outcome of evaluate_predicate(). `result` is None when `error` is set."""

    result: Optional[bool]
    error: Optional[PredicateErrorInfo]
    warnings: tuple[PredicateWarning, ...]
    release: Optional[str]


@dataclass(frozen=True)
class Release:
    """One recorded macOS release."""

    name: str
    macos: str
    build: str
    channel: str
    sdk: str
    deployment_target: str
    arch: str
    default: bool


def _text(s: str) -> str:
    text = _quote(s)
    if text.isascii():
        return text
    try:
        s.encode("utf-8")
    except UnicodeEncodeError:
        raise ValueError("moof: string is not valid UTF-8 (it holds a lone surrogate)") from None
    # Go's encoding/json also escapes these two, so the requests match the other bindings byte for byte.
    return text.replace("\u2028", "\\u2028").replace("\u2029", "\\u2029")


def _real_text(x: float) -> str:
    """The text Go's encoding/json writes for a float64: fixed point for 1e-6 <= |x| < 1e21, otherwise exponent form with no padding on the exponent (e-7, e+21)."""
    text = float.__repr__(x)
    if text.endswith(".0"):
        return text[:-2]
    # Without an exponent Python writes the same digits. Only inf and nan have an n.
    if "e" not in text and "n" not in text:
        return text
    if math.isnan(x):
        return "NaN"
    if math.isinf(x):
        return "+Inf" if x > 0 else "-Inf"
    sign = "-" if math.copysign(1.0, x) < 0 else ""
    # text rather than repr(x), which a subclass such as numpy's float64 writes its own way. The sign is left out of the digits.
    _, digit_tuple, exp = Decimal(text).as_tuple()
    digits = "".join(map(str, digit_tuple)).rstrip("0")
    exp += len(digit_tuple) - len(digits)
    # The value is 0.<digits> * 10**point.
    point = len(digits) + exp
    if abs(x) < 1e-6 or abs(x) >= 1e21:
        mantissa = digits[0] + ("." + digits[1:] if len(digits) > 1 else "")
        e = point - 1
        return "%s%se%s%d" % (sign, mantissa, "-" if e < 0 else "+", abs(e))
    if point <= 0:
        return sign + "0." + "0" * -point + digits
    if point >= len(digits):
        return sign + digits + "0" * (point - len(digits))
    return sign + digits[:point] + "." + digits[point:]


def _date_text(d: _dt.datetime) -> str:
    if type(d) is _ExactDate:
        text = getattr(d, "_text", None)
        if text is not None:
            return text
    if d.tzinfo is None or d.utcoffset() is None:
        raise TypeError("moof: datetime must be timezone-aware")
    try:
        u = d.astimezone(_dt.timezone.utc)
    except OverflowError:
        raise ValueError("moof: date is outside years 0000-9999") from None
    if not 0 <= u.year <= 9999:
        raise ValueError("moof: date is outside years 0000-9999")
    text = "%04d-%02d-%02dT%02d:%02d:%02d" % (u.year, u.month, u.day, u.hour, u.minute, u.second)
    if u.microsecond:
        text += ("." + "%06d" % u.microsecond).rstrip("0")
    return text + "Z"


def _scalar(v: Any) -> Optional[str]:
    """The encoding of a value that is not a list, a set or a dictionary, or None for one that is."""
    if isinstance(v, str):
        # A KeyPath is a str, but it names a key and isn't the text of one.
        if isinstance(v, KeyPath):
            raise TypeError("moof: cannot encode a value of type %s" % type(v).__name__)
        return _text(v)
    if v is None:
        return "null"
    if v is True:
        return "true"
    if v is False:
        return "false"
    if isinstance(v, int):
        if not _I64_MIN <= v <= _I64_MAX:
            raise OverflowError("moof: integer %d is outside the signed 64-bit range" % v)
        return str(int(v))
    if isinstance(v, float):
        return '{"real":"' + _real_text(v) + '"}'
    if isinstance(v, (dict, list, tuple, set, frozenset, NSSet)):
        return None
    if isinstance(v, _dt.datetime):
        return '{"date":"' + _date_text(v) + '"}'
    if isinstance(v, (bytes, bytearray)):
        return '{"data":"' + base64.b64encode(bytes(v)).decode("ascii") + '"}'
    # any other set, such as the keys of a dictionary, asked last because it takes longer to ask
    if isinstance(v, collections.abc.Set):
        return None
    raise TypeError("moof: cannot encode a value of type %s" % type(v).__name__)


@lru_cache(maxsize=256)
def _members(keys: tuple[str, ...]) -> tuple[list[str], list[str]]:
    """The keys of a dictionary in the order they are written, and the text before the value of each. Objects that are evaluated one after another mostly have the same keys, so this is kept."""
    for k in keys:
        if not isinstance(k, str):
            raise TypeError("moof: dictionary keys must be str, not %s" % type(k).__name__)
    _check_utf8_keys(keys)
    # Keys sort by their code points, which is the order of their UTF-8 bytes, as in the other bindings.
    ordered = sorted(keys)
    return ordered, [("," if i else "") + _text(k) + ":" for i, k in enumerate(ordered)]


def _items(v: Any) -> tuple[str, Iterator[tuple[str, Any]], str]:
    """The text that opens a list, a set or a dictionary, its items with the text before each, and the text that closes it."""
    if not isinstance(v, dict):
        opening, closing = ("[", "]") if isinstance(v, (list, tuple)) else ('{"set":[', "]}")
        return opening, zip(chain(("",), repeat(",")), v), closing
    names = tuple(v)
    try:
        kept = len(names) <= _KEPT_KEYS and len("".join(names)) <= _KEPT_CHARS
    except TypeError:
        # a key that isn't a str, which _members names
        kept = False
    keys, before = _members(names) if kept else _members.__wrapped__(names)
    # The wrapper means a key named like a tag is just a key.
    return '{"dictionary":{', zip(before, [v[k] for k in keys]), "}}"


def _encode_value(value: Any) -> str:
    """Writes `value` as spec/foundation/wire.md's JSON encoding of a value. Integers are bare numbers, and everything else that needs a tag is tagged."""
    text = _scalar(value)
    if text is not None:
        return text
    opening, items, closing = _items(value)
    out = [opening]
    # The lists, sets and dictionaries around the present one, each with the items it has left, so deep input never recurses.
    around = []
    while True:
        for before, item in items:
            kind = type(item)
            if kind is str:
                text = _text(item)
            elif kind is int and _I64_MIN <= item <= _I64_MAX:
                text = str(item)
            else:
                text = _scalar(item)
            if text is None:
                around.append((items, closing))
                opening, items, closing = _items(item)
                if len(around) == _MAX_DEPTH and item:
                    raise ValueError("moof: value is nested more than %d levels deep" % _MAX_DEPTH)
                out.append(before + opening)
                break
            out.append(before + text)
        else:
            out.append(closing)
            if not around:
                return "".join(out)
            items, closing = around.pop()


def _encode_placed(value: Any, name: str, always: bool = True) -> str:
    """_encode_value, with an error that says where in the value the trouble is, after the name of the value. Without `always` the name is only there for something inside of the value."""
    try:
        return _encode_value(value)
    except (TypeError, ValueError, OverflowError) as e:
        # The value's own code can raise too, and that goes on as it is.
        message = str(e)
        if type(e) not in (TypeError, ValueError, OverflowError) or not message.startswith("moof: "):
            raise
        # No path says more of one that is too deep, or holds itself, and looking for it would take long.
        path = "" if " nested more than " in message else _path_to_bad(value)
        if not path and not always:
            raise
        raise type(e)("moof: %s%s: %s" % (name, path, message[len("moof: ") :])) from e


# How much of a path an error shows, as in Go: a value that holds itself has no end of steps, and a key can be of any length.
_MAX_STEPS = 7
_MAX_TEXT = 200


def _cut(s: str) -> str:
    """s, or its beginning if it is longer than _MAX_TEXT bytes."""
    data = s.encode("utf-8", "surrogatepass")
    return s if len(data) <= _MAX_TEXT else data[:_MAX_TEXT].decode("utf-8", "ignore") + "..."


def _path_to_bad(value: Any) -> str:
    """The keys and indexes that lead to the first value that can't be encoded, such as ["a"][0]. It is only worked out once encoding has failed."""
    path: list[str] = []
    for _ in range(_MAX_STEPS):
        if isinstance(value, dict) and all(isinstance(k, str) for k in value):
            items: Any = sorted(value.items())
        elif isinstance(value, (list, tuple)):
            items = enumerate(value)
        else:
            return "".join(path)
        for key, item in items:
            try:
                _encode_value(item)
            except (TypeError, ValueError, OverflowError):
                path.append("[%s]" % json.dumps(_cut(key) if isinstance(key, str) else key, ensure_ascii=False))
                value = item
                break
        else:
            return "".join(path)
    # what is left of the path isn't shown, if there is any
    more = isinstance(value, (dict, list, tuple))
    return "".join(path) + ("..." if more else "")


def _check_utf8_keys(d: Iterable[str]) -> None:
    for k in d:
        try:
            k.encode("utf-8")
        except UnicodeEncodeError:
            raise ValueError("moof: dictionary key is not valid UTF-8 (it holds a lone surrogate)") from None


def _encode_arguments(arguments: Sequence[Any]) -> str:
    # a set has no order to fill the placeholders in
    if isinstance(arguments, (str, bytes, bytearray, collections.abc.Set)):
        raise TypeError("moof: arguments must be a list or tuple, not %s" % type(arguments).__name__)
    parts = []
    for i, a in enumerate(arguments):
        if isinstance(a, KeyPath):
            parts.append('{"keypath":' + _text(str(a)) + "}")
        else:
            parts.append('{"value":' + _encode_placed(a, "arguments[%d]" % i) + "}")
    return "[" + ",".join(parts) + "]"


def _encode_variables(variables: Mapping[str, Any]) -> str:
    for k in variables:
        if not isinstance(k, str):
            raise TypeError("moof: variable names must be str, not %s" % type(k).__name__)
    _check_utf8_keys(variables)
    items = ",".join(_text(k) + ":" + _encode_placed(variables[k], "variables[%s]" % json.dumps(_cut(k), ensure_ascii=False)) for k in sorted(variables, key=lambda k: k.encode("utf-8")))
    return "{" + items + "}"


# The last second that _clock read, and its text.
_second = (0, "")


def _clock() -> str:
    """The text of the current time in a request. Only its fraction is written anew for each of the calls of one second."""
    global _second
    seconds, nanoseconds = divmod(time.time_ns(), 10**9)
    kept = _second
    if kept[0] != seconds:
        kept = _second = (seconds, '"%04d-%02d-%02dT%02d:%02d:%02d.' % time.gmtime(seconds)[:6])
    return kept[1] + '%09dZ"' % nanoseconds


def _encode_now(now: Any) -> str:
    """The text of `now` in a request; None is the current time."""
    if now is None:
        return _clock()
    if isinstance(now, str):
        return _text(now)
    if isinstance(now, _dt.datetime):
        return '"' + _date_text(now) + '"'
    raise TypeError("moof: now must be a datetime or an RFC 3339 str, not %s" % type(now).__name__)


def _random_member(seed: Any, before: int = 0) -> str:
    """The member with the seed of random numbers, or nothing for one from the system. In a batch it is that of the item with so many before it."""
    if seed is None:
        return ""
    if isinstance(seed, bool) or not isinstance(seed, int):
        raise TypeError("moof: random must be an int, not %s" % type(seed).__name__)
    if not 0 <= seed < 1 << 64:
        raise ValueError("moof: random must be from 0 to 2**64 - 1")
    return ',"random":"%d"' % ((seed + before) % (1 << 64))


def _build_request(format, object, variables, arguments, release, now, evaluate, random=None) -> str:
    if not isinstance(format, str):
        raise TypeError("moof: format must be str, not %s" % type(format).__name__)
    parts = ['"format":' + _text(format)]
    if arguments is not None:
        parts.append('"arguments":' + _encode_arguments(arguments))
    if evaluate:
        if object is not None:
            parts.append('"object":' + _encode_placed(object, "object", False))
        if variables is not None:
            parts.append('"variables":' + _encode_variables(variables))
        # An empty release is the default, as in the other bindings; the raw JSON function still rejects "".
        if release is not None and release != "":
            parts.append('"release":' + _text(release))
        # The library has a clock too, but passing now keeps the request complete and the same across bindings.
        parts.append('"now":' + _encode_now(now) + _random_member(random))
    return "{" + ",".join(parts) + "}"


# A response is JSON text and nothing else, so what json.loads does around this isn't needed.
_decode = json.JSONDecoder().raw_decode


def _error(raw: Optional[Mapping[str, Any]]) -> Optional[PredicateErrorInfo]:
    if raw is None:
        return None
    return PredicateErrorInfo(raw["code"], raw["message"], raw.get("phase"), raw.get("position"))


def _warnings(response: Mapping[str, Any]) -> tuple[PredicateWarning, ...]:
    warnings = response.get("warnings")
    return tuple(PredicateWarning(w["code"], w["message"]) for w in warnings) if warnings else ()


def _evaluation(response: Mapping[str, Any]) -> PredicateResult:
    return PredicateResult(response.get("result"), _error(response.get("error")), _warnings(response), response.get("release"))


def parse_predicate(format: str, arguments: Optional[Sequence[Any]] = None) -> PredicateParseResult:
    """Checks that a format parses, with `arguments` for its placeholders (wrap a `%K` argument in KeyPath)."""
    resp, _ = _decode(_bridge.parse_json(_build_request(format, None, None, arguments, None, None, False)))
    error = _error(resp.get("error"))
    return PredicateParseResult(error is None, error, _warnings(resp))


def evaluate_predicate(
    format: str,
    object: Any = None,
    variables: Optional[Mapping[str, Any]] = None,
    arguments: Optional[Sequence[Any]] = None,
    release: Optional[str] = None,
    now: Any = None,
    random: Optional[int] = None,
) -> PredicateResult:
    """Parses and evaluates a predicate against `object`. A wrong predicate comes back as `PredicateResult.error`, not as an exception.

    `release` names the macOS release to behave as (name, build or version), and None or "" means the default. `now` is what `now()` returns, a timezone-aware datetime or an RFC 3339 string, and defaults to the current UTC time. `random` is the seed of `random()` and `randomn:`, an int from 0 to 2**64 - 1 with which they give the same numbers each time, and defaults to a new one.
    """
    resp, _ = _decode(_bridge.evaluate_json(_build_request(format, object, variables, arguments, release, now, True, random)))
    return _evaluation(resp)


def releases() -> list[Release]:
    """The recorded macOS releases, oldest first."""
    return [Release(**r) for r in json.loads(_native.releases_json())]


# Last, because it builds on the names above.
from ._compiled import NSPredicate  # noqa: E402
from ._nodes import NSComparisonPredicate, NSCompoundPredicate, NSExpression  # noqa: E402
from . import _foundation, _regex, _view  # noqa: E402
from ._foundation import *  # noqa: E402, F403
from ._regex import *  # noqa: E402, F403
from ._view import *  # noqa: E402, F403

__all__ += _view.__all__ + _foundation.__all__ + _regex.__all__
