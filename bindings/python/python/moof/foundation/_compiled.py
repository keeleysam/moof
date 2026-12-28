"""Compiled predicates: the NSPredicate class, over the calls of spec/foundation/wire.md, "Calls on compiled predicates"."""

from __future__ import annotations

import base64
import datetime as _dt
import json
from typing import Any, Iterable, Mapping, NoReturn, Optional, TypeVar, Union

from . import (
    ErrorCode,
    PredicateResult,
    KeyPath,
    PredicateWarning,
    _bridge,
    _decode,
    _encode_arguments,
    _encode_now,
    _encode_placed,
    NSSet,
    _encode_variables,
    _evaluation,
    _random_member,
    _text,
    _warnings,
    _wire_date,
)
from .errors import PredicateEvaluationError, PredicateParseError, PredicateError

__all__ = ["NSPredicate"]

_P = TypeVar("_P", bound="NSPredicate")

# The class of each kind of predicate. _nodes.py adds the two that have parts.
CLASSES: dict[str, type[NSPredicate]] = {}

# A batch goes to the library in chunks that end at this many bytes of request or this many items.
_CHUNK_BYTES = 1 << 20
_CHUNK_ITEMS = 4096
# The library never remembers a longer encoding, so it is sent as it is rather than asked for by id first.
_REMEMBERED_BYTES = 1 << 20

Now = Union[_dt.datetime, str, None]
Variables = Optional[Mapping[str, Any]]


def _code(code: str) -> Union[ErrorCode, str]:
    try:
        return ErrorCode(code)
    except ValueError:
        return code


def _raise(response: Mapping[str, Any]) -> NoReturn:
    """Raises the exception for a response that has an error."""
    error = response["error"]
    kind = PredicateEvaluationError if error.get("phase") == "evaluate" else PredicateParseError
    raise kind(_code(error["code"]), error["message"], error.get("phase"), error.get("position"), _warnings(response), error.get("values"))


def _call(op: str, request: str) -> dict:
    """One call of the library. A failure of the library itself is a RuntimeError; inside a batch it is left as that item's result."""
    response, _ = _decode(_bridge.call_json(op, request))
    error = response.get("error")
    if error is not None and error["code"] == ErrorCode.INTERNAL_ERROR:
        raise RuntimeError("moof: " + error["message"])
    return response


def _made(op: str, request: str) -> dict:
    """The response of a call that answers with a predicate."""
    response = _call(op, request)
    if "error" in response:
        _raise(response)
    return response


def _missed(response: Mapping[str, Any]) -> bool:
    error = response.get("error")
    return error is not None and error["code"] == ErrorCode.COMPILED_NOT_CACHED


def _request(compiled: str, rest: str, remember: bool = False) -> str:
    return '{"compiled":' + compiled + rest + (',"remember":true}' if remember else "}")


def _inputs(variables: Variables, now: Now) -> str:
    """The members a call takes after its predicate and object. The clock is read here, once for all the requests of one call."""
    text = "" if variables is None else ',"variables":' + _encode_variables(variables)
    return text + ',"now":' + _encode_now(now)


def _chunks(items: Iterable[str]) -> Iterable[str]:
    """Joins encoded items into the contents of JSON arrays, reading no further than the chunk being filled. An item too large for a chunk goes alone.

    Only the items count toward a chunk's size, not what every chunk repeats, or a large object or variable would leave room for one item at a time.
    """
    chunk: list[str] = []
    size = 0
    for item in items:
        length = len(item.encode("utf-8")) + 1
        if chunk and size + length > _CHUNK_BYTES:
            yield ",".join(chunk)
            chunk, size = [], 0
        chunk.append(item)
        size += length
        if len(chunk) == _CHUNK_ITEMS or size >= _CHUNK_BYTES:
            yield ",".join(chunk)
            chunk, size = [], 0
    if chunk:
        yield ",".join(chunk)


def _or_empty(chunks: Iterable[str]) -> Iterable[str]:
    """The chunks of a batch, or one without items where it has none, so that the library still reads what the items would share."""
    empty = True
    for chunk in chunks:
        empty = False
        yield chunk
    if empty:
        yield ""


def _results(op: str, request: str) -> list:
    response = _call(op, request)
    if "results" not in response:
        _raise(response)
    return response["results"]


def _encode_objects(objects: Iterable[Any]) -> Iterable[str]:
    for i, object in enumerate(objects):
        try:
            yield _encode_placed(object, "object %d" % i)
        except (TypeError, ValueError, OverflowError) as e:
            # The object's own code can raise a subclass, which may not be built from a message and which `except` may name, so it goes on as evaluate_with_object() would raise it.
            if type(e) not in (TypeError, ValueError, OverflowError) or str(e).startswith("moof: "):
                raise
            raise type(e)("moof: object %d: %s" % (i, e)) from e


def _decode_value(wire: Any) -> Any:
    """The Python value of spec/foundation/wire.md's JSON encoding of a value."""
    if isinstance(wire, list):
        return [_decode_value(v) for v in wire]
    if not isinstance(wire, dict):
        return wire
    ((tag, content),) = wire.items()
    if tag == "real":
        return float(content)
    if tag == "data":
        return base64.b64decode(content)
    if tag == "set":
        return NSSet._of([_decode_value(v) for v in content])
    if tag == "dictionary":
        return {k: _decode_value(v) for k, v in content.items()}
    return _wire_date(content)


def shown_value(wire: Any) -> str:
    """How repr shows a value. One with a date in the year 0, which a datetime can't be, is shown as spec/foundation/wire.md writes it."""
    try:
        return repr(_decode_value(wire))
    except ValueError:
        return json.dumps(wire, ensure_ascii=False)


def _load(cls: type[_P], encoding: str) -> _P:
    """Unpickles a predicate, which has the library check the encoding and work out again what follows from it.

    Stored pickles refer to this function by name, so it keeps its name and arguments.
    """
    # As a string, so that a text that isn't JSON is a wrong encoding rather than a wrong request.
    return cls._make("decode", _request(_text(encoding), ""))


# What a predicate made from its parts doesn't have until it is compiled.
_COMPILED = ("_encoding", "_id", "_direct", "_key", "_tree_key", "_apple_key", "_apple_numbers", "_canonical", "_release", "_warnings")
# The release asked for of a predicate that is from a format, which is compared by its key and not by this.
_FROM_FORMAT = object()


class NSPredicate:
    """A compiled NSPredicate, made by predicate_with_format, predicate_with_value or from_canonical. It never changes, and threads can share it.

    One made from a format is an NSComparisonPredicate or an NSCompoundPredicate, which show what it is made of, or for TRUEPREDICATE and FALSEPREDICATE an NSPredicate alone.

    Calling it evaluates it, so `filter(p, objects)` works. An NSPredicate itself is always truthy: `if p:` doesn't evaluate anything, write `if p(object):`.

    `==` and hashing are strict: the release, the format and each constant's type count. One made from its parts has no format, so it is compared by its parts and by the release you gave it, and it isn't equal to one from a format. is_equal is NSPredicate's isEqual:.
    """

    # A subclass needs its own __slots__ to stay without a __dict__.
    __slots__ = (*_COMPILED, "_kind", "_fields", "_asked", "_failed", "_node_hash", "_inherited", "_others")

    _encoding: str
    _id: str
    _direct: bool
    _key: str
    _tree_key: str
    _apple_key: str
    _apple_numbers: Iterable[Optional[str]]
    _canonical: Mapping[str, Any]
    _release: str
    _warnings: tuple[PredicateWarning, ...]
    _kind: str
    # what it is made of, by the names of _view.py: of one that is compiled only once it is asked for
    _fields: Mapping[str, Any]
    # the release that one without a format was asked for, or None, and _FROM_FORMAT for one with a format
    _asked: Any
    # for one made from its parts, what the library answered if it can't compile it
    _failed: Optional[Mapping[str, Any]]
    # its hash as a node, once that is worked out (_nodes.py)
    _node_hash: int
    # what text_warnings said of what this was read from as a part, or of what it was made from
    _inherited: tuple[PredicateWarning, ...]
    # what _others_differences found, once it has been asked
    _others: tuple[PredicateWarning, ...]

    def __init__(self, *args: Any, **kwargs: Any) -> None:
        raise TypeError("moof: make a predicate with NSPredicate.predicate_with_format, not NSPredicate()")

    def __setattr__(self, name: str, value: Any) -> None:
        raise AttributeError("moof: an NSPredicate is immutable")

    def __delattr__(self, name: str) -> None:
        raise AttributeError("moof: an NSPredicate is immutable")

    def __getattr__(self, name: str) -> Any:
        """Works out what isn't there yet: the compiled form of a predicate made from its parts, or the parts of a compiled one. Two threads that ask at once each work out the same."""
        if name in _COMPILED:
            failed = self._compile_parts()
            if failed is not None:
                _raise(failed)
        elif name == "_fields":
            from ._nodes import read_view

            response = self._view()
            # the view doesn't say which of its nodes these are about, so each of them has them
            warnings = _warnings({"warnings": response.get("text_warnings", [])}) + getattr(self, "_inherited", ())
            object.__setattr__(self, name, read_view(response["view"], self._release, inherited=warnings)._fields)
        elif name == "_asked":
            # Within a string the quotes are escaped, so this is where the nodes begin.
            head = self._encoding.partition(',"nodes":')[0]
            object.__setattr__(self, name, _decode(head + "}")[0]["requested"] if head.endswith(',"source":null') else _FROM_FORMAT)
        else:
            raise AttributeError("%r object has no attribute %r" % (type(self).__name__, name))
        return object.__getattribute__(self, name)

    def _compile_parts(self) -> Optional[Mapping[str, Any]]:
        """Compiles a predicate made from its parts, unless it is compiled already. If it can't be, this is the response with the error, which is kept so that it isn't tried again."""
        try:
            object.__getattribute__(self, _COMPILED[-1])
            return None
        except AttributeError:
            pass
        if self._failed is None:
            from ._nodes import view_text

            try:
                response = _call("compile_view", '{"view":' + view_text(self) + _release_member(self._asked) + "}")
            except PredicateParseError as e:
                # it is too large to ask
                response = {"error": {"code": e.code, "message": e.message, "phase": e.phase}, "warnings": []}
            if "error" not in response:
                self._take(response)
                return None
            object.__setattr__(self, "_failed", response)
        return self._failed

    def _view(self) -> Mapping[str, Any]:
        response = _call("view", _request(self._encoding if self._direct else self._by_id(), ""))
        if _missed(response):
            response = _call("view", _request(self._encoding, ""))
        if "error" in response:
            _raise(response)
        return response

    def _build(self, kind: str, fields: Mapping[str, Any], release: Optional[str], inherited: tuple[PredicateWarning, ...] = ()) -> None:
        """Makes this the predicate of these parts, to be compiled when that is needed."""
        _release_member(release)
        for name, value in (("_kind", kind), ("_fields", fields), ("_asked", release or None), ("_failed", None), ("_inherited", inherited)):
            object.__setattr__(self, name, value)

    @classmethod
    def _make(cls: type[_P], op: str, request: str) -> _P:
        """Makes one of the calls that answer with a predicate."""
        response = _made(op, request)
        kind = CLASSES[response["derived"]["kind"]]
        # a class of the caller's own stays, unless it is for the other kind
        own = next(c for c in cls.__mro__ if c in CLASSES.values())
        self = object.__new__(cls if cls is not own and own in kind.__mro__ else kind)
        object.__setattr__(self, "_kind", response["derived"]["kind"])
        self._take(response)
        return self

    def _take(self, response: Mapping[str, Any]) -> None:
        derived = response["derived"]
        for name, value in (
            ("_encoding", response["compiled"]),
            ("_id", derived["id"]),
            ("_direct", len(response["compiled"].encode("utf-8")) > _REMEMBERED_BYTES),
            ("_key", derived["key"]),
            ("_tree_key", derived["tree_key"]),
            ("_apple_key", derived["apple_key"]),
            ("_apple_numbers", derived.get("apple_numbers", ())),
            ("_canonical", derived["canonical"]),
            ("_release", response["release"]),
            ("_warnings", _warnings(response)),
        ):
            object.__setattr__(self, name, value)

    @classmethod
    def _compile(cls: type[_P], op: str, format: str, arguments: tuple[Any, ...], release: Optional[str]) -> _P:
        return cls._make(op, _format_request(format, arguments, release))

    @classmethod
    def predicate_with_format(cls: type[_P], format: str, *arguments: Any, release: Optional[str] = None) -> _P:
        """predicateWithFormat:argumentArray:. Wrap the argument of a `%K` in KeyPath.

        `release` names the macOS release to behave as (name, build or version), and None or "" means the default. Raises PredicateParseError.
        """
        return cls._compile("compile", format, arguments, release)

    @classmethod
    def predicate_with_value(cls: type[_P], value: bool, release: Optional[str] = None) -> _P:
        """predicateWithValue:, which answers `value` for every object."""
        if not isinstance(value, bool):
            raise TypeError("moof: value must be bool, not %s" % type(value).__name__)
        return cls._compile("compile", "TRUEPREDICATE" if value else "FALSEPREDICATE", (), release)

    @classmethod
    def from_canonical(cls: type[_P], format: str, *arguments: Any, release: Optional[str] = None) -> _P:
        """Makes a predicate from what canonical_format gave."""
        return cls._compile("compile_canonical", format, arguments, release)

    @classmethod
    def from_json(cls: type[_P], text: Union[str, bytes, bytearray]) -> _P:
        """Loads a predicate from what to_json gave, or what another language's binding stored (spec/foundation/wire.md).

        Unlike unpickling, this is safe with text you don't trust. Raises PredicateParseError: COMPILED_INVALID for something the library didn't write, COMPILED_SOURCE_MISMATCH where its format and its tree disagree, and COMPILED_TOO_NEW for one from a newer version of the library.
        """
        if not isinstance(text, (str, bytes, bytearray)):
            raise TypeError("moof: from_json takes the str or bytes that to_json gave, not %s" % type(text).__name__)
        try:
            text = text.encode("utf-8").decode("utf-8") if isinstance(text, str) else text.decode("utf-8")
        except UnicodeError:
            raise PredicateParseError(ErrorCode.COMPILED_INVALID, "this isn't a compiled predicate of this library: it isn't UTF-8", "request") from None
        return _load(cls, text)

    def to_json(self) -> str:
        """The predicate as JSON text, to store or to give to another language's binding. It holds the release.

        Keep it as the text it is, or read it only with a JSON parser that keeps 64-bit integers whole, as Python's does.
        """
        return self._encoding

    @property
    def release(self) -> str:
        """The full name of the macOS release this behaves as. Where another was asked for, `warnings` says so."""
        return self._release

    @property
    def warnings(self) -> tuple[PredicateWarning, ...]:
        """The warnings from making this predicate."""
        return self._warnings

    @property
    def canonical_format(self) -> tuple[str, list[Any]]:
        """A format and its arguments that from_canonical turns into the same tree for this release.

        It is not the text of NSPredicate's predicateFormat, and isn't meant to match it: that is a string alone, while here a constant that a literal can't give back, such as a date or data, is a %@ argument, and a key that isn't a word is a %K argument.

        A date argument finer than a microsecond is cut to one, and keeps its full text for from_canonical and the other calls, which a datetime made from it doesn't.

        Raises ValueError for a constant in the year 0, which a datetime can't be.

        Comparing, hashing and repr of these dates see only microseconds, so compare predicates and not their canonical formats.
        """
        arguments = [KeyPath(a["keypath"]) if "keypath" in a else _decode_value(a["value"]) for a in self._canonical["arguments"]]
        return self._canonical["format"], arguments

    @property
    def canonical_warnings(self) -> tuple[PredicateWarning, ...]:
        """The warnings about canonical_format. There is one, canonical-approximate, for a predicate made with an AND or OR of fewer than two subpredicates, which no format has: canonical_format is then another predicate that gives the same answers."""
        return _warnings(self._canonical)

    def _apple_text(self) -> dict:
        """The response of predicate_format: for the compiled predicate, or for the view of one made from parts that can't be compiled."""
        if self._compile_parts() is not None:
            from ._nodes import view_text

            response = _call("predicate_format", '{"view":' + view_text(self) + _release_member(self._asked) + "}")
        else:
            response = _call("predicate_format", _request(self._encoding if self._direct else self._by_id(), ""))
            if _missed(response):
                response = _call("predicate_format", _request(self._encoding, ""))
        if "error" in response:
            _raise(response)
        return response

    @property
    def predicate_format(self) -> str:
        """predicateFormat, the text that NSPredicate has for this on its release. It can't always be parsed back, which canonical_format can.

        Raises PredicateParseError for a predicate built from parts that NSPredicate can't have, such as one with an operator number that isn't Apple's.
        """
        return self._apple_text()["format"]

    @property
    def predicate_format_warnings(self) -> tuple[PredicateWarning, ...]:
        """The warnings about predicate_format: text-unconfirmed where no recording shows that NSPredicate has that text, and text-differs where it is known to have another one.

        A part of a predicate has the text-differs of the whole one too, and one made from others has theirs. Raises where predicate_format does.
        """
        warnings = _warnings(self._apple_text())
        return warnings + tuple(w for w in self._others_differences() if w not in warnings)

    def _others_differences(self) -> tuple[PredicateWarning, ...]:
        """The text-differs that the library can't say of this predicate, since it wasn't compiled from a format."""
        if self._asked is _FROM_FORMAT:
            return ()
        found = getattr(self, "_others", None)
        if found is None:
            from ._nodes import text_differences

            # A predicate never changes, and one that variables are filled in again and again is gone through once.
            found = text_differences(self)
            object.__setattr__(self, "_others", found)
        return found

    def _keeping_differences(self, made: _P) -> _P:
        """Gives a predicate that was made from this one the text-differs that the library can't say of it."""
        differences = self._others_differences()
        if differences:
            object.__setattr__(made, "_inherited", differences)
        return made

    def _evaluate(self, object: Any, variables: Variables, now: Now, random: Optional[int]) -> dict:
        rest = "" if object is None else ',"object":' + _encode_placed(object, "object", False)
        rest += _inputs(variables, now) + _random_member(random)
        failed = self._compile_parts()
        if failed is not None:
            return failed
        if not self._direct:
            response = _call("evaluate", _request(self._by_id(), rest))
            if not _missed(response):
                return response
        return _call("evaluate", _request(self._encoding, rest, remember=not self._direct))

    def evaluate_detailed(self, object: Any = None, substitution_variables: Variables = None, *, now: Now = None, random: Optional[int] = None) -> PredicateResult:
        """evaluateWithObject:substitutionVariables:, with the warnings, and with an error returned rather than raised, which includes that of a predicate made from its parts which can't be compiled.

        `now` is what `now()` returns, a timezone-aware datetime or an RFC 3339 string, and defaults to the current UTC time. `random` is the seed of `random()` and `randomn:`, an int from 0 to 2**64 - 1 with which they give the same numbers each time, and defaults to a new one.
        """
        return _evaluation(self._evaluate(object, substitution_variables, now, random))

    def evaluate_with_object(self, object: Any = None, substitution_variables: Variables = None, *, now: Now = None, random: Optional[int] = None) -> bool:
        """evaluateWithObject:substitutionVariables:. Raises PredicateEvaluationError where NSPredicate would raise an exception, and PredicateParseError where the library refuses the request, such as for a `now` it can't read.

        evaluate_detailed also gives the warnings.
        """
        response = self._evaluate(object, substitution_variables, now, random)
        if "error" in response:
            _raise(response)
        return response["result"]

    def __call__(self, object: Any = None, substitution_variables: Variables = None, *, now: Now = None, random: Optional[int] = None) -> bool:
        return self.evaluate_with_object(object, substitution_variables, now=now, random=random)

    def evaluate_many(self, objects: Iterable[Any], substitution_variables: Variables = None, *, now: Now = None, random: Optional[int] = None) -> list[PredicateResult]:
        """Evaluates for each object, as evaluate_detailed does, in fewer calls. An object's error is in its own PredicateResult. With `random` each object has random numbers of its own, which are the same each time."""
        rest = _inputs(substitution_variables, now)
        _random_member(random)
        compiled = self._encoding if self._direct else self._by_id()
        results: list[PredicateResult] = []
        for chunk in _or_empty(_chunks(_encode_objects(objects))):
            members = ',"objects":[' + chunk + "]" + rest + _random_member(random, len(results))
            response = _call("evaluate_many", _request(compiled, members))
            # The predicate is read for the whole chunk, so a forgotten id fails the chunk and not its items.
            if _missed(response):
                response = _call("evaluate_many", _request(self._encoding, members, remember=True))
            if "results" not in response:
                _raise(response)
            results.extend(map(_evaluation, response["results"]))
        return results

    @staticmethod
    def evaluate_all(predicates: Iterable[NSPredicate], object: Any = None, substitution_variables: Variables = None, *, now: Now = None, random: Optional[int] = None) -> list[PredicateResult]:
        """Evaluates each predicate for one object, as evaluate_detailed does, in fewer calls. A predicate's error is in its own PredicateResult, and so is that of one made from its parts which can't be compiled. With `random` each predicate has random numbers of its own, which are the same each time."""
        predicates = list(predicates)
        for i, p in enumerate(predicates):
            if not isinstance(p, NSPredicate):
                raise TypeError("moof: predicate %d is %s, not NSPredicate" % (i, type(p).__name__))
        rest = "" if object is None else ',"object":' + _encode_placed(object, "object", False)
        rest += _inputs(substitution_variables, now)

        def send(chunks: Iterable[str], tail: str) -> list:
            answers: list = []
            for chunk in chunks:
                answers += _results("evaluate_all", _request("[" + chunk + "]", tail + _random_member(random, len(answers))))
            return answers

        results = [p._compile_parts() for p in predicates]
        compiled = [i for i, failed in enumerate(results) if failed is None]
        # The random numbers of a predicate depend on its place, so one that can't be compiled leaves its empty.
        answers = send(_or_empty(_chunks("null" if failed is not None else p._encoding if p._direct else p._by_id() for p, failed in zip(predicates, results))), rest)
        for i in compiled:
            results[i] = answers[i]
        missed = [i for i in compiled if _missed(results[i])]
        if missed and random is not None:
            # as do the ones that have their answers
            asked = set(missed)
            again = send(_chunks(p._encoding if i in asked else "null" for i, p in enumerate(predicates)), rest + ',"remember":true')
            again = [r for r in again if r is not None]
        else:
            again = send(_chunks(predicates[i]._encoding for i in missed), rest + ',"remember":true')
        for i, result in zip(missed, again):
            results[i] = result
        return [_evaluation(r) for r in results]

    def _by_id(self) -> str:
        return '{"id":"' + self._id + '"}'

    def with_release(self: _P, release: Optional[str]) -> _P:
        """The predicate as another macOS release reads it; None or "" means the default. Raises PredicateParseError."""
        return self._keeping_differences(type(self)._make("with_release", _request(self._encoding, _release_member(release))))

    def predicate_with_substitution_variables(self: _P, substitution_variables: Mapping[str, Any]) -> _P:
        """predicateWithSubstitutionVariables:. Raises PredicateParseError."""
        if substitution_variables is None:
            raise TypeError("moof: substitution_variables must be a mapping, not NoneType")
        return self._keeping_differences(type(self)._make("with_substitution_variables", _request(self._encoding, ',"variables":' + _encode_variables(substitution_variables))))

    def same_tree(self, other: NSPredicate) -> bool:
        """Whether the two have the same tree, whatever their releases and formats."""
        return self._tree_key == _predicate(other)._tree_key

    def is_equal(self, other: NSPredicate) -> bool:
        """isEqual:, by which 1 and 1.0 are the same."""
        # a real past 2^53 is equal to several integers that aren't equal to each other
        return self._apple_key == _predicate(other)._apple_key and all(a is None or b is None or a == b for a, b in zip(self._apple_numbers, other._apple_numbers))

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, NSPredicate):
            return NotImplemented
        if self is other or self._asked != other._asked:
            return self is other
        if self._asked is _FROM_FORMAT:
            return self._key == other._key
        from ._nodes import same_nodes

        return same_nodes(self, other)

    def __hash__(self) -> int:
        if self._asked is _FROM_FORMAT:
            return int(self._key[:16], 16)
        from ._nodes import node_hash

        return node_hash(self)

    def __str__(self) -> str:
        """description, which is predicate_format. One that has none shows its parts, or says why."""
        try:
            return self.predicate_format
        except PredicateError as e:
            return self._without_text(e)

    def __repr__(self) -> str:
        try:
            return "%s(%r, release=%r)" % (type(self).__name__, self.predicate_format, self._release)
        except PredicateError as e:
            return self._without_text(e)

    def _without_text(self, why: PredicateError) -> str:
        from ._nodes import shown

        try:
            parts = shown(self)[:-1]
        except PredicateError:
            parts = "<%s" % type(self).__name__
        return "%s, with no predicateFormat: %s>" % (parts, why)

    def __copy__(self: _P) -> _P:
        return self

    def __deepcopy__(self: _P, memo: dict) -> _P:
        return self

    def __reduce__(self) -> tuple[Any, ...]:
        return _load, (type(self), self._encoding)


CLASSES["constant"] = NSPredicate


def _predicate(other: NSPredicate) -> NSPredicate:
    if not isinstance(other, NSPredicate):
        raise TypeError("moof: expected an NSPredicate, not %s" % type(other).__name__)
    return other


def _format_request(format: str, arguments: tuple[Any, ...], release: Optional[str]) -> str:
    if not isinstance(format, str):
        raise TypeError("moof: format must be str, not %s" % type(format).__name__)
    return '{"format":' + _text(format) + ',"arguments":' + _encode_arguments(arguments) + _release_member(release) + "}"


def _release_member(release: Optional[str]) -> str:
    # An empty release is the default, as in evaluate_predicate().
    if release is None or release == "":
        return ""
    if not isinstance(release, str):
        raise TypeError("moof: release must be str, not %s" % type(release).__name__)
    return ',"release":' + _text(release)
