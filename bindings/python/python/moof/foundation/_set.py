"""NSSet, the set that the library hands out."""

from __future__ import annotations

import collections.abc
import functools
import itertools
from typing import AbstractSet, Any, Callable, Generic, Iterable, Iterator, Optional, TypeVar

__all__ = ["NSSet"]

_T = TypeVar("_T")


class NSSet(collections.abc.Set, Generic[_T]):
    """A set as NSPredicate has one. It never changes.

    Unlike a frozenset it can hold what Python can't hash, such as a dictionary or a list. Its comparisons and operators take such items too, and it is equal to a set or a frozenset with the same items. It can be hashed if its items can.

    The views of a dictionary have operators of their own: d.keys() - n, |, & and ^ raise TypeError where n holds a dictionary or a list. Write NSSet(d.keys()) - n.

    NSSet(objects) leaves out an item that is equal to an earlier one, as set() does. What the library hands out can have both 1 and True, which are one item to Python, and keeps both when it is written again. A result of an evaluation has its items in the library's order, and a constant of an expression has them as they were given; don't rely on either.
    """

    __slots__ = ("_items", "_hashed", "_others", "_hash")

    _items: tuple
    # the items that can be hashed, to find one at once, and the others
    _hashed: AbstractSet
    _others: tuple
    # The hash, once it is asked for. Sets inside of sets would otherwise be gone through again for each set around them. It isn't pickled, as the hash of a str differs from process to process.
    _hash: Optional[int]

    def __init__(self, objects: Iterable[_T] = ()) -> None:
        index = _Index()
        kept: list = []
        for item in objects:
            if item not in index:
                index.add(item)
                kept.append(item)
        self._fill(tuple(kept))

    @classmethod
    def _of(cls, items: Iterable) -> NSSet:
        """One with these items, all of them, as the library wrote them."""
        self = object.__new__(cls)
        self._fill(tuple(items))
        return self

    def _fill(self, items: tuple) -> None:
        hashed, others = set(), []
        for item in items:
            if _can_hash(item):
                hashed.add(item)
            else:
                others.append(item)
        object.__setattr__(self, "_items", items)
        object.__setattr__(self, "_hashed", hashed)
        object.__setattr__(self, "_others", tuple(others))
        object.__setattr__(self, "_hash", None)

    def __setattr__(self, name: str, value: Any) -> None:
        raise AttributeError("moof: an NSSet is immutable")

    def __delattr__(self, name: str) -> None:
        raise AttributeError("moof: an NSSet is immutable")

    def __len__(self) -> int:
        return len(self._items)

    def __iter__(self) -> Iterator[_T]:
        return iter(self._items)

    def __contains__(self, value: object) -> bool:
        if not _can_hash(value):
            return value in _Index(self._items)
        return value in self._hashed or bool(self._others) and value in _Index(self._others)

    def _finder(self) -> Callable[[object], bool]:
        """What says whether an item is in this set, for asking about many.

        The index of what can't be found by its hash isn't kept, since such items can change.
        """
        index: list = []

        def has(value: object) -> bool:
            if _can_hash(value):
                if value in self._hashed:
                    return True
                if not self._others:
                    return False
            if not index:
                index.append(_Index(self._items))
            return value in index[0]

        return has

    # The operators of collections.abc.Set ask a set of Python's about each item, which raises for one that can't be hashed, and look for those here one by one. So they are all written again.

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, collections.abc.Set):
            return NotImplemented
        if len(self) != len(other):
            return False
        # Each item is compared or keyed once, or sets inside of sets would take twice as long for each level.
        if not self._others:
            if type(other) in (set, frozenset):
                return self._hashed == other
            if isinstance(other, NSSet) and not other._others:
                return self._hashed == other._hashed
        try:
            return _key(self) == _key(other)
        except TypeError:
            # an item has no key, so each is looked for, both ways as two items of one can be equal to one item of the other
            return all(map(_lookup(other), self._items)) and all(map(self._finder(), other))

    def __le__(self, other: object) -> bool:
        if not isinstance(other, collections.abc.Set):
            return NotImplemented
        return len(self) <= len(other) and all(map(_lookup(other), self._items))

    def __ge__(self, other: object) -> bool:
        if not isinstance(other, collections.abc.Set):
            return NotImplemented
        return len(self) >= len(other) and all(map(self._finder(), other))

    def __and__(self, other: Iterable) -> NSSet:
        if not isinstance(other, collections.abc.Iterable):
            return NotImplemented
        return NSSet(filter(self._finder(), other))

    def __sub__(self, other: Iterable) -> NSSet:
        if not isinstance(other, collections.abc.Set):
            if not isinstance(other, collections.abc.Iterable):
                return NotImplemented
            other = NSSet(other)
        return NSSet(itertools.filterfalse(_lookup(other), self._items))

    def __rsub__(self, other: Iterable) -> NSSet:
        if not isinstance(other, collections.abc.Iterable):
            return NotImplemented
        return NSSet(itertools.filterfalse(self._finder(), other))

    def __xor__(self, other: Iterable) -> NSSet:
        if not isinstance(other, collections.abc.Set):
            if not isinstance(other, collections.abc.Iterable):
                return NotImplemented
            other = NSSet(other)
        return NSSet(itertools.chain(self - other, self.__rsub__(other)))

    __rand__ = __and__
    __rxor__ = __xor__

    def isdisjoint(self, other: Iterable) -> bool:
        return not any(map(self._finder(), other))

    def __hash__(self) -> int:
        if self._others:
            raise TypeError("moof: an NSSet with an item that can't be hashed can't be hashed")
        if self._hash is None:
            object.__setattr__(self, "_hash", hash(frozenset(self._items)))
        return self._hash

    def __repr__(self) -> str:
        return "%s([%s])" % (type(self).__name__, ", ".join(map(repr, self._items)))

    def __copy__(self) -> NSSet:
        return self

    def __reduce__(self) -> tuple[Any, ...]:
        return _load_set, (type(self), list(self._items))


class _Index:
    """Items to look for, without going through all of them. Each is kept by a key that can be hashed and is the same for equal ones."""

    __slots__ = ("_keyed", "_others")

    def __init__(self, items: Iterable = ()) -> None:
        self._keyed: dict = {}
        # those that have no key, such as an object of a class that has == and no hash
        self._others: list = []
        for item in items:
            self.add(item)

    def add(self, item: object) -> None:
        try:
            self._keyed.setdefault(_key(item), item)
        except TypeError:
            self._others.append(item)

    def __contains__(self, value: object) -> bool:
        try:
            key = _key(value)
        except TypeError:
            return value in self._others or any(value == item for item in self._keyed.values())
        return key in self._keyed or value in self._others


def _key(value: object) -> object:
    """Something that can be hashed, and is equal for two values if they are. Raises TypeError for a value that there is none for."""
    if isinstance(value, NSSet):
        keys = frozenset(map(_key, value._items))
        # A frozenset is equal to it, unless two of its items are one to Python.
        return keys if len(keys) == len(value._items) else (_key, "NSSet", len(value._items), keys)
    if isinstance(value, (set, frozenset)):
        return frozenset(map(_key, value))
    # a tuple can have a set in it, so its items have keys of their own
    if isinstance(value, tuple) and type(value).__eq__ is tuple.__eq__:
        return tuple(map(_key, value))
    if _can_hash(value):
        return value
    if isinstance(value, dict) and type(value).__eq__ is dict.__eq__:
        return _key, "dict", frozenset((k, _key(v)) for k, v in value.items())
    if isinstance(value, list) and type(value).__eq__ is list.__eq__:
        return _key, "list", tuple(map(_key, value))
    if isinstance(value, bytearray):
        return bytes(value)
    if isinstance(value, collections.abc.Set):
        return frozenset(map(_key, value))
    raise TypeError("moof: no key for a %s" % type(value).__name__)


def _load_set(cls: type, items: list) -> NSSet:
    """Unpickles a set. Stored pickles refer to this function by name, so it keeps its name and arguments."""
    return cls._of(items)


def _can_hash(value: object) -> bool:
    # asked first, since a set looks a set up as a frozenset and then can't hold it
    try:
        hash(value)
    except TypeError:
        return False
    return True


def _has(container: AbstractSet, item: object) -> bool:
    try:
        return item in container
    except TypeError:
        # it can't be hashed, so a set of Python's can't have it
        return False


def _lookup(container: AbstractSet) -> Callable[[object], bool]:
    """What says whether an item is in a set, for asking about many."""
    return container._finder() if isinstance(container, NSSet) else functools.partial(_has, container)
