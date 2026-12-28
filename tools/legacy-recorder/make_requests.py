"""
make_requests.py OUT.plist QUESTIONS.ndjson...

Builds the recorder's input. A line of QUESTIONS.ndjson is a question as `spec-tool questions` and make_extra.py write it: {"id", "request"}, where request is the text of a request of spec/foundation/wire.md, with "substitute" and "equal" as the recorder takes them. A request can have a "view" in place of a format, and "other" or "other_format" to compare it with, or an "expression", as tools/compare-apple has them. A predicate with a variable is always asked about after substitution, too.

Values become those of a property list: a real is a float, a date a date, data is data, null is {"$nil-marker": true} and {"set": [...]} is {"$set": [...]}. The recorder makes some values that a request of this library can't have, which are {"float": "0.1"}, {"decimal": "0.1"} for an NSDecimalNumber, and {"utf16": "d83d"} for a string by its UTF-16 units. A question with a value that a property list can't hold is left out and counted, such as a date with nanoseconds or in the year 0, and so is one whose expression has now() or random(), since it gives something else every time.

Run with python3 -I.
"""
import base64
import datetime
import json
import plistlib
import re
import sys


class CantHold(Exception):
    pass


def text(s):
    try:
        s.encode("utf-8")
    except UnicodeEncodeError:
        raise CantHold("half of a surrogate pair")
    return s


def value(v):
    if v is None:
        return {"$nil-marker": True}
    if isinstance(v, str):
        return text(v)
    if isinstance(v, list):
        return [value(x) for x in v]
    if not isinstance(v, dict):
        return v
    ((tag, x),) = v.items()
    if tag == "dictionary":
        return {text(k): value(y) for k, y in x.items()}
    if tag == "real":
        # plistlib writes a 0.0 and a -0.0 as one object, whichever comes first
        return {"$double": "-0"} if float(x) == 0 and x.startswith("-") else float(x)
    if tag == "data":
        return base64.b64decode(x)
    if tag == "set":
        return {"$set": [value(y) for y in x]}
    if tag in ("float", "decimal", "utf16"):
        return {"$" + tag: x}
    if tag == "date":
        m = re.fullmatch(r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(\.\d{1,6})?0*Z", x)
        if not m or x.startswith("0000"):
            raise CantHold("a date")
        return datetime.datetime.fromisoformat(m[1] + (m[2] or ".").ljust(7, "0"))
    raise ValueError("unknown tag %r" % tag)


def node(of):
    ((kind, fields),) = of.items()
    if kind == "unnamed":
        raise CantHold("an expression without a constructor")
    # a key can be missing in a property list, but not null
    return {kind: {k: value(v) if k == "constant_value" else text(v) if isinstance(v, str) else v for k, v in fields.items() if v is not None or k == "constant_value"}}


def view(v):
    if v["root"] != len(v["nodes"]) - 1:
        raise ValueError("the root isn't the last node")
    return {"nodes": [node(n) for n in v["nodes"]]}


def request(q):
    r = json.loads(q["request"])
    out = {"id": q["id"]}
    if "view" in r:
        out["view"] = view(r["view"])
        variable = any("variable" in n for n in r["view"]["nodes"])
    else:
        kind = "expression" if "expression" in r else "format"
        out[kind] = text(r[kind])
        variable = kind == "format" and "$" in r["format"]
        if kind == "expression" and re.search(r"\b(now|random)\b", r["expression"]):
            raise CantHold("an expression with another value every time")
    if r.get("arguments"):
        out["arguments"] = [{"$keypath": text(a["keypath"])} if "keypath" in a else value(a["value"]) for a in r["arguments"]]
    if r.get("variables") is not None:
        out["variables"] = {text(k): value(v) for k, v in r["variables"].items()}
    if r.get("object") is not None:
        out["object"] = value(r["object"])
    if q.get("substitute") or variable:
        out["substitute"] = True
    if "other" in r:
        out["other"] = view(r["other"])
    if "equal" in q or "other_format" in r:
        out["equal"] = q["equal"] if "equal" in q else r["other_format"]
    return out


def main():
    requests, left_out, seen = [], {}, set()
    for path in sys.argv[2:]:
        for line in open(path, encoding="utf-8"):
            if not line.strip():
                continue
            q = json.loads(line)
            if q["id"] in seen or not re.fullmatch(r"[A-Za-z0-9:.-]{1,80}", q["id"]):
                raise ValueError("an id twice, or one the recorder can't write: %s" % q["id"])
            seen.add(q["id"])
            try:
                requests.append(request(q))
            except CantHold as e:
                left_out[q["id"]] = str(e)
    with open(sys.argv[1], "wb") as f:
        plistlib.dump({"requests": requests}, f, fmt=plistlib.FMT_BINARY)
    print("%d requests, %d left out" % (len(requests), len(left_out)))
    for i, why in left_out.items():
        print("  %s: %s" % (i, why))


if __name__ == "__main__":
    main()
