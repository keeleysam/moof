"""system.compareVersions of Installer JS, the JavaScript in a distribution package of macOS."""

from __future__ import annotations

import json

from . import _bridge

__all__ = ["compare_versions"]


def compare_versions(a: str, b: str) -> int:
    """Compares two version strings as system.compareVersions does: -1 if a comes before b, 0 if they are the same and 1 if a comes after b.

    The rules are not those of NSNumericSearch: docs/comparing-strings.md shows some of the differences.
    """
    for name, value in (("a", a), ("b", b)):
        if not isinstance(value, str):
            raise TypeError("moof: %s must be a str, not %s" % (name, type(value).__name__))
    try:
        request = json.dumps({"a": a, "b": b}, ensure_ascii=False)
        response = json.loads(_bridge.call_json("installerjs_compare_versions", request))
    except UnicodeEncodeError:
        raise ValueError("moof: string is not valid UTF-8 (it holds a lone surrogate)") from None
    error = response.get("error")
    if error is not None:
        raise RuntimeError("moof: " + error["message"])
    return response["result"]
