"""What a predicate is made of, as Apple's classes show it: NSComparisonPredicate, NSCompoundPredicate and NSExpression, and how a view of them is read and written (spec/foundation/wire.md, "Views")."""

from __future__ import annotations

import base64
import collections.abc
import json
import struct
from typing import Any, Iterable, Iterator, Mapping, NoReturn, Optional, Sequence, TypeVar, Union, overload

from . import _encode_placed, _encode_value, _normal_date, _random_member, _text
from . import _view
from ._codes import ErrorCode
from ._compiled import _FROM_FORMAT, CLASSES, NSPredicate, Now, Variables, _call, _decode_value, _format_request, _inputs, _made, _release_member, shown_value, _warnings, PredicateWarning, _raise
from ._view import (
    NSAndPredicateType,
    NSComparisonPredicateModifier,
    NSComparisonPredicateOptions,
    NSCompoundPredicateType,
    NSExpressionType,
    NSNotPredicateType,
    NSOrPredicateType,
    NSPredicateOperatorType,
)
from .errors import PredicateParseError

__all__ = ["NSComparisonPredicate", "NSCompoundPredicate", "NSExpression"]

_C = TypeVar("_C", bound="NSComparisonPredicate")
_G = TypeVar("_G", bound="NSCompoundPredicate")

# The library reads no longer a view. A node that is used in many places is written in each, so one can be far longer than what it is made of.
_MAX_BYTES = 16 << 20


class NSExpression:
    """An expression of a predicate: a constant, a key path, a variable, a function and so on, as `expression_type` says. It never changes.

    It has only the fields of its type, as Apple's does, and reading another raises AttributeError. `==` is strict: 1, 1.0 and True are three constants.
    """

    __slots__ = ("_kind", "_fields", "_node_hash", "_release", "_inherited")

    _kind: str
    _fields: Mapping[str, Any]
    _node_hash: int
    # the release that it was read or handed out for, which str() prints for, and None for one that was made from parts
    _release: Optional[str]
    # what text_warnings said of what it was read from
    _inherited: tuple

    def __init__(self, *args: Any, **kwargs: Any) -> None:
        raise TypeError("moof: make an expression with one of the methods such as NSExpression.expression_for_key_path, not NSExpression()")

    def __setattr__(self, name: str, value: Any) -> None:
        raise AttributeError("moof: an NSExpression is immutable")

    def __delattr__(self, name: str) -> None:
        raise AttributeError("moof: an NSExpression is immutable")

    @staticmethod
    def expression_with_format(format: str, *arguments: Any, release: Optional[str] = None) -> NSExpression:
        """expressionWithFormat:argumentArray:, an expression such as `a.b + 1`, as the release named reads it. The arguments fill the %@ and %K in the format, as those of NSPredicate.predicate_with_format do.

        Raises PredicateParseError if it doesn't parse, or if it is a predicate such as `a == 1`.
        """
        response = _made("expression", _format_request(format, arguments, release))
        warnings = _warnings({"warnings": response.get("text_warnings", [])})
        return read_view(response["view"], response["release"], inherited=warnings)

    @staticmethod
    def expression_for_constant_value(value: Any) -> NSExpression:
        """expressionForConstantValue:. The value is taken as it is now, so changing it later changes nothing here."""
        return _expression("constant_value", {"constant_value": _encode_placed(value, "constant_value", False)})

    @staticmethod
    def expression_for_evaluated_object() -> NSExpression:
        """expressionForEvaluatedObject, which is SELF in a format."""
        return _expression("evaluated_object", {})

    @staticmethod
    def expression_for_variable(string: str) -> NSExpression:
        """expressionForVariable:, whose name has no $."""
        return _expression("variable", {"variable": _string("string", string)})

    @staticmethod
    def expression_for_key_path(key_path: str) -> NSExpression:
        """expressionForKeyPath:."""
        return _expression("key_path", {"key_path": _string("key_path", key_path)})

    @overload
    @staticmethod
    def expression_for_function(name: str, arguments: Iterable[NSExpression]) -> NSExpression: ...

    @overload
    @staticmethod
    def expression_for_function(target: NSExpression, selector_name: str, arguments: Iterable[NSExpression]) -> NSExpression: ...

    @staticmethod
    def expression_for_function(*given: Any, **named: Any) -> NSExpression:
        """expressionForFunction:arguments:, a function of NSPredicate's own such as `add:to:`, or with a target expressionForFunction:selectorName:arguments:, which calls a method of the target. The method can be `valueForKeyPath:`, to read a key path from any expression."""
        target, selector_name, arguments = (_with_target if given and isinstance(given[0], NSExpression) or "target" in named else _without_target)(*given, **named)
        parts = _parts("arguments", arguments, NSExpression)
        # NSPredicate writes it as a FUNCTION, and the key path of a format, which has none here, as one
        class_name = "NSFunctionExpression" if target is not None and selector_name == "valueForKeyPath:" else None
        return _expression("function", {"function": _string("the name of a function", selector_name), "operand": target, "arguments": parts, "class_name": class_name})

    @staticmethod
    def expression_for_aggregate(subexpressions: Iterable[NSExpression]) -> NSExpression:
        """expressionForAggregate:, a list such as {a, b, 1}."""
        return _expression("aggregate", {"collection": _parts("subexpressions", subexpressions, NSExpression)})

    @staticmethod
    def expression_for_subquery(expression: NSExpression, iterator_variable: str, predicate: NSPredicate) -> NSExpression:
        """expressionForSubquery:usingIteratorVariable:predicate:. The predicate is for the release of the one that this ends up in, whatever its own."""
        fields = {
            "collection": _part("expression", expression, NSExpression),
            "variable": _string("iterator_variable", iterator_variable),
            "predicate": _part("predicate", predicate, NSPredicate),
        }
        return _expression("subquery", fields)

    @staticmethod
    def expression_for_union_set(left: NSExpression, right: NSExpression) -> NSExpression:
        """expressionForUnionSet:with:."""
        return _set_expression("union_set", left, right)

    @staticmethod
    def expression_for_intersect_set(left: NSExpression, right: NSExpression) -> NSExpression:
        """expressionForIntersectSet:with:."""
        return _set_expression("intersect_set", left, right)

    @staticmethod
    def expression_for_minus_set(left: NSExpression, right: NSExpression) -> NSExpression:
        """expressionForMinusSet:with:."""
        return _set_expression("minus_set", left, right)

    @staticmethod
    def expression_for_conditional(predicate: NSPredicate, true_expression: NSExpression, false_expression: NSExpression) -> NSExpression:
        """expressionForConditional:trueExpression:falseExpression:. Apple added it in Mac OS X 10.11, and a predicate for an older release than 10.6 raises constructor-unavailable. The predicate is for the release of the one that this ends up in, whatever its own."""
        fields = {
            "predicate": _part("predicate", predicate, NSPredicate),
            "true_expression": _part("true_expression", true_expression, NSExpression),
            "false_expression": _part("false_expression", false_expression, NSExpression),
        }
        return _expression("conditional", fields)

    @staticmethod
    def expression_for_any_key() -> NSExpression:
        """expressionForAnyKey. It is for searches with Spotlight, and can't be evaluated."""
        return _expression("any_key", {})

    def expression_value_with_object(self, object: Any, context: Variables = None, *, now: Now = None, release: Optional[str] = None, random: Optional[int] = None) -> Any:
        """expressionValueWithObject:context:, the value for an object. The context has the values of the variables, by name.

        `now` is what `now()` returns, as for NSPredicate.evaluate_with_object, `random` is the seed of random numbers, as there too, and `release` is the macOS release to behave as. Raises PredicateEvaluationError where NSExpression would raise an exception, and PredicateParseError for an expression that can't be.
        """
        request = '{"view":' + view_text(self) + ',"object":' + _encode_placed(object, "object", False) + _inputs(context, now) + _random_member(random) + _release_member(release) + "}"
        return _decode_value(_made("expression_value", request)["value"])

    def _handed_out(self, name: str) -> Any:
        """An expression, or a tuple of them, that this one is made of, for the release that this one has."""
        value = self._field(name)
        if self._release is None or value is None:
            return value
        if isinstance(value, tuple):
            return tuple(_at(part, self._release) for part in value)
        return _at(value, self._release)

    @property
    def expression_type(self) -> NSExpressionType:
        """What the expression is. One of a class that isn't in Apple's headers can have a number that NSExpressionType doesn't, as a plain int."""
        return self._fields["expression_type"] if self._kind == "unnamed" else _view.EXPRESSION_TYPES[self._kind]

    def _field(self, name: str) -> Any:
        try:
            return self._fields[name]
        except KeyError:
            raise AttributeError("moof: an expression of the type %s has no %s" % (_name(self.expression_type), name)) from None

    @property
    def constant_value(self) -> Any:
        """The constant, as canonical_format gives one. Raises ValueError for a date in the year 0, which a datetime can't be."""
        return _decode_value(_json(self._field("constant_value")))

    @property
    def variable(self) -> str:
        return self._field("variable")

    @property
    def key_path(self) -> str:
        return self._field("key_path")

    @property
    def function(self) -> str:
        return self._field("function")

    @property
    def operand(self) -> Optional[NSExpression]:
        """What a function is called on. For one of NSPredicate's own it is None, where Apple's gives a class of its own."""
        return self._handed_out("operand")

    @property
    def arguments(self) -> tuple[NSExpression, ...]:
        return self._handed_out("arguments")

    @property
    def collection(self) -> Union[NSExpression, tuple[NSExpression, ...]]:
        """The expression a subquery goes through, or the expressions of an aggregate."""
        return self._handed_out("collection")

    @property
    def predicate(self) -> NSPredicate:
        return self._field("predicate")

    @property
    def left_expression(self) -> NSExpression:
        return self._handed_out("left_expression")

    @property
    def right_expression(self) -> NSExpression:
        return self._handed_out("right_expression")

    @property
    def true_expression(self) -> NSExpression:
        return self._handed_out("true_expression")

    @property
    def false_expression(self) -> NSExpression:
        return self._handed_out("false_expression")

    @property
    def class_name(self) -> Optional[str]:
        """The class of an expression that isn't in Apple's headers, such as the keys that valueForKeyPath: reads. A valueForKeyPath: that was made with its selector has NSFunctionExpression, and any other function has None."""
        return self._field("class_name")

    @property
    def text(self) -> str:
        """What an expression of a class that isn't in Apple's headers says: the keys, FIRST, LAST or SIZE, or the text of an assignment."""
        return self._field("text")

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, NSExpression):
            return NotImplemented
        return same_nodes(self, other)

    def __hash__(self) -> int:
        return node_hash(self)

    @property
    def predicate_format_warnings(self) -> tuple[PredicateWarning, ...]:
        """The warnings about str(), which is the description: text-unconfirmed where no recording shows that NSExpression has that text, and text-differs where it is known to have another one.

        One made from others keeps their text-differs. Raises PredicateParseError for an expression that NSExpression can't have.
        """
        response = _call("predicate_format", '{"view":' + view_text(self) + _release_member(self._release) + "}")
        if "error" in response:
            _raise(response)
        warnings = _warnings(response)
        return warnings + tuple(w for w in text_differences(self) if w not in warnings)

    def __str__(self) -> str:
        """description, the text that NSExpression has, on the release that it was read for. One that has none shows its parts, as repr does."""
        try:
            response = _call("predicate_format", '{"view":' + view_text(self) + _release_member(self._release) + "}")
        except PredicateParseError:
            return shown(self)
        return shown(self) if "error" in response else response["format"]

    def __repr__(self) -> str:
        return shown(self)

    def __copy__(self) -> NSExpression:
        return self

    def __deepcopy__(self, memo: dict) -> NSExpression:
        return self

    def __reduce__(self) -> tuple[Any, ...]:
        releases: list[Optional[str]] = []
        return _load_expression, (view_text(self, releases), releases, self._release)


class NSComparisonPredicate(NSPredicate):
    """A predicate that compares two expressions, from a format or made here from its parts. One made from its parts has the library check it at its first use, which raises PredicateParseError for one that can't be."""

    __slots__ = ()

    def __init__(self, left_expression: NSExpression, right_expression: NSExpression, modifier: int, type: int, options: int = 0, release: Optional[str] = None) -> None:
        """initWithLeftExpression:rightExpression:modifier:type:options:, for the release named."""
        fields = {
            "left_expression": _part("left_expression", left_expression, NSExpression),
            "right_expression": _part("right_expression", right_expression, NSExpression),
            "comparison_predicate_modifier": _number("modifier", modifier, NSComparisonPredicateModifier),
            "predicate_operator_type": _number("type", type, NSPredicateOperatorType),
            "options": _number("options", options, NSComparisonPredicateOptions),
        }
        # Apple drops them for a BETWEEN
        if fields["predicate_operator_type"] == NSPredicateOperatorType.NSBetweenPredicateOperatorType:
            fields["options"] = NSComparisonPredicateOptions(0)
        self._build("comparison", fields, release)

    @classmethod
    def predicate_with_left_expression(cls: type[_C], left_expression: NSExpression, right_expression: NSExpression, modifier: int, type: int, options: int = 0, release: Optional[str] = None) -> _C:
        """predicateWithLeftExpression:rightExpression:modifier:type:options:, for the release named."""
        return cls(left_expression, right_expression, modifier, type, options, release)

    @property
    def left_expression(self) -> NSExpression:
        return self._side("left_expression")

    @property
    def right_expression(self) -> NSExpression:
        return self._side("right_expression")

    def _side(self, name: str) -> NSExpression:
        """One of the expressions, for the release of this predicate, so that it prints as it does in here."""
        release = self._release if self._asked is _FROM_FORMAT else self._asked or ""
        return _at(self._fields[name], release)

    @property
    def predicate_operator_type(self) -> NSPredicateOperatorType:
        return self._fields["predicate_operator_type"]

    @property
    def comparison_predicate_modifier(self) -> NSComparisonPredicateModifier:
        return self._fields["comparison_predicate_modifier"]

    @property
    def options(self) -> NSComparisonPredicateOptions:
        return self._fields["options"]


class NSCompoundPredicate(NSPredicate):
    """An AND, OR or NOT of other predicates, from a format or made here from them. One made from them has the library check it at its first use, which raises PredicateParseError for one that can't be."""

    __slots__ = ()

    def __init__(self, type: int, subpredicates: Iterable[NSPredicate], release: Optional[str] = None) -> None:
        """initWithType:subpredicates:, for the release named, whatever the releases of the subpredicates."""
        parts = _parts("subpredicates", subpredicates, NSPredicate)
        self._build("compound", {"compound_predicate_type": _number("type", type, NSCompoundPredicateType), "subpredicates": parts}, release)

    @classmethod
    def and_predicate_with_subpredicates(cls: type[_G], subpredicates: Iterable[NSPredicate], release: Optional[str] = None) -> _G:
        """andPredicateWithSubpredicates:."""
        return cls(NSAndPredicateType, subpredicates, release)

    @classmethod
    def or_predicate_with_subpredicates(cls: type[_G], subpredicates: Iterable[NSPredicate], release: Optional[str] = None) -> _G:
        """orPredicateWithSubpredicates:."""
        return cls(NSOrPredicateType, subpredicates, release)

    @classmethod
    def not_predicate_with_subpredicate(cls: type[_G], predicate: NSPredicate, release: Optional[str] = None) -> _G:
        """notPredicateWithSubpredicate:."""
        return cls(NSNotPredicateType, (predicate,), release)

    @property
    def compound_predicate_type(self) -> NSCompoundPredicateType:
        return self._fields["compound_predicate_type"]

    @property
    def subpredicates(self) -> tuple[NSPredicate, ...]:
        return self._fields["subpredicates"]


CLASSES.update(comparison=NSComparisonPredicate, compound=NSCompoundPredicate)


def _without_target(name: str, arguments: Iterable[NSExpression]) -> tuple[Optional[NSExpression], str, Iterable[NSExpression]]:
    return None, name, arguments


def _with_target(target: NSExpression, selector_name: str, arguments: Iterable[NSExpression]) -> tuple[Optional[NSExpression], str, Iterable[NSExpression]]:
    return _part("target", target, NSExpression), selector_name, arguments


def _set_expression(kind: str, left: Any, right: Any) -> NSExpression:
    return _expression(kind, {"left_expression": _part("left", left, NSExpression), "right_expression": _part("right", right, NSExpression)})


def _part(name: str, value: Any, kind: type) -> Any:
    if not isinstance(value, kind):
        raise TypeError("moof: %s must be an %s, not %s" % (name, kind.__name__, type(value).__name__))
    return value


def _parts(name: str, values: Iterable[Any], kind: type) -> tuple:
    # the order of the parts shows in the text and the id, and a set has none to give
    if isinstance(values, collections.abc.Set):
        raise TypeError("moof: %s must be in an order, as a list is, not %s" % (name, type(values).__name__))
    return tuple(_part("%s[%d]" % (name, i), value, kind) for i, value in enumerate(values))


def _string(name: str, value: Any) -> str:
    if not isinstance(value, str):
        raise TypeError("moof: %s must be str, not %s" % (name, type(value).__name__))
    _text(value)
    return str(value)


def _number(name: str, value: Any, kind: type) -> int:
    """A number of one of Apple's enums, as its member where it has one."""
    if not isinstance(value, int) or isinstance(value, bool):
        raise TypeError("moof: %s must be an %s, not %s" % (name, kind.__name__, type(value).__name__))
    if not 0 <= value < 1 << 64:
        raise ValueError("moof: %s %d is out of range" % (name, value))
    try:
        return kind(value)
    except ValueError:
        return int(value)


def _name(number: int) -> str:
    return getattr(number, "name", None) or str(int(number))


def _json(text: str) -> Any:
    from . import _decode

    return _decode(text)[0]


def _expression(kind: str, fields: Mapping[str, Any], release: Optional[str] = None, inherited: tuple = ()) -> NSExpression:
    self = object.__new__(NSExpression)
    object.__setattr__(self, "_kind", kind)
    object.__setattr__(self, "_fields", fields)
    object.__setattr__(self, "_release", release)
    object.__setattr__(self, "_inherited", inherited)
    return self


def _at(expression: NSExpression, release: str) -> NSExpression:
    """The expression as one of this release, which is a new object only where it isn't one already."""
    if expression._release == release:
        return expression
    return _expression(expression._kind, expression._fields, release, expression._inherited)


_Node = Union[NSPredicate, NSExpression]


def _children(node: _Node) -> Iterator[_Node]:
    """The nodes of a node, in the order a view has them."""
    fields = node._fields
    for name, kind in (_view.EXPRESSIONS if isinstance(node, NSExpression) else _view.PREDICATES)[node._kind]:
        if kind in ("expressions", "predicates"):
            yield from fields[name]
        elif kind in ("expression", "expression?", "predicate") and fields[name] is not None:
            yield fields[name]


def _too_large() -> NoReturn:
    raise PredicateParseError(ErrorCode.COMPILED_TOO_LARGE, "this predicate is made of more than %d bytes of parts, and the library reads no more" % _MAX_BYTES, "request")


def text_differences(root: _Node) -> tuple:
    """The text-differs of what a predicate or an expression was made from. A view doesn't show what differs, so the library can't say it of one that wasn't compiled from a format."""
    found: dict = {}
    seen: set[int] = set()
    left: list[_Node] = [root]
    while left:
        node = left.pop()
        if id(node) in seen:
            continue
        seen.add(id(node))
        warnings = getattr(node, "_inherited", ())
        # a predicate from a format is asked, and has no parts that need to be
        asked = node is not root and isinstance(node, NSPredicate) and node._asked is _FROM_FORMAT
        if asked:
            warnings = _warnings(node._apple_text())
        else:
            left.extend(_children(node))
        found.update((w, None) for w in warnings if w.code == "text-differs")
    return tuple(found)


def view_text(root: _Node, releases: Optional[list[Optional[str]]] = None) -> str:
    """The view of a predicate or an expression as text, which has no releases: those of its predicates are added to `releases`, in the order they are written. It goes through the nodes without recursion, so no nesting is too deep for it."""
    out: list[str] = []
    size = 0
    # the nodes around the present one, each with those of its own nodes that are left, and the indexes of those that are written
    around: list[tuple[_Node, Iterator[_Node], list[int]]] = [(root, _children(root), [])]
    while around:
        node, left, written = around[-1]
        child = next(left, None)
        if child is not None:
            around.append((child, _children(child), []))
            continue
        around.pop()
        if releases is not None and isinstance(node, NSPredicate):
            releases.append(node._release if node._asked is _FROM_FORMAT else node._asked)
        text = _node_text(node, written)
        size += len(text) + 1
        if size > _MAX_BYTES:
            _too_large()
        if around:
            around[-1][2].append(len(out))
        out.append(text)
    return '{"nodes":[' + ",".join(out) + '],"root":%d}' % (len(out) - 1)


def _node_text(node: _Node, written: list[int]) -> str:
    indexes = iter(written)
    parts = []
    for name, kind in (_view.EXPRESSIONS if isinstance(node, NSExpression) else _view.PREDICATES)[node._kind]:
        value = node._fields[name]
        if kind == "text?" and value is None:
            continue
        if kind in ("expressions", "predicates"):
            text = "[" + ",".join(str(next(indexes)) for _ in value) + "]"
        elif kind in ("expression", "expression?", "predicate"):
            text = "null" if value is None else str(next(indexes))
        elif kind == "value":
            text = value
        elif kind in ("text", "text?"):
            text = _text(value)
        elif kind == "bool":
            text = "true" if value else "false"
        else:
            text = str(int(value))
        parts.append('"%s":%s' % (name, text))
    return '{"%s":{%s}}' % (node._kind, ",".join(parts))


# for the release of the expressions of a view that is read: the first of those of its predicates
_FIRST_RELEASE: Any = object()


def read_view(view: Mapping[str, Any], *releases: Optional[str], inherited: tuple = (), expression_release: Any = _FIRST_RELEASE) -> _Node:
    """The root of a view that the library wrote. The predicates in it are of the releases given, in their order, and those after the last release are of that one too."""
    if expression_release is _FIRST_RELEASE:
        expression_release = releases[0] if releases else None
    left = iter(releases)
    release: Optional[str] = None
    made: list[_Node] = []
    for node in view["nodes"]:
        ((kind, written),) = node.items()
        predicate = kind in _view.PREDICATES
        fields = {}
        for name, of in (_view.PREDICATES if predicate else _view.EXPRESSIONS)[kind]:
            value = written.get(name) if of == "text?" else written[name]
            if of in ("expressions", "predicates"):
                value = tuple(made[i] for i in value)
            elif of in ("expression", "expression?", "predicate"):
                value = None if value is None else made[value]
            elif of == "value":
                # as _encode_value writes it, and not by way of the value, since a datetime has no year 0
                value = json.dumps(value, ensure_ascii=False, separators=(",", ":")).replace("\u2028", "\\u2028").replace("\u2029", "\\u2029")
            elif of not in ("text", "text?", "bool"):
                value = _number(name, value, getattr(_view, of))
            fields[name] = value
        if predicate:
            release = next(left, release)
            part = object.__new__(CLASSES[kind])
            part._build(kind, fields, release, inherited)
            made.append(part)
        else:
            made.append(_expression(kind, fields, expression_release, inherited))
    return made[view["root"]]


def same_nodes(a: _Node, b: _Node) -> bool:
    """Whether two nodes are the same (spec/foundation/wire.md, "Equality and hashes of nodes"). A pair that is in many places is compared once, or two that have each of their nodes twice would take forever."""
    left: list[tuple[_Node, _Node]] = [(a, b)]
    seen: dict[tuple[int, int], tuple[_Node, _Node]] = {}
    while left:
        pair = a, b = left.pop()
        if a is b or (id(a), id(b)) in seen:
            continue
        if a._kind != b._kind:
            return False
        # with the nodes themselves, so that no other gets their ids
        seen[id(a), id(b)] = pair
        for name, kind in (_view.EXPRESSIONS if isinstance(a, NSExpression) else _view.PREDICATES)[a._kind]:
            if kind == "text?":
                continue
            x, y = a._fields[name], b._fields[name]
            if kind in ("expressions", "predicates"):
                if len(x) != len(y):
                    return False
                left.extend(zip(x, y))
            elif kind in ("expression", "expression?", "predicate") and x is not None and y is not None:
                left.append((x, y))
            # A constant is the text of its value. Texts that differ can be of the same value all the same, where there is a set or a date in them.
            elif x != y and not (kind == "value" and _by_bytes(x) and _by_bytes(y) and _value_bytes(_json(x))[0] == _value_bytes(_json(y))[0]):
                return False
    return True


def node_hash(root: _Node) -> int:
    """The hash of a node (spec/foundation/wire.md, "Equality and hashes of nodes"), which is kept in it. It goes through the nodes without recursion, each once."""
    left = [root]
    while left:
        node = left[-1]
        if _known_hash(node) is None:
            missing = [n for n in _children(node) if _known_hash(n) is None]
            if missing:
                left.extend(missing)
                continue
            object.__setattr__(node, "_node_hash", _fnv(_hashed(node)))
        left.pop()
    return root._node_hash


def _known_hash(node: _Node) -> Optional[int]:
    return getattr(node, "_node_hash", None)


def _fnv(data: bytes) -> int:
    hash = 0xCBF29CE484222325
    for byte in data:
        hash = (hash ^ byte) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return hash


def _hashed(node: _Node) -> bytes:
    """What the hash of a node is of, once those in it have theirs."""
    out = bytearray((_view.NUMBERS[node._kind],))
    for name, kind in (_view.EXPRESSIONS if isinstance(node, NSExpression) else _view.PREDICATES)[node._kind]:
        if kind == "text?":
            continue
        value = node._fields[name]
        if kind in ("expressions", "predicates"):
            out += _eight(len(value))
            for n in value:
                out += _eight(n._node_hash)
        elif kind in ("expression", "expression?", "predicate"):
            out += _eight(0 if value is None else value._node_hash)
        elif kind == "value":
            out += _value_bytes(_json(value))[1]
        elif kind == "text":
            out += _hashed_text(value)
        elif kind == "bool":
            out.append(value)
        else:
            out += _eight(value)
    return out


def _eight(number: int) -> bytes:
    return (number & 0xFFFFFFFFFFFFFFFF).to_bytes(8, "little")


def _hashed_text(text: str) -> bytes:
    data = text.encode("utf-8")
    return _eight(len(data)) + data


def _by_bytes(text: str) -> bool:
    """Whether a constant of this text can be equal to one of another: the items of a set can be in any order, and a date can be written in several ways. A key of a dictionary can be named like a tag, which only takes longer."""
    return '{"set":' in text or '{"date":' in text


# In the values that are left to write: the start and the end of an item of a set, and the end of a set.
_ITEM, _ITEM_END, _SET_END = object(), object(), object()


def _value_bytes(wire: Any) -> tuple[bytes, bytes]:
    """What a constant is compared by and what its hash is of, from its JSON (spec/foundation/wire.md, "Sets").

    The two only differ in a set, where the first has the sorted bytes of the different items and the second the sum of their hashes.
    """
    compared, hashed = bytearray(), bytearray()
    # for each set that is being written, the bytes around it and its items so far, each by what it is compared by
    sets: list[tuple[bytearray, bytearray, dict[bytes, bytes]]] = []
    # what is left to write, the next one last: values, the marks of a set, and as bytes the keys before the values
    left = [wire]
    while left:
        value = left.pop()
        if value is _ITEM:
            compared, hashed = bytearray(), bytearray()
            continue
        if value is _ITEM_END:
            sets[-1][2][bytes(compared)] = bytes(hashed)
            continue
        if value is _SET_END:
            compared, hashed, items = sets.pop()
            head = b"\x0a" + _eight(len(items))
            compared += head + b"".join(sorted(items))
            hashed += head + _eight(sum(map(_fnv, items.values())))
            continue
        if isinstance(value, bytes):
            out = value
        elif value is None:
            out = b"\x00"
        elif isinstance(value, bool):
            out = bytes((1, value))
        elif isinstance(value, int):
            out = b"\x02" + _eight(value)
        elif isinstance(value, str):
            out = b"\x04" + _hashed_text(value)
        elif isinstance(value, list):
            out = b"\x07" + _eight(len(value))
            left.extend(reversed(value))
        else:
            ((tag, content),) = value.items()
            if tag == "real":
                out = b"\x03" + (_eight(0x7FF8000000000000) if content == "NaN" else struct.pack("<d", float(content)))
            elif tag == "date":
                out = b"\x05" + _hashed_text(_normal_date(content))
            elif tag == "data":
                data = base64.b64decode(content)
                out = b"\x06" + _eight(len(data)) + data
            elif tag == "set":
                sets.append((compared, hashed, {}))
                left.append(_SET_END)
                for item in content:
                    left += _ITEM_END, item, _ITEM
                continue
            else:
                out = b"\x08" + _eight(len(content))
                for key in sorted(content, reverse=True):
                    left += content[key], _hashed_text(key)
        compared += out
        hashed += out
    return bytes(compared), bytes(hashed)


def _load_expression(text: str, releases: Sequence[Optional[str]] = (), release: Optional[str] = None) -> NSExpression:
    """Unpickles an expression, with the release of each predicate that is in it and its own. Stored pickles refer to this function by name, so it keeps its name and arguments."""
    return read_view(_json(text), *releases, expression_release=release)


def shown(node: _Node) -> str:
    """The parts of a node, those of its own nodes cut short where they are deep."""
    return _shown_to(node, 4)


def _shown_to(node: _Node, levels: int) -> str:
    if levels == 0:
        return "..."
    parts = []
    for name, kind in (_view.EXPRESSIONS if isinstance(node, NSExpression) else _view.PREDICATES)[node._kind]:
        value = node._fields[name]
        if kind == "text?" and value is None:
            continue
        if kind in ("expressions", "predicates"):
            text = "[" + ", ".join(_shown_to(v, levels - 1) for v in value) + "]"
        elif kind in ("expression", "expression?", "predicate") and value is not None:
            text = _shown_to(value, levels - 1)
        elif kind == "value":
            text = shown_value(_json(value))
        elif kind[:2] == "NS":
            text = _name(value)
        else:
            text = repr(value)
        parts.append("%s=%s" % (name, text))
    if isinstance(node, NSExpression):
        if node._kind != "unnamed":
            parts.insert(0, "expression_type=" + _name(node.expression_type))
        return "<NSExpression %s>" % " ".join(parts)
    return "<%s %s>" % (type(node).__name__, " ".join(parts))
