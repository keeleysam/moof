"""
make_expressions.py > less-common.ndjson

Questions for the recorder about sets and the less common expressions: UNION, INTERSECT and MINUS, the operators of a key path that join collections, TERNARY, subscripts that are expressions, the bitwise operators between numbers, ANYKEY and :=. Each is asked as a format and, where there is a constructor, as a view. An id has a number where the list it comes from has one, so add at the end of a list.

Run with python3 -I.
"""
import itertools
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from make_texts import FALSE, SELF, TRUE, aggregate, both, compare, constant, either, flat, function, key, negate, of, sets, subquery, variable  # noqa: E402

DAY = {"date": "2020-07-01T00:00:00Z"}


def members(*items):
    return {"set": list(items)}


def used(given, text, name):
    """What a question names of an object or of its variables, so that a set that nothing asks about isn't in it."""
    return {k: v for k, v in given.items() if re.search(name % re.escape(k), text)}


def without_sets(value, text):
    """A value whose dictionaries only have the sets that the question names."""
    if isinstance(value, list):
        return [without_sets(v, text) for v in value]
    if isinstance(value, dict):
        named = lambda k, v: not (isinstance(v, dict) and "set" in v) or re.search(r"\b%s\b" % re.escape(k), text)
        return {"dictionary": {k: without_sets(v, text) for k, v in value["dictionary"].items() if named(k, v)}} if "dictionary" in value else {k: without_sets(v, text) for k, v in value.items()}
    return value


def ask(name, view=None, other=None, equal=None, **request):
    parts = {**({"view": flat(view)} if view else {}), **({"other": flat(other)} if other else {}), **request}
    text = " ".join([json.dumps([v for k, v in parts.items() if k not in ("object", "variables")]), equal or ""])
    # SELF has all of the object, and so has a self that isn't quoted
    if isinstance(parts.get("object"), dict) and "dictionary" in parts["object"] and "evaluated_object" not in text and not re.search(r"(?<![#'])\bself\b", text, re.IGNORECASE):
        parts["object"] = without_sets({"dictionary": used(parts["object"]["dictionary"], text, r"\b%s\b")}, text)
    # the exception for a variable that isn't given has the others
    if parts.get("variables") and "view" not in parts and set(re.findall(r"\$(\w+)", text)) <= set(parts["variables"]):
        parts["variables"] = used(parts["variables"], text, r"\$%s\b")
    return {"id": name, "request": json.dumps(parts), **({"equal": equal} if equal else {})}


INFIX = {"and": ("&", "bitwiseAnd:with:"), "or": ("|", "bitwiseOr:with:"), "xor": ("^", "bitwiseXor:with:"), "left": ("<<", "leftshift:by:"), "right": (">>", "rightshift:by:")}
OTHERS = {"plus": ("+", "add:to:"), "minus": ("-", "from:subtract:"), "times": ("*", "multiply:by:"), "over": ("/", "divide:by:"), "power": ("**", "raise:toPower:")}
NUMBERS = of(a=6, b=3, c=2, d={"real": "2.5"}, t="abc", l=[4, 5, 6, 7], s=members(1, 2), z=None, n=of(k=5))
OPERANDS = [6, 3, 0, -5, 1, 63, 64, 2**31, 2**63 - 1, -(2**63), {"real": "2.5"}, {"real": "-2.5"}, {"real": "1e20"}, {"real": "NaN"}, "6", "abc", True, None, DAY, [6], members(6)]
FORMATS = [
    "a & b", "a | b", "(a & b)", "a & b == 2", "2 == a & b", "a & b != 2", "a & b < c", "c < a & b", "a & b > c", "a & b >= 2 AND a | b == 7", "a | b == 7 OR a ^ b == 0", "a << 1 < b", "b < a << 1", "a >> 1 > c", "c > a >> 1", "a >> 1 >= b", "a << 1 <= b", "a & b IN {2}", "6 IN {a | b, a & a}", "{a | b, 1} CONTAINS 7",
    "a & b BETWEEN {1, 3}", "2 BETWEEN {a & 1, a | 1}", "NOT a & b == 2", "!a & b == 2", "NOT (a & b == 2)", "(a & b == 2)", "a & (b == 2)", "a & b = 2", "a & b == b & c", "a & b == 2 && c == 2", "a | b == 7 || c == 3", "a &b == 2", "a& b == 2", "a&b == 2", "a|b == 7", "a^b == 5", "a<<1 == 12", "a>>1 == 3", "~ a == -7", "~a == -7", "~a = -7",
    "a & & b == 2", "a < < 1 == 12", "a > > 1 == 3", "a & == 2", "& a == 2", "a ~ b == 2", "a ~b == 2", "a &~ b == 4", "a & ~b == 4", "a !& b == 2", "a <<< 1 == 2", "a << -1 == 3", "a & -b == 4", "-a & b == 2", "- (a & b) == -2", "a - b & 1 == 1", "a -b & 1 == 1", "~~a == 6", "~-a == 5", "-~a == 7", "~(a & b) == -3", "~(a) == -7", "~6 == -7", "~l[0] == -5", "~n.k == -6",
    "~abs:(a) == -7", "~{1} == 1", "~'6' == -7", "~YES == -2", "~nil == nil", "~d == -3", "~a & b == 1", "a & b & c == 2", "a | b | c == 7", "a ^ b ^ c == 7", "a << 1 << 1 == 24", "a >> 1 >> 1 == 1", "(a | b) & c == 2", "a | (b & c) == 6", "a & (b | c) == 2", "a ** (b & c) == 36", "(a & b) * c == 4", "(a & b) + (a | b) == 9", "1 + (a & b) == 3",
    "l[a & 1] == 4", "l[a >> 1] == 7", "l[b & c].x == nil", "abs:(a & b) == 2", "max:({a & b, a | b}) == 7", "CAST(a & b, 'NSString') == '2'", "$v & b == 2", "a & $v == 6", "$v & $v == 6", "ANY l & 1 == 1", "l & 1 == 1", "SUBQUERY(l, $i, $i & 1 == 1).@count == 2", "TERNARY(a & 1 == 1, 'odd', 'even') == 'even'", "SELF & 1 == 1", "a & b LIKE '2'", "a & YES == 0", "a & 0x3 == 2", "a & 3.0 == 2",
    "a & 3 == 2 AND TRUEPREDICATE", "a & TRUEPREDICATE", "a.@count & 1 == 1", "s UNION l & 1 == 1", "a and b == 2", "a AND b == 2", "a or b == 2", "a xor b == 5",
]


# one release reads `a & b` and `a | b` without a comparison, as a predicate
ALONE = [
    "a & c", "a & 1", "a & 0", "a & 6", "3 & 4", "a | 0", "0 | 0", "0 | b", "a ^ b", "a << b", "a >> b", "~a", "a ^ a", "d & 2", "2 & d", "t & 1", "1 & t", "t & t", "t | t", "'' | ''", "z & 1", "1 & z", "z | z", "nope & 1", "nope | 1", "l & 4", "4 & l", "ANY l & 1", "ALL l & 4", "NONE l & 8", "ANY l | 0", "s & 1", "TRUEPREDICATE & 1", "YES & YES", "YES & NO", "YES | NO", "NO | NO",
    "a &[c] b", "NOT a & b", "NOT a & 1", "NOT (a & 1)", "a & b AND TRUEPREDICATE", "a & 1 OR a & b", "a & b & c", "a & (b & c)", "a + 1 & 1", "a & b + 1", "a & b | c", "-1 & 1", "-1 | -1", "a & $v", "$v & 1", "SELF & 1", "a & b == 1", "a == b & 1", "a & nil", "nil & nil", "1.5 & 1", "a&b", "a &b",
]


def infix():
    every = {**INFIX, **OTHERS}
    for one, (sign, name) in INFIX.items():
        for i, x in enumerate(OPERANDS):
            for j, y in enumerate([3, 1, 64, -1, {"real": "1.5"}, "3", None]):
                yield ask("infix:value:%s:%d:%d" % (one, i, j), expression="$x %s $y" % sign, variables={"x": x, "y": y})
        yield ask("infix:constant:" + one, expression="6 %s 3" % sign)
        yield ask("infix:argument:" + one, format="%%@ %s %%@ == 2" % sign, arguments=[{"value": 6}, {"value": 3}])
        yield ask("infix:key-argument:" + one, format="%%K %s %%K == 2" % sign, arguments=[{"keypath": "a"}, {"keypath": "b"}], object=NUMBERS)
        yield ask("infix:equal:" + one, format="a %s b == 2" % sign, equal="%s(a, b) == 2" % name, object=NUMBERS)
        yield ask("infix:equal-swapped:" + one, format="a %s b == 2" % sign, equal="b %s a == 2" % sign, object=NUMBERS)
        yield ask("infix:made:" + one, compare(function(name, key("a"), key("b")), constant(2)), object=NUMBERS, other_format="a %s b == 2" % sign)
    for i, x in enumerate(OPERANDS):
        yield ask("infix:value:not:%d" % i, expression="~$x", variables={"x": x})
    # what comes first of two, and the parentheses in the text
    for (one, (first, f)), (two, (second, g)) in itertools.product(every.items(), every.items()):
        if one in INFIX or two in INFIX:
            yield ask("infix:two:%s:%s" % (one, two), expression="a %s b %s c" % (first, second), object=NUMBERS)
            yield ask("infix:right:%s:%s" % (one, two), expression="a %s (b %s c)" % (first, second), object=NUMBERS)
            yield ask("infix:made-left:%s:%s" % (one, two), compare(function(g, function(f, key("a"), key("b")), key("c")), constant(2)), object=NUMBERS)
            yield ask("infix:made-right:%s:%s" % (one, two), compare(function(f, key("a"), function(g, key("b"), key("c"))), constant(2)), object=NUMBERS)
    invert, minus = "onesComplement:", "from:subtract:"
    for one, (sign, name) in every.items():
        for i, form in enumerate(["~a %s b", "a %s ~b", "~(a %s b)", "-a %s b", "a %s -b", "-~a %s b", "~-a %s b"]):
            yield ask("infix:sign:%d:%s" % (i, one), expression=form % sign, object=NUMBERS)
        a, b = key("a"), key("b")
        for i, e in enumerate([function(name, function(invert, a), b), function(name, a, function(invert, b)), function(invert, function(name, a, b)), function(name, function(minus, constant(0), a), b), function(name, a, function(minus, constant(0), b))]):
            yield ask("infix:made-sign:%d:%s" % (i, one), compare(e, constant(2)), object=NUMBERS)
    for i, f in enumerate(FORMATS):
        yield ask("infix:format:%d" % i, format=f, object=NUMBERS, variables={"v": 6})

    for i, f in enumerate(ALONE):
        yield ask("infix:alone:%d" % i, format=f, object=NUMBERS, variables={"v": 6})


# sets and what they are compared with, where it can go wrong: order, items that are equal and of another type, null, and collections in one another
VALUES = [
    members(1, 2, 3), members(3, 2, 1), [1, 2, 3], [3, 2, 1], [1, 2, 2, 3], members(1, 2), members(), [], members({"real": "1"}, 2, 3), members(True, 2, 3), members({"decimal": "1"}, 2, 3), members({"float": "1"}, 2, 3), members(None), [None], None, members("a", "b"), members("A", "b"), ["a", "b"], members(members(1, 2)), members([1, 2]), [members(1, 2)],
    members([2, 1]), members(of(k=1)), members(of(k={"real": "1"})), of(k=1), of(a=members(1)), of(a=[1]), 1, "a", members(DAY), members({"data": "YWJj"}), members(1), members(True), members({"real": "0"}, 1), members({"real": "-0"}, 1), members({"real": "NaN"}), members(2**53 + 1), members({"real": "9007199254740992"}),
]
# the first of equal ones is what a set keeps
EQUAL = [[1, {"real": "1"}, True], [{"real": "1"}, True, 1], [True, 1, {"real": "1"}], [{"decimal": "1"}, 1], [1, {"decimal": "1.0"}], [{"float": "1"}, 1], [0, False], [False, {"real": "0"}], [{"real": "0"}, {"real": "-0"}], [{"real": "-0"}, {"real": "0"}], [{"real": "NaN"}, {"real": "NaN"}], ["a", "a"], ["\u00e9", "e\u0301"], [[1], [{"real": "1"}]],
    [[1], [True]], [of(k=1), of(k=True)], [members(1), members(True)], [None, None], [DAY, DAY], [2**53 + 1, {"real": "9007199254740992"}], [{"float": "0.1"}, {"real": "0.1"}], [{"decimal": "0.1"}, {"real": "0.1"}]]
SETS = of(
    s=members(1, 2, 3), l=[1, 2, 3], one=members(5), e=members(), x=members(None), t=members("abc", "abd"), n=members(1, None), m=members(members(1, 2), members(3)), y=members([1, 2], [3]), z=None, a=1, w="abc", big=members(*range(1, 21)), mixed=members(1, "a"),
    p=members(of(k=1, j="a", l=[1, 2]), of(k=1, j="b", l=[2]), of(k=2, j="a", l=[])), q=members(of(k=1), of(j=1)), only=members(of(k=7, l=[8, 9], s=members(8))), o=members(of(k=1), of(k={"real": "1"}, j=1), of(k=True, j=2)),
)
SET_FORMATS = [
    "ANY s == 1", "ANY s == 4", "ALL s > 0", "ALL s > 1", "SOME s > 2", "NONE s == 4", "NONE s == 1", "ANY s > 2 AND ALL s < 4", "ANY e == 1", "ALL e == 1", "NONE e == 1", "ANY x == nil", "ANY n == nil", "ALL n == 1", "ANY s IN l", "ALL s IN l", "ANY s IN {3, 4}", "ANY t LIKE 'ab*'", "ALL t BEGINSWITH 'ab'", "ANY t ==[c] 'ABC'", "ANY t MATCHES 'ab.'", "ANY s BETWEEN {3, 5}",
    "ANY s != 1", "ANY z == 1", "ANY m == {1, 2}", "ANY m CONTAINS 1", "ANY y == {1, 2}", "ANY y CONTAINS 3", "ALL m CONTAINS 3", "ANY s == s", "ANY s IN s", "ANY p.k == 2", "ALL p.k == 1", "ANY p.j == 'b'", "ANY p.zz == nil", "ANY q.k == nil", "ANY q.k == 1", "ALL q.k == 1", "ANY o.j == nil",
    "1 IN s", "4 IN s", "1.0 IN s", "YES IN s", "'1' IN s", "nil IN s", "nil IN n", "nil IN x", "nil IN e", "NULL IN n", "$null IN n", "s CONTAINS 1", "s CONTAINS 4", "s CONTAINS nil", "n CONTAINS nil", "s CONTAINS s", "s IN s", "s IN m", "{1, 2} IN m", "m CONTAINS {1, 2}", "y CONTAINS {1, 2}", "{1, 2} IN y", "l IN s", "s IN l", "l CONTAINS s", "s IN {s}", "s IN {l}", "l IN {s}", "{s} CONTAINS s", "'abc' IN t", "'ABC' IN[c] t",
    "t CONTAINS[c] 'ABC'", "t CONTAINS 'ab'", "'ab' IN t", "w IN t", "1 IN e",
    "s == l", "l == s", "s == s", "s != l", "s == {1, 2, 3}", "{1, 2, 3} == s", "s == {3, 1, 2}", "e == {}", "{} == e", "e == nil", "s == nil", "nil == s", "x == nil", "x == {nil}", "s == 1", "1 == s", "one == 5", "one == {5}", "s ==[c] s", "s ==[c] l", "s < l", "s < s", "s > 1", "s >= s", "s <= s", "1 < s", "s LIKE '1'", "s MATCHES '1'", "s BEGINSWITH 1", "s ENDSWITH 1", "s BEGINSWITH 'a'", "'a' BEGINSWITH s",
    "2 BETWEEN s", "s BETWEEN {1, 2}", "s BETWEEN {s, s}", "5 BETWEEN one", "s = l", "m == m", "s == $s", "$s == s", "s == $l", "$l == s", "l == $l", "s == %@", "l == %@", "%@ == s", "1 IN %@", "%@ CONTAINS 1", "%@ CONTAINS s", "s IN %@",
]
SET_EXPRESSIONS = [
    "s", "e", "one", "$s", "$one", "m", "y", "n", "x", "big", "t", "mixed", "s.@count", "e.@count", "x.@count", "s.@sum.self", "s.@avg.self", "s.@min.self", "s.@max.self", "e.@sum.self", "e.@avg.self", "e.@max.self", "p.@sum.k", "p.@avg.k", "p.@min.j", "p.@max.k", "q.@sum.k", "q.@count", "p.k", "p.j", "p.l", "p.l.@count", "p.@count", "q.k", "q.j", "q.zz", "only.k", "only.l", "only.s", "only.s.self", "o.k", "o.j", "e.k",
    "s.k", "t.length", "t.uppercaseString", "m.@count", "m.self", "one.self", "one.stringValue", "one.intValue", "s.intValue", "s.count", "one.count", "one.anyObject", "one.allObjects", "one.description", "e.description", "one.length", "one.nope", "s.hash", "one.class", "e.anyObject", "one.@allObjects", "one.@count.self", "p.k.@count", "p.k.@sum.self", "o.k.@count", "p.@sum.l", "p.l.@sum.self", "m.@sum.self", "y.@max.self",
    "count:(s)", "sum:(s)", "min:(s)", "max:(s)", "average:(s)", "median:(s)", "mode:(s)", "stddev:(s)", "count:(e)", "sum:(e)", "min:(e)", "max:(e)", "average:(e)", "count:(n)", "sum:(n)", "count:(m)", "count:($s)", "sum:({s})", "sum:({one, one})", "max:({s, l})", "count:({s})", "count:(p.k)", "sum:(p.k)", "sum:(o.k)", "abs:(one)", "abs:(s)", "sqrt:(one)", "uppercase:(t)", "length:(s)", "length:(one)", "add:to:(one, 1)", "one + 1", "s + s",
    "s - l", "-one", "one * 2", "CAST(one, 'NSString')", "CAST(e, 'NSString')", "CAST(one, 'NSNumber')", "CAST(one, 'NSArray')", "CAST(one, 'NSSet')", "CAST(l, 'NSSet')", "CAST(l, 'NSString')", "CAST(one, 'NSDate')", "noindex:(s)", "first:(s)",
    "s[0]", "s[1]", "s[3]", "one[0]", "one[1]", "e[0]", "s[FIRST]", "s[LAST]", "s[SIZE]", "one[FIRST]", "one[LAST]", "one[SIZE]", "e[FIRST]", "e[LAST]", "e[SIZE]", "s['k']", "one['self']", "one['@count']", "one['count']", "only['k']", "only['nope']", "$s[0]", "$s[SIZE]", "$one[FIRST]", "$one[LAST]", "s[-1]", "s[a]", "x[FIRST]", "x[0]", "p[FIRST].k", "only[FIRST].k", "only[0]", "one[5]", "one[nil]", "one['5']",
    "SUBQUERY(s, $i, $i > 1)", "SUBQUERY(s, $i, $i > 5)", "SUBQUERY(s, $i, $i > 1).@count", "SUBQUERY(e, $i, $i > 1)", "SUBQUERY(one, $i, $i > 1)", "SUBQUERY(one, $i, $i > 1)[0]", "SUBQUERY(one, $i, $i > 1)[FIRST]", "SUBQUERY(p, $i, $i.k == 1).j", "SUBQUERY(p, $i, $i.k == 1).@count", "SUBQUERY(only, $i, ANY $i.l == 8)", "SUBQUERY($one, $i, $i > 1)", "SUBQUERY(m, $i, 3 IN $i)", "SUBQUERY(x, $i, $i == nil)", "SUBQUERY(n, $i, $i == nil)",
    "SUBQUERY(p, $i, SUBQUERY($i.l, $j, $j == 2).@count > 0).@count", "SUBQUERY(only, $i, $i.k == 7).l", "{s, 1}", "{one}", "{s}[0]", "{one, l}", "FUNCTION(one, 'anyObject')", "FUNCTION(one, 'valueForKeyPath:', '@count')", "TERNARY(1 IN s, one, l)", "TERNARY(one == one, one, l)",
]


def set_values():
    for (i, x), (j, y) in itertools.product(enumerate(VALUES), enumerate(VALUES)):
        if any(isinstance(v, dict) and "set" in json.dumps(v) for v in [x, y]):
            for name, form in [("equal", "$x == $y"), ("in", "$x IN $y")]:
                yield ask("set:%s:%d:%d" % (name, i, j), format=form, variables={"x": x, "y": y})
            if i <= j:
                yield ask("set:is-equal:%d:%d" % (i, j), compare(key("a"), constant(x)), compare(key("a"), constant(y)), object=of(a=x))
    for i, v in enumerate(VALUES):
        yield ask("set:value:%d" % i, expression="$x", variables={"x": v})
        yield ask("set:argument:%d" % i, format="a == %@", arguments=[{"value": v}], object=of(a=v))
        yield ask("set:not-equal:%d" % i, format="$x != $y", variables={"x": v, "y": members(1, 2, 3)})
        yield ask("set:contains:%d" % i, format="$y CONTAINS $x", variables={"x": v, "y": members(1, "a", None, members(1, 2), [1, 2], of(k=1))})
        yield ask("set:any:%d" % i, format="ANY $x == 1", variables={"x": v})
        yield ask("set:all:%d" % i, format="ALL $x == 1", variables={"x": v})
        yield ask("set:count:%d" % i, expression="$x.@count", variables={"x": v})
        yield ask("set:in-aggregate:%d" % i, format="$x IN {$y, 9}", variables={"x": v, "y": members(1, 2, 3)})
    for i, items in enumerate(EQUAL):
        for name, form in [("value", "$x"), ("count", "$x.@count"), ("union", "$y UNION $x"), ("union-list", "$y UNION $l"), ("list-union", "$l UNION $y"), ("distinct", "$l.@distinctUnionOfObjects.#self"), ("self", "$x.#self"), ("union-both", "$first UNION $second"), ("intersect-both", "$first INTERSECT $second"), ("minus-both", "$first MINUS $second")]:
            yield ask("set:equal-items:%s:%d" % (name, i), expression=form, variables={"x": members(*items), "l": items, "y": members(), "first": members(items[0]), "second": members(items[1])})
    more = {"s": members(1, 2, 3), "l": [1, 2, 3], "one": members(5), "null": None}
    for i, f in enumerate(SET_FORMATS):
        yield ask("set:format:%d" % i, format=f, object=SETS, variables=more, **({"arguments": [{"value": members(1, 2, 3)}]} if "%@" in f else {}))
    for i, e in enumerate(SET_EXPRESSIONS):
        yield ask("set:expression:%d" % i, expression=e, object=SETS, variables=more)
    s = constant(members(1, 2))
    for i, p in enumerate([compare(s, s), compare(constant(1), s, 10), compare(s, constant(1), 99), compare(key("a"), s, 4, 2), compare(function("count:", s), constant(2)), compare(aggregate(s), constant(1)), compare(function("objectFrom:withIndex:", constant(members(5)), constant(0)), constant(5)), compare(subquery(s, "i", TRUE), constant(1)), negate(compare(s, constant([1, 2])))]):
        yield ask("set:made:%d" % i, p, object=of(a=members(1, 2)))


# the two sides of UNION, INTERSECT and MINUS
SIDES = of(
    s=members(1, 2), r=members(2, 3), l=[2, 1, 2], e=members(), f=[], d=of(k=2, j=4), w="abc", a=1, z=None, n=members(None, 1), v=[None, 2], g=members(members(1), 2), p=members(of(k=2), of(k=9)), x={"data": "YWJj"}, y=DAY, t=members("a", "B"), u=["A", "b"],
)
SIDE = ["s", "r", "l", "e", "f", "d", "w", "a", "z", "zz", "n", "v", "g", "x", "y", "{2, 3}", "{}", "{1, 1}", "nil", "1", "'abc'", "p.k", "$s", "$l", "s.@count", "SELF"]
SET_SIGNS = {"union": "UNION", "intersect": "INTERSECT", "minus": "MINUS"}
SIDE_FORMATS = [
    "s UNION r == %@", "%@ == s UNION r", "s UNION r == {1, 2, 3}", "s INTERSECT r == {2}", "s INTERSECT r == %@", "1 IN s UNION r", "3 IN s UNION r", "3 IN (s UNION r)", "s UNION r CONTAINS 3", "(s UNION r) CONTAINS 3", "s MINUS r CONTAINS 2", "ANY s UNION r == 3", "ANY (s UNION r) == 3", "ALL s UNION r > 0", "ALL s MINUS r == 1", "NONE s INTERSECT r == 2", "s UNION r == r UNION s", "s UNION r != r UNION s", "s MINUS r == r MINUS s",
    "s UNION s == s", "s == s UNION s", "s UNION l == s", "l UNION s == s", "l UNION l == l", "l UNION l == s", "s UNION r IN {s UNION r}", "(s UNION r).@count == 3", "s UNION r.@count == 3", "count:(s UNION r) == 3", "sum:(s UNION r) == 6", "max:(l UNION r) == 3", "NOT s UNION r == s", "s UNION r == s OR r UNION s == r UNION s", "s UNION r < s", "s UNION r BETWEEN {1, 2}", "2 BETWEEN s UNION r", "s UNION r LIKE 'a'",
    "s union r == %@", "s Union r == %@", "s UNIONr == %@", "sUNION r == %@", "(s)UNION(r) == %@", "s UNION(r) == %@", "s UNION == %@", "UNION r == %@", "s UNION UNION r == %@", "s #UNION r == %@", "UNION == 1", "INTERSECT == 1", "MINUS == 1", "minus == 1", "#minus == 1", "s.union == 1", "s.#union == 1", "$union == 1", "s UNION r AND TRUEPREDICATE", "s UNION r", "s AND r == s", "'a' IN t UNION u", "'a' IN[c] t INTERSECT u", "%@ UNION r == %@",
    "s UNION %@ == %@", "SUBQUERY(s UNION r, $i, $i > 1).@count == 2", "SUBQUERY(s, $i, $i IN s MINUS r).@count == 1", "TERNARY(s UNION r == s, 1, 2) == 2", "s UNION r UNION {4} == %@", "$s UNION $l == s", "$s MINUS $s == %@",
]
SIDE_EXPRESSIONS = [
    "s UNION r UNION {4}", "s UNION (r UNION {4})", "s MINUS r UNION {2}", "s MINUS (r UNION {2})", "s UNION r MINUS {2}", "s UNION (r MINUS {2})", "s INTERSECT r UNION {4}", "s INTERSECT (r UNION {1})", "s UNION r INTERSECT {3}", "s UNION (r INTERSECT {3})", "s MINUS r MINUS {1}", "s MINUS (r MINUS {3})", "s MINUS r INTERSECT {1}", "s MINUS (r INTERSECT {1})", "s INTERSECT r MINUS {2}", "s INTERSECT (r MINUS {2})", "s INTERSECT r INTERSECT {2}",
    "(s UNION r)", "((s UNION r))", "(s) UNION (r)", "s UNION r + 1", "1 + s UNION r", "s UNION r[0]", "(s UNION r)[0]", "(s MINUS r)[0]", "(s MINUS r)[FIRST]", "(s UNION r)[SIZE]", "(s UNION p).k", "(p UNION p).k", "s UNION p.k", "(s UNION r).@sum.self", "(s UNION r).@count", "(l UNION f).@count", "s UNION r * 2", "2 * s UNION r", "s UNION -a", "-s UNION r", "s UNION a + 1", "s UNION {a + 1}", "s UNION {a, z}", "s UNION {nil}", "{nil} UNION s", "{a, 1.0} UNION {YES}",
    "{1.0} UNION s", "s UNION {1.0}", "s MINUS {1.0}", "s MINUS {YES}", "s INTERSECT {YES}", "{YES} INTERSECT s", "s INTERSECT {1.0, 2.0}", "l INTERSECT {1.0}", "l MINUS {2}", "l MINUS f", "f UNION l", "l INTERSECT l", "{l} UNION {l}", "{s} UNION {s}", "{s, l} UNION e", "t UNION u", "t INTERSECT u", "t MINUS u", "g UNION {s}", "abs:(s UNION r)", "count:(s UNION r)", "sum:(l UNION r)", "average:(l UNION r)", "CAST(s MINUS r, 'NSString')", "SUBQUERY(s UNION r, $i, $i > 1)", "SUBQUERY(l UNION f, $i, $i > 1)",
    "TERNARY(a == 1, s UNION r, l)", "{s UNION r, 1}", "{s UNION r}[0]", "s UNION TERNARY(a == 1, r, l)", "s UNION SUBQUERY(r, $i, $i > 2)", "$nope UNION s", "s UNION $nope", "s & r UNION e", "s UNION r & 1",
]


def set_operators():
    given = {"s": members(1, 7), "l": [7, 7]}
    for one, sign in SET_SIGNS.items():
        for (i, x), (j, y) in itertools.product(enumerate(SIDE), enumerate(SIDE)):
            yield ask("sides:%s:%d:%d" % (one, i, j), expression="%s %s %s" % (x, sign, y), object=SIDES, variables=given)
        for i, (x, y) in enumerate([(key("s"), key("r")), (key("l"), key("r")), (constant(members(1, 2)), constant(members(2, 3))), (constant([1, 2]), constant(members(2))), (aggregate(key("a"), constant(2)), key("s")), (variable("s"), key("s")), (constant(1), constant(2)), (constant(None), constant(None)), (SELF, key("s")), (function("add:to:", key("a"), constant(1)), key("s")), (sets("union_set", key("s"), key("r")), sets("minus_set", key("s"), key("r"))),
            (sets("minus_set", key("s"), key("r")), key("l")), (key("l"), sets("intersect_set", key("s"), key("r"))), ({"any_key": {}}, key("s")), (key("s"), {"any_key": {}})]):
            made = sets(one + "_set", x, y)
            wanted = {"union": members(1, 2, 3), "intersect": members(2), "minus": members(1)}[one]
            yield ask("sides:made:%s:%d" % (one, i), compare(made, constant(wanted)), compare(sets(one + "_set", y, x), constant(wanted)), object=SIDES, variables=given)
            yield ask("sides:made-in:%s:%d" % (one, i), compare(constant(1), made, 10), object=SIDES, variables=given)
        for two in SET_SIGNS:
            yield ask("sides:is-equal:%s:%s" % (one, two), format="s %s r == s" % sign, equal="s %s r == s" % SET_SIGNS[two], object=SIDES)
        yield ask("sides:is-equal-swapped:" + one, format="s %s r == s" % sign, equal="r %s s == s" % sign, object=SIDES)
        yield ask("sides:read-back:" + one, compare(sets(one + "_set", key("s"), key("r")), key("s")), object=SIDES, other_format="s %s r == s" % sign)
    for i, f in enumerate(SIDE_FORMATS):
        yield ask("sides:format:%d" % i, format=f, object=SIDES, variables=given, **({"arguments": [{"value": members(1, 2, 3)}] * f.count("%@")} if "%@" in f else {}))
    for i, e in enumerate(SIDE_EXPRESSIONS):
        yield ask("sides:expression:%d" % i, expression=e, object=SIDES, variables=given)


# the operators of a key path that join collections
JOIN = ["@unionOfObjects", "@distinctUnionOfObjects", "@unionOfArrays", "@distinctUnionOfArrays", "@unionOfSets", "@distinctUnionOfSets"]
JOINED = of(
    p=[of(k=1, l=[1, 2], s=members(1, 2), n=of(j="x")), of(k=2, l=[2, 3], s=members(2, 3), n=of(j="y")), of(k={"real": "1"}, l=[], s=members(), n=of(j="x"))], one=[of(k=1, l=[5, 5], s=members(5), n=of(j="x"))], same=[of(k=1, l=[4]), of(k={"real": "1"}, l=[4]), of(k=True, l=[4])],
    gap=[of(k=1, l=[1]), of(j=2)], nulls=[of(k=1, l=[1]), of(k=None, l=None)], set=members(of(k=1, l=[1, 2], s=members(1, 2)), of(k=2, l=[2], s=members(2))), e=[], es=members(), ll=[[of(k=1), of(k=2)], [of(k=2)], []], ls=[members(of(k=1)), members(of(k=1), of(k=2))], sl=members([of(k=1)], [of(k=1), of(k=2)]), ss=members(members(of(k=1)), members(of(k=1), of(k=2))),
    d=of(k=1, l=[1]), w="abc", a=1, z=None, plain=[3, 1, 3, 2], words=["b", "a", "b"], lists=[[1, 2], [2], [1, 2]], mixed=[of(k=1, l=[1]), 5],
)
JOIN_COLLECTIONS = ["p", "one", "same", "gap", "nulls", "set", "e", "es", "ll", "ls", "sl", "ss", "d", "w", "a", "z", "zz", "plain", "words", "lists", "mixed", "{}"]
JOIN_KEYS = [".k", ".l", ".s", ".#self", ".'self'", ".n.j", ".zz", ""]
JOIN_FORMATS = [
    "ANY one.@unionOfObjects.k == 1", "1 IN p.@distinctUnionOfObjects.k", "p.@unionOfObjects.k == {1, 2, 1}", "p.@distinctUnionOfObjects.k == {1, 2}", "p.@distinctUnionOfObjects.k == {2, 1}", "p.@unionOfArrays.l == {1, 2, 2, 3}", "p.@unionOfObjects.k CONTAINS 2", "ALL p.@unionOfObjects.k > 0", "count:(p.@distinctUnionOfObjects.k) == 2", "p.@distinctUnionOfObjects.k.@count == 2", "%K == 1", "ANY %K == 1",
    "p.@UNIONOFOBJECTS.k == 1", "p.@unionofobjects.k == 1", "@unionOfObjects.k == 1", "@distinctUnionOfObjects == 1", "p.k.@unionOfObjects == 1", "p.@nope.k == 1", "p.@nope == 1",
]
JOIN_EXPRESSIONS = [
    "p.@unionOfObjects.k.@count", "p.@distinctUnionOfObjects.k.@count", "p.@distinctUnionOfObjects.k.@sum.#self", "p.@unionOfObjects.k.@max.#self", "p.@unionOfObjects.l.@count", "p.@unionOfObjects.l.@unionOfArrays.#self", "p.@unionOfArrays.l.@distinctUnionOfObjects.#self", "p.n.@distinctUnionOfObjects.j", "p.@distinctUnionOfObjects.n.j", "p.@unionOfObjects.n.j", "p.@unionOfObjects.@unionOfObjects.k", "(p.@distinctUnionOfObjects.k)[0]", "p.@unionOfObjects.k[1]",
    "p.@unionOfObjects['k']", "p.@unionOfArrays.@count", "p.@unionOfObjects.@count", "ll.@unionOfArrays.k", "ll.@distinctUnionOfArrays.k", "ll.@unionOfArrays.#self.k", "lists.@unionOfArrays.#self", "lists.@distinctUnionOfArrays.#self", "ls.@distinctUnionOfSets.k", "ss.@distinctUnionOfSets.k", "ls.@unionOfSets.k", "sum:(p.@unionOfObjects.k)", "sum:(p.@distinctUnionOfObjects.k)", "SUBQUERY(p.@unionOfObjects.k, $i, $i == 1)", "SUBQUERY(p, $i, $i.k == 1).@distinctUnionOfObjects.k",
    "{1, 1, 2}.@distinctUnionOfObjects.#self", "$l.@distinctUnionOfObjects.#self", "$l.@unionOfObjects.#self", "$l.@unionOfArrays.#self", "plain.@distinctUnionOfObjects.intValue", "words.@unionOfObjects.uppercaseString", "words.@distinctUnionOfObjects.length", "p.@unionOfObjects.k UNION {9}", "p.@distinctUnionOfObjects.k UNION {9}", "SELF.p.@unionOfObjects.k", "FUNCTION(p, 'valueForKeyPath:', '@unionOfObjects.k')", "p.@max.k", "p.@unionOfObjects.#k", "p.'@unionOfObjects'.k", "p.@unionOfObjects.k.j", "p.@distinctUnionOfObjects.k + 1",
]
DISTINCT = ["distinct:(plain)", "distinct:(p.k)", "distinct:({1, 1, 2})", "distinct:($l)", "distinct:(set)", "distinct:(e)", "distinct:(a)", "distinct:(nil)", "distinct:(w)", "distinct:()", "count:(distinct:(plain))", "distinct:(plain).@count", "distinct:(plain)[0]", "DISTINCT:(plain)", "distinct(plain)"]


def joins():
    for (n, operator), (i, c), (j, k) in itertools.product(enumerate(JOIN), enumerate(JOIN_COLLECTIONS), enumerate(JOIN_KEYS)):
        # every key of the ones with dictionaries, and the ones that say most of the others
        if i < 6 or j in (0, 1, 3, 7):
            yield ask("join:%d:%d:%d" % (n, i, j), expression="%s.%s%s" % (c, operator, k), object=JOINED)
    given = {"l": [1, {"real": "1"}, True, 2, [3]]}
    for i, f in enumerate(JOIN_FORMATS):
        yield ask("join:format:%d" % i, format=f, object=JOINED, variables=given, **({"arguments": [{"keypath": "p.@distinctUnionOfObjects.k"}]} if "%K" in f else {}))
    for i, e in enumerate(JOIN_EXPRESSIONS):
        yield ask("join:expression:%d" % i, expression=e, object=JOINED, variables=given)
    for i, operator in enumerate(JOIN):
        yield ask("join:made:%d" % i, compare(key("one.%s.k" % operator), constant([1])), object=JOINED, other_format="one.%s.k == {1}" % operator)
        yield ask("join:made-any:%d" % i, compare(constant(1), key("one.%s.l" % operator), 10), object=JOINED)
    for i, e in enumerate(DISTINCT):
        yield ask("distinct:expression:%d" % i, expression=e, object=JOINED, variables=given)
        yield ask("distinct:format:%d" % i, format=e + " == {1, 2}", object=JOINED, variables=given)
    yield ask("distinct:made", compare(function("distinct:", key("plain")), constant(1)), object=JOINED)


CHOICES = of(a=1, b=2, w="abc", l=[4, 5], s=members(1), z=None, d=of(k=3), p=[of(k=1), of(k=2)], t=True)
CONDITIONS = ["a == 1", "a == 2", "TRUEPREDICATE", "FALSEPREDICATE", "a == 1 AND b == 2", "a == 2 OR b == 1", "NOT a == 1", "(a == 1)", "ANY l == 4", "w LIKE 'a*'", "nope == nil", "a + 1 == b", "SUBQUERY(l, $i, $i == 4).@count == 1", "TERNARY(a == 1, 1, 2) == 1", "$x == 7", "a < 'x'", "w CONTAINS 1", "$nope == 1", "a", "t", "1", "YES", "''", "a == 1 AND w < 1", "a == 2 AND w < 1"]
BRANCHES = ["1", "2.5", "'x'", "nil", "a", "z", "nope", "SELF", "{1, a}", "$x", "$nope", "a + 1", "1 / 0", "a + w", "abs:(w)", "nope.x", "w.nope", "a.nope", "CAST(w, 'NSDate')", "TERNARY(b == 2, 'in', 'out')", "TERNARY(b == 1, 'in', 'out')", "SUBQUERY(l, $i, $i > 4)", "ANYKEY", "-a", "YES", "l", "s", "d.k", "l[0]", "a == 1"]
CHOICE_FORMATS = [
    "TERNARY(a == 1, 1, 2) == 1", "1 == TERNARY(a == 1, 1, 2)", "TERNARY(a == 1, 1, 2) == TERNARY(a == 1, 1, 2)", "TERNARY(a == 1, a, b) < TERNARY(a == 1, b, a)", "TERNARY(a == 1, 'x', 'y') LIKE 'x'", "TERNARY(a == 1, 'x', 'y') ==[c] 'X'", "ANY TERNARY(a == 1, l, s) == 5", "ALL TERNARY(a == 2, l, s) == 1", "4 IN TERNARY(a == 1, l, s)", "TERNARY(a == 1, l, s) CONTAINS 4", "TERNARY(a == 1, 1, 2) BETWEEN {1, 2}", "NOT TERNARY(a == 1, 1, 2) == 2",
    "TERNARY(a == 1, YES, NO)", "TERNARY(a == 1, YES, NO) == YES", "TERNARY(a == 1, 1, 2) == 1 AND TERNARY(a == 2, 1, 2) == 2", "TERNARY(a == 1, TRUEPREDICATE, FALSEPREDICATE)", "TERNARY(a == 1, 1)", "TERNARY(a == 1) == 1", "TERNARY() == 1", "TERNARY(a == 1, 1, 2, 3) == 1", "TERNARY(a == 1, 1, ) == 1", "TERNARY(, 1, 2) == 1", "TERNARY (a == 1, 1, 2) == 1", "ternary(a == 1, 1, 2) == 1", "Ternary(a == 1, 1, 2) == 1", "TERNARY == 1", "ternary == nil", "#ternary == nil",
    "a.ternary == nil", "$ternary == nil", "TERNARY:(a == 1, 1, 2) == 1", "TERNARY(a == 1; 1; 2) == 1", "a == 1 ? 1 : 2 == 1", "(a == 1 ? 1 : 2) == 1", "TERNARY(a == 1, 1, 2).k == 1", "TERNARY(a == 1, 1, 2) = 1", "TERNARY(%K == %@, %@, %K) == 1", "a == 1 AND TERNARY(b == 2, w, 1) < 1", "a == 2 AND TERNARY(b == 2, w, 1) < 1", "SUBQUERY(l, $i, TERNARY($i == 4, 1, 2) == 1).@count == 1", "SUBQUERY(p, $i, TERNARY(a == 1, $i.k, 2) == 1).@count == 1",
]
CHOICE_EXPRESSIONS = [
    "TERNARY(a == 1, d, l).k", "TERNARY(a == 1, l, s)[0]", "TERNARY(a == 1, l, s).@count", "(TERNARY(a == 1, 1, 2))", "TERNARY(a == 1, 1, 2) + 1", "1 + TERNARY(a == 1, 1, 2)", "-TERNARY(a == 1, 1, 2)", "~TERNARY(a == 1, 1, 2)", "TERNARY(a == 1, 1, 2) ** 2", "{TERNARY(a == 1, 1, 2), 3}", "abs:(TERNARY(a == 1, -1, 2))", "max:({TERNARY(a == 1, 7, 2), 3})", "l[TERNARY(a == 1, 1, 0)]", "TERNARY(TERNARY(a == 1, 1, 2) == 1, TERNARY(b == 1, 3, 4), 5)",
    "SUBQUERY(TERNARY(a == 1, l, s), $i, $i > 4)", "SUBQUERY(l, $i, TERNARY($i == 4, $i, 0) == 4)", "CAST(TERNARY(a == 1, 1, 2), 'NSString')", "TERNARY(a == 1 OR b == 1 AND w == 'x', 1, 2)", "TERNARY((a == 1 OR b == 1) AND w == 'x', 1, 2)", "TERNARY($x == 7, $x, 0)", "TERNARY(a == 1, 'a,b', ')')", "TERNARY(NOT (a == 1 AND b == 2), 1, 2)", "TERNARY(a == 1, s UNION l, l)", "TERNARY(a == 1, $q := 5, 2)",
]


def conditional(p, yes, no):
    return {"conditional": {"predicate": p, "true_expression": yes, "false_expression": no}}


def choices():
    given = {"x": 7}
    for i, c in enumerate(CONDITIONS):
        yield ask("ternary:condition:%d" % i, expression="TERNARY(%s, 'yes', 'no')" % c, object=CHOICES, variables=given)
    for (i, b), which in itertools.product(enumerate(BRANCHES), [1, 2]):
        yield ask("ternary:taken:%d:%d" % (i, which), expression="TERNARY(a == %d, %s, 'other')" % (which, b), object=CHOICES, variables=given)
        yield ask("ternary:second:%d:%d" % (i, which), expression="TERNARY(a == %d, 'first', %s)" % (which, b), object=CHOICES, variables=given)
    for i, f in enumerate(CHOICE_FORMATS):
        yield ask("ternary:format:%d" % i, format=f, object=CHOICES, variables=given, **({"arguments": [{"keypath": "a"}, {"value": 1}, {"value": 1}, {"keypath": "b"}]} if "%" in f else {}))
    for i, e in enumerate(CHOICE_EXPRESSIONS):
        yield ask("ternary:expression:%d" % i, expression=e, object=CHOICES, variables=given)
    is_one, is_two, x, y = compare(key("a"), constant(1)), compare(key("a"), constant(2)), constant("x"), constant("y")
    conditions = [is_one, is_two, TRUE, FALSE, both(is_one, is_two), either(is_one, is_two), negate(is_one), both(), either(), compare(variable("x"), constant(7)), compare(conditional(is_one, x, y), x)]
    for i, c in enumerate(conditions):
        yield ask("ternary:made:%d" % i, compare(conditional(c, x, y), x), compare(conditional(c, y, x), x), object=CHOICES, variables=given)
    e = conditional(is_one, x, y)
    for i, p in enumerate([compare(conditional(is_one, key("a"), {"any_key": {}}), constant(1)), compare(conditional(is_two, key("a"), {"any_key": {}}), constant(1)), compare(conditional(is_one, e, y), x), compare(conditional(is_one, x, e), x), compare(aggregate(e, y), constant(["x", "y"])), compare(function("add:to:", conditional(is_one, constant(1), constant(2)), constant(1)), constant(2)), compare(e, e), compare(conditional(is_one, variable("x"), SELF), constant(7)), compare(conditional(is_one, constant(None), x), constant(None))]):
        yield ask("ternary:made-of:%d" % i, p, object=CHOICES, variables=given)
    for i, other in enumerate(["TERNARY(a == 1, 1, 2) == 1", "TERNARY(a == 1, 2, 1) == 1", "TERNARY(a == 2, 1, 2) == 1", "TERNARY(1 == a, 1, 2) == 1", "TERNARY(a == 1, 1.0, 2) == 1", "ternary((a == 1), (1), 2) == 1", "TERNARY(a == 1, 1, 3) == 1", "1 == 1"]):
        yield ask("ternary:is-equal:%d" % i, format="TERNARY(a == 1, 1, 2) == 1", equal=other, object=CHOICES)
    yield ask("ternary:read-back", compare(conditional(is_one, key("a"), y), x), object=CHOICES, other_format="TERNARY(a == 1, a, 'y') == 'x'")


# what is indexed, and the index
PLACES = of(
    l=[7, 8, 9], s=members(7), d={"dictionary": {"k": 5, "1": 6, "FIRST": 4, "a.b": 3, "": 2}}, w="abc", a=1, z=None, e=[], p=[of(k=1), of(k=2)], ll=[[1, 2], [3]], i=1, j=0, k="k", neg=-1, past=3, o={"date": "2001-01-01T00:00:00Z"}, es=members(), y={"data": "YWJj"}, m=members(7, 8), od=of(l=[7, 8]),
)
PLACED = ["l", "s", "d", "w", "a", "z", "zz", "e", "es", "{7, 8, 9}", "SELF", "$l", "$s", "y", "o", "nil", "'abc'", "m"]
INDEXES = [0, 1, 2, 3, -1, 2**31, 2**63 - 1, {"real": "1"}, {"real": "1.5"}, {"real": "-0.5"}, {"real": "NaN"}, True, False, "k", "1", "FIRST", "LAST", "SIZE", "first", "", "a.b", "@count", None, DAY, [0], members(0), of(k=1), {"decimal": "1"}, {"float": "1"}, 7, 8]
INDEX_EXPRESSIONS = [
    "l[1 + 1]", "l[2 - 1]", "l[1 - 1]", "l[1 - 2]", "l[i]", "l[i + 1]", "l[i - 1]", "l[j]", "l[-j]", "l[neg]", "l[-neg]", "l[past]", "l[past - 1]", "l[-1]", "l[- 1]", "l[1.0]", "l[1.5]", "l[4 / 2]", "l[3 / 2]", "l[2 ** 1]", "l[l[0]]", "l[l[0] - 7]", "l[abs:(neg)]", "l[$i]", "l[$i + 1]", "l[$j]", "l[-$j]", "l[$nope]", "l[nope]", "l[z]", "l[nil]", "l[YES]", "l['1']", "l[k]", "l[SELF]", "l[FIRST]", "l[LAST]", "l[SIZE]",
    "l[first]", "l[FIRST + 1]", "l[SIZE - 1]", "l[LAST - 1]", "l[(1)]", "l[(i)]", "l[((1 + 1))]", "l[ 1 ]", "l[]", "l[1, 2]", "l[1][0]", "ll[0][1]", "ll[$j][$i]", "ll[j][i]", "ll[$i][$i]", "p[$j].k", "p[$i].k", "p[i]['k']", "p[i].k", "p.k[1]", "p.k[$i]", "(p.k)[1]", "(p.k)[$i]", "l.@count[0]", "l[l.@count]", "l[l.@count - 1]", "l[@count]", "l[a == 1]", "l[TERNARY(a == 1, 0, 1)]", "l[i & 1]", "l[~neg]", "l[CAST('1', 'NSNumber')]", "l[CAST(1, 'NSString')]", "l[{0}]",
    "l[SUBQUERY(l, $x, $x > 7).@count]", "SUBQUERY(l, $x, $x > 7)[$j]", "SUBQUERY(l, $x, $x > 7)[1]", "{7, 8}[$i]", "{l, 1}[$j]", "{l, 1}[$j][$i]", "(l)[$i]", "(l)[i]", "($l)[$i]", "$l[i]", "$l[$i]", "$l[i + 1]", "$l.@count", "l.self[1]", "SELF[k]", "SELF['l']", "SELF['l'][0]", "SELF[$k]", "SELF[$n]", "SELF[$n][$i]", "SELF[0]", "SELF[i]", "SELF[FIRST]", "SELF['d'].k", "SELF['d']['k']", "SELF['od.l']", "SELF['d.k']", "SELF[$path]", "d[$k]", "d[k]", "d['k']",
    "d['K']", "d['a.b']", "d['']", "d[1]", "d['1']", "d[$i]", "d[i]", "d[$first]", "d['FIRST']", "d[FIRST]", "d['nope']", "d['@count']", "d[k].x", "od[$n][$i]", "od.l[$i]", "od.l[i]", "(od.l)[$i]", "d[$k + '']", "d[lowercase:('K')]", "w[$i]", "l[$i] + 1", "-l[$i]", "l[$i] ** 2", "l[$i] == 8", "abs:(l[$i])", "l[$i", "l$i]", "l [$i]", "l.[$i]", "[1]", "l[%@]", "l[random()]", "l[ANYKEY]", "l[$q := 1]", "max:(l)[0]", "$l[$nope]", "m[$i]", "s[$j]", "(s UNION l)[$j]",
]
INDEX_FORMATS = ["l[$i] == 8", "l[$i] == 9", "ANY l[$i] == 8", "8 IN l AND l[$j] == 7", "l[$i] == l[i]", "l[1 + 1] == 9", "l[%@] == 8", "SELF[%@] == nil", "SELF[%K] == nil", "l[%K] == 8", "SELF[$n] CONTAINS 8", "ANY SELF[$n] == 8", "SELF[$k] == 'k'", "l[$i] BETWEEN {l[$j], l[2]}", "NOT l[$i] == 7", "l[$missing] == 7", "SUBQUERY(ll, $x, $x[$j] == 3).@count == 1", "SUBQUERY(ll, $x, $x[j] == 3).@count == 1", "SUBQUERY(l, $x, l[$x - 7] == 8).@count == 1", "SUBQUERY(l, $x, l[$x - 7] == $x).@count == 3"]


def subscripts():
    given = {"l": [7, 8, 9], "s": members(7), "i": 1, "j": 0, "k": "k", "n": "l", "first": "FIRST", "path": "d.k"}
    for (i, c), (j, x) in itertools.product(enumerate(PLACED), enumerate(INDEXES)):
        yield ask("index:%d:%d" % (i, j), expression=c + "[$x]", object=PLACES, variables={**given, "x": x})
    for i, e in enumerate(INDEX_EXPRESSIONS):
        yield ask("index:expression:%d" % i, expression=e, object=PLACES, variables=given, **({"arguments": [{"value": 1}]} if "%" in e else {}))
    for i, f in enumerate(INDEX_FORMATS):
        yield ask("index:format:%d" % i, format=f, object=PLACES, variables=given, **({"arguments": [{"keypath": "i"} if "%K" in f else {"value": 1}]} if "%" in f else {}))
    for i, x in enumerate([variable("i"), function("add:to:", constant(1), constant(1)), key("i"), constant({"real": "1"}), constant(-1), function("objectFrom:withIndex:", key("l"), constant(0)), aggregate(constant(0)), {"any_key": {}}]):
        yield ask("index:made:%d" % i, compare(function("objectFrom:withIndex:", key("l"), x), constant(8)), compare(function("objectFrom:withIndex:", key("l"), constant(1)), constant(8)), object=PLACES, variables=given)
    for i, other in enumerate(["l[$i] == 8", "l[i] == 8", "l[$j] == 8", "l[1] == 8", "(l)[($i)] == 8"]):
        yield ask("index:is-equal:%d" % i, format="l[$i] == 8", equal=other, object=PLACES)


ANY_KEY = {"any_key": {}}
ANY_KEY_FORMATS = [
    "ANYKEY == 1", "1 == ANYKEY", "ANYKEY == ANYKEY", "anykey == 1", "AnyKey == 1", "ANYKEY = 1", "ANYKEY != 1", "ANYKEY < 1", "ANYKEY <= 1", "ANYKEY > 1", "ANYKEY >= 1", "ANYKEY == nil", "ANYKEY == a", "ANYKEY == $x", "ANYKEY == 'abc'", "ANYKEY ==[c] 'ABC'", "ANYKEY LIKE 'a*'", "ANYKEY LIKE[cd] 'a*'", "ANYKEY CONTAINS 'a'", "ANYKEY CONTAINS[cd] 'a'", "ANYKEY BEGINSWITH 'a'", "ANYKEY ENDSWITH 'a'", "ANYKEY MATCHES 'a.*'", "ANYKEY IN {1, 2}", "ANYKEY IN l",
    "ANYKEY BETWEEN {1, 2}", "1 IN ANYKEY", "l CONTAINS ANYKEY", "ANY ANYKEY == 1", "ALL ANYKEY == 1", "NONE ANYKEY == 1", "SOME ANYKEY == 1", "NOT ANYKEY == 1", "NOT (ANYKEY == 1)", "(ANYKEY) == 1", "((ANYKEY == 1))", "ANYKEY", "ANYKEY AND a == 1", "ANYKEY == 1 AND a == 1", "a == 1 AND ANYKEY == 1", "a == 2 AND ANYKEY == 1", "a == 1 OR ANYKEY == 1", "a == 2 OR ANYKEY == 1", "FALSEPREDICATE AND ANYKEY == 1", "TRUEPREDICATE OR ANYKEY == 1", "ANYKEY + 1 == 2", "1 + ANYKEY == 2", "-ANYKEY == 1", "~ANYKEY == 1",
    "ANYKEY.a == 1", "a.ANYKEY == 1", "a.anykey == 1", "a.#anykey == nil", "ANYKEY.@count == 1", "ANYKEY[0] == 1", "l[ANYKEY] == 1", "$ANYKEY == 1", "$anykey == 1", "#ANYKEY == 1", "#anykey == nil", "ANYKEYS == nil", "%K == 1", "abs:(ANYKEY) == 1", "count:(ANYKEY) == 1", "{ANYKEY} == 1", "{ANYKEY, 1} CONTAINS 1", "CAST(ANYKEY, 'NSString') == 1", "FUNCTION(ANYKEY, 'description') == 1", "SUBQUERY(ANYKEY, $i, $i == 1).@count == 1", "SUBQUERY(l, $i, ANYKEY == 1).@count == 1", "SUBQUERY(e, $i, ANYKEY == 1).@count == 0",
    "TERNARY(ANYKEY == 1, 1, 2) == 1", "TERNARY(a == 1, ANYKEY, 2) == 1", "TERNARY(a == 1, 1, ANYKEY) == 1", "ANYKEY UNION l == 1", "l UNION ANYKEY == 1", "ANYKEY & 1 == 1", "ANYKEY := 1", "ANYKEY == %@", "ANYKEY == 1 + 1", "ANYKEY == {1, 2}", "ANYKEY==1", "ANYKEY ANYKEY == 1",
]
ANY_KEY_EXPRESSIONS = ["ANYKEY", "(ANYKEY)", "anykey", "ANYKEY + 1", "abs:(ANYKEY)", "{ANYKEY}", "ANYKEY.a", "#ANYKEY", "$ANYKEY"]


def any_key():
    whole = of(a=1, l=[1, 2], e=[], ANYKEY=1)
    for i, f in enumerate(ANY_KEY_FORMATS):
        yield ask("anykey:format:%d" % i, format=f, object=whole, variables={"x": 1}, **({"arguments": [{"keypath": "ANYKEY"} if "%K" in f else {"value": 1}]} if "%" in f else {}))
    for i, e in enumerate(ANY_KEY_EXPRESSIONS):
        yield ask("anykey:expression:%d" % i, expression=e, object=whole, variables={"x": 1})
        yield ask("anykey:expression-without-an-object:%d" % i, expression=e)
    one = constant(1)
    for i, p in enumerate([
        compare(ANY_KEY, one), compare(one, ANY_KEY), compare(ANY_KEY, ANY_KEY), compare(key("a"), ANY_KEY), compare(ANY_KEY, constant("a"), 99, 0, 3), compare(ANY_KEY, one, 4, 2), compare(ANY_KEY, one, 4, 1), compare(ANY_KEY, constant([1, 2]), 10), compare(one, ANY_KEY, 10), compare(function("abs:", ANY_KEY), one), compare(function("add:to:", ANY_KEY, one), one), compare(aggregate(ANY_KEY, one), one), compare(function("objectFrom:withIndex:", ANY_KEY, constant(0)), one),
        compare(function("objectFrom:withIndex:", key("l"), ANY_KEY), one), compare(subquery(ANY_KEY, "i", TRUE), one), compare(subquery(key("l"), "i", compare(ANY_KEY, one)), one), compare(function("valueForKeyPath:", constant("a"), operand=ANY_KEY), one), negate(compare(ANY_KEY, one)), both(compare(key("a"), constant(2)), compare(ANY_KEY, one)), either(compare(key("a"), one), compare(ANY_KEY, one)), compare(ANY_KEY, variable("x")), compare(ANY_KEY, constant(None)),
    ]):
        yield ask("anykey:made:%d" % i, p, compare(ANY_KEY, one), object=whole, variables={"x": 1})
    yield ask("anykey:is-equal", format="ANYKEY == 1", equal="anykey == 1", object=whole)
    yield ask("anykey:is-equal-to-a-key", format="ANYKEY == 1", equal="#ANYKEY == 1", object=whole)
    yield ask("anykey:read-back", compare(ANY_KEY, one), object=whole, other_format="ANYKEY == 1")


ASSIGNED = [
    "$x := 1 == 1", "$x := 1 == 2", "($x := 1) == 1", "1 == $x := 1", "1 == ($x := 1)", "$x := 1", "$x := a == 1", "$x := a == 1 AND $x == 1", "$x == 1 AND $x := 1 == 1", "$x := 1 == 1 AND $x == 1", "$x := 1 == 2 AND $x == 1", "$x := 1 == 2 OR $x == 1", "$x := 1 == 1 AND $x := 2 == 2 AND $x == 2", "($x := 1) == $x", "$x == ($x := 1)", "$x := 1 + 2 == 3", "($x := 1) + 2 == 3", "$x := $x == nil", "$x := $given == 7", "$given := 1 == 1", "$given := 1 == 1 AND $given == 1", "$given := 1 == 1 AND $given == 7",
    "$x := $y := 1 == 1", "$x := ($y := 1) == 1", "$x := nil == nil", "$x := {1, 2} == {1, 2}", "$x := l == {1, 2} AND ANY $x == 2", "$x := l == l AND $x[0] == 1", "a := 1 == 1", "1 := 1 == 1", "SELF := 1 == 1", "%K := 1 == 1", "$x:=1 == 1", "$x : = 1 == 1", "$x = 1", "$x = 1 == 1", "$x := 1 IN {1}", "$x := 1 < 2", "$x := 1 BETWEEN {0, 2}", "ANY $x := l == 1", "NOT $x := 1 == 2", "abs:($x := 1) == 1", "{$x := 1, 2} == {1, 2}", "{$x := 1, $x} == {1, 1}", "SUBQUERY(l, $i, ($x := $i) == 1).@count == 1", "SUBQUERY(l, $i, ($i := 1) == 1).@count == 2",
    "SUBQUERY($x := l, $i, $i == 1).@count == 1", "TERNARY(($x := 1) == 1, $x, 2) == 1", "l[$x := 1] == 2", "$x := TERNARY(a == 1, 1, 2) == 1", "$x := a == 1 AND ($y := $x + 1) == 2 AND $y == 2", "$x := 1 == 1 OR TRUEPREDICATE", "$x := (1 == 1)", "$x := TRUEPREDICATE", "$x := l UNION {5} == 1", "$x := 1 & 1 == 1", "$x.k := 1 == 1", "$x := 'abc' LIKE 'a*'", "$X := 1 == 1 AND $x == 1", "$#x := 1 == 1",
]
ASSIGNED_EXPRESSIONS = ["$x := 1", "($x := 1)", "$x := 1 + 2", "($x := 1) + $x", "$x + ($x := 1)", "$x := a", "$x := nope", "$x := nil", "$given := 1", "$x := $given", "$x := $nope", "$x := $y := 1", "{$x := 1, $x}", "{$x, $x := 1}", "$x := {1, a}", "$x := a & 1", "a := 1", "$x := SUBQUERY(l, $i, $i == 1)", "$x := l", "($x := l)[0]", "($x := l).@count", "$x := 'a'", "$x := -1", "-($x := 1)", "$x := ANYKEY", "$x := SELF.a", "$x :="]


def assignments():
    whole, given = of(a=1, l=[1, 2]), {"given": 7}
    for i, f in enumerate(ASSIGNED):
        yield ask("assign:format:%d" % i, format=f, object=whole, variables=given, **({"arguments": [{"keypath": "a"}]} if "%" in f else {}))
    for i, e in enumerate(ASSIGNED_EXPRESSIONS):
        yield ask("assign:expression:%d" % i, expression=e, object=whole, variables=given)
    for i, other in enumerate(["$x := 1 == 1", "$y := 1 == 1", "$x := 2 == 1", "($x := (1)) == 1", "$x == 1"]):
        yield ask("assign:is-equal:%d" % i, format="$x := 1 == 1", equal=other, object=whole)


# a number that begins with 0, cast to a number
def casts_of_octal():
    texts = [("012", "012"), ("08", "08"), ("0", "0"), ("00", "00"), ("-012", "-012"), ("plus-012", "+012"), ("space-012", " 012"), ("012abc", "012abc"), ("0.5", "0.5"), ("012.5", "012.5"), ("0x1F", "0x1F"), ("0o12", "0o12"), ("0b11", "0b11")]
    for name, t in texts:
        cast = "CAST('%s', 'NSNumber')" % t
        yield ask("probe:cast-of-octal:constant:value:" + name, expression=cast)
        yield ask("probe:cast-of-octal:constant:is-10:" + name, format=cast + " == 10")
    for name, t in [texts[0], texts[1], texts[7]]:
        yield ask("probe:cast-of-octal:key:value:" + name, expression="CAST(a, 'NSNumber')", object=of(a=t))
        for n in (10, 12, 0):
            yield ask("probe:cast-of-octal:key:is-%d:%s" % (n, name), format="CAST(a, 'NSNumber') == %d" % n, object=of(a=t))
    yield ask("probe:cast-of-octal:decimal:value:012", expression="CAST('012', 'NSDecimalNumber')")
    yield ask("probe:cast-of-octal:decimal:is-10:012", format="CAST('012', 'NSDecimalNumber') == 10")


# A random number isn't the same twice, and in a set or a hash table the place of a null is the one of its address.
NO_ANSWER = re.compile(r"random\(\)|^nulls\.@distinctUnionOfObjects\.[kl]$")


def main():
    for q in itertools.chain(infix(), set_values(), set_operators(), joins(), choices(), subscripts(), any_key(), assignments(), casts_of_octal()):
        request = json.loads(q["request"])
        if not NO_ANSWER.search(request.get("format") or request.get("expression") or ""):
            print(json.dumps(q))


if __name__ == "__main__":
    main()
