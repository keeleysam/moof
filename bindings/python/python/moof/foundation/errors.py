"""The exceptions of moof.foundation. A value that can't be encoded is a TypeError, ValueError or OverflowError instead."""

from __future__ import annotations

from typing import TYPE_CHECKING, Any, Optional, Union

from ._codes import ErrorCode

if TYPE_CHECKING:
    from . import PredicateWarning


class FoundationError(ValueError):
    """An error the library reports, such as for a pattern that isn't a regular expression, a range outside of a string or a format that doesn't parse.

    `code` is an ErrorCode, or a plain str for a code this version doesn't list. `phase` says where it happened, if the library says, and `values` has the parts of the message by name.
    """

    def __init__(self, code: Union[ErrorCode, str], message: str, phase: Optional[str] = None, values: Optional[dict] = None) -> None:
        super().__init__(message)
        self.code = code
        self.message = message
        self.phase = phase
        self.values = values or {}

    def __reduce__(self) -> tuple[Any, ...]:
        # An exception is otherwise rebuilt from its args, which hold the message alone.
        return type(self), (self.code, self.message, self.phase, self.values), self.__dict__


class PredicateError(FoundationError):
    """An error the library reports for a predicate.

    `position` is set for some parse errors, and `warnings` are those of the call that failed.
    """

    def __init__(
        self,
        code: Union[ErrorCode, str],
        message: str,
        phase: Optional[str] = None,
        position: Optional[int] = None,
        warnings: tuple[PredicateWarning, ...] = (),
        values: Optional[dict] = None,
    ) -> None:
        super().__init__(code, message, phase, values)
        self.position = position
        self.warnings = warnings

    def __reduce__(self) -> tuple[Any, ...]:
        return type(self), (self.code, self.message, self.phase, self.position, self.warnings, self.values), self.__dict__


class PredicateParseError(PredicateError):
    """A predicate that couldn't be made or read, or a request the library refuses, when evaluating too: the phase is "request", "release" or "parse".

    `position` is the offset into the format in code points, as parse_predicate() counts it, or None.
    """


class PredicateEvaluationError(PredicateError):
    """A predicate that couldn't answer: the phase is "evaluate"."""
