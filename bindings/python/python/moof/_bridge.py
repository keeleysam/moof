"""The calls into the native library that evaluating and parsing make, through its plain C functions (rust/ffi-python/src/bridge.rs).

They do what the UniFFI functions of the same names do, for a fifth of the cost of a short call. The library is the one UniFFI has loaded, by ctypes.CDLL, which lets other threads run during a call. A PyDLL doesn't, and isn't any faster.
"""

import ctypes
from typing import Any

from ._native.moof import _UniffiLib

_LENGTH = ctypes.POINTER(ctypes.c_size_t)
_TEXT = (ctypes.c_char_p, ctypes.c_size_t)


def _function(name: str, arguments: tuple, result: Any) -> Any:
    # Indexing makes a function object of its own, so UniFFI's are left as they are.
    function = _UniffiLib[name]
    function.argtypes = arguments
    function.restype = result
    return function


_parse = _function("moof_parse_json", (*_TEXT, _LENGTH), ctypes.c_void_p)
_evaluate = _function("moof_evaluate_json", (*_TEXT, _LENGTH), ctypes.c_void_p)
_call = _function("moof_call_json", (*_TEXT, *_TEXT, _LENGTH), ctypes.c_void_p)
_free = _function("moof_free", (ctypes.c_void_p, ctypes.c_size_t), None)


def _answer(function: Any, *arguments: Any) -> str:
    length = ctypes.c_size_t()
    answer = function(*arguments, ctypes.byref(length))
    if answer is None:
        raise RuntimeError("moof: the native library stopped the call")
    # An interrupt that arrives between the call and the try can leak this one answer.
    try:
        return ctypes.string_at(answer, length.value).decode("utf-8")
    finally:
        _free(answer, length)


def parse_json(request: str) -> str:
    text = request.encode("utf-8")
    return _answer(_parse, text, len(text))


def evaluate_json(request: str) -> str:
    text = request.encode("utf-8")
    return _answer(_evaluate, text, len(text))


def call_json(op: str, request: str) -> str:
    name, text = op.encode("utf-8"), request.encode("utf-8")
    return _answer(_call, name, len(name), text, len(text))
