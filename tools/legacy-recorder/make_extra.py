"""
make_extra.py > extra-questions.ndjson

Questions for the recorder that the fixtures don't ask: which predicates are equal, how a predicate is grouped and printed, what substitution does, and how keys read real objects. The lists are here, and the ids come from their order, so add at the end of a list.
"""
import json

NULL = None
OBJECT = {
    "dictionary": {
        "n": 3,
        "r": {"real": "2.5"},
        "s": "Abc",
        "b": True,
        "z": NULL,
        "e": [],
        "l": [1, 2, 3],
        "m": [1, NULL, "x"],
        "d": {"dictionary": {"k": "v", "length": 9, "count": 7, "z": NULL, "@count": 5}},
        "p": [{"dictionary": {"k": 1, "l": [1, 2]}}, {"dictionary": {"k": 2, "l": [3]}}, {"dictionary": {}}],
        "t": {"date": "2001-01-02T00:00:00Z"},
        "y": {"data": "YWJj"},
        "a b": 1,
        "first": 11,
        "size": 12,
    }
}

SAME = [
    ("a == 1", "a = 1"), ("a == 1", "a==1"), ("a == 1", "1 == a"), ("a == 1", "a == 1.0"), ("a == 1", "a == YES"), ("a == 0", "a == NO"), ("a == 1", "a == '1'"), ("a == 1", "a == 2"),
    ("a != 1", "a <> 1"), ("a >= 1", "a => 1"), ("a == nil", "a == NULL"), ("a == 'x'", 'a == "x"'), ("a == 1", "SELF.a == 1"), ("a == 1", "#a == 1"), ("a == 1", "(a == 1)"), ("a == 1", "a == (1)"),
    ("a == 1 AND b == 2", "a == 1 && b == 2"), ("a == 1 AND b == 2", "b == 2 AND a == 1"), ("a == 1 AND b == 2 AND c == 3", "(a == 1 AND b == 2) AND c == 3"), ("a == 1 AND b == 2 AND c == 3", "a == 1 AND (b == 2 AND c == 3)"),
    ("a == 1 OR b == 2 OR c == 3", "a == 1 OR (b == 2 OR c == 3)"), ("NOT a == 1", "NOT (a == 1)"), ("NOT a == 1", "a != 1"), ("NOT NOT a == 1", "a == 1"), ("ANY a == 1", "SOME a == 1"), ("NONE a == 1", "NOT ANY a == 1"), ("NONE a == 1", "NOT (ANY a == 1)"),
    ("a CONTAINS[cd] 'x'", "a CONTAINS[dc] 'x'"), ("a CONTAINS[cd] 'x'", "a CONTAINS[c] 'x'"), ("a CONTAINS 'x'", "a contains 'x'"), ("a ==[n] 'x'", "a == 'x'"), ("a ==[l] 'x'", "a == 'x'"), ("a IN {1, 2}", "a IN {2, 1}"), ("a IN {1, 2}", "a IN {1, 2}"), ("a BETWEEN {1, 2}", "a BETWEEN {1, 2}"),
    ("a.b == 1", "a.b == 1"), ("a.b.c == 1", "a.b == 1"), ("a[0] == 1", "a[0] == 1"), ("a[FIRST] == 1", "a[0] == 1"), ("a.@count == 1", "a.@count == 1"), ("$a == 1", "$a == 1"), ("$a == 1", "$b == 1"), ("1 + 2 == 3", "3 == 3"), ("a + 1 == 3", "1 + a == 3"),
    ("-a == 1", "-1 * a == 1"), ("a == -1", "a == -(1)"), ("SUBQUERY(l, $x, $x == 1).@count == 1", "SUBQUERY(l, $y, $y == 1).@count == 1"), ("SUBQUERY(l, $x, $x == 1).@count == 1", "SUBQUERY(l, $x, $x == 1).@count == 1"),
    ("abs:(a) == 1", "abs:(a) == 1"), ("CAST(1, 'NSDate') == a", "CAST(1.0, 'NSDate') == a"), ("TRUEPREDICATE", "TRUEPREDICATE"), ("TRUEPREDICATE", "NOT FALSEPREDICATE"), ("TERNARY(a == 1, 2, 3) == 2", "TERNARY(a == 1, 2, 3) == 2"), ("a == 'é'", "a == 'e\u0301'"), ("a == 9007199254740993", "a == 9007199254740992"),
]

# how it is grouped and printed
SHAPES = [
    "a == 1 AND b == 2 AND c == 3", "a == 1 AND (b == 2 AND c == 3)", "a == 1 AND b == 2 OR c == 3", "a == 1 AND (b == 2 OR c == 3)", "a == 1 OR b == 2 AND c == 3", "NOT a == 1 AND b == 2", "NOT (a == 1 AND b == 2)", "NOT NOT a == 1", "NOT TRUEPREDICATE", "NONE a.b == 1", "NONE a.b IN {1, 2}",
    "a + b * c == d", "(a + b) * c == d", "a - b - c == d", "a - (b - c) == d", "a / b / c == d", "a ** b ** c == d", "(a ** b) ** c == d", "-a == b", "-(a + b) == c", "- 1 == a", "-1.5 == a", "--1 == a", "a := 1 == 1", "a == b == c", "1 + 2 == a", "'a' + 'b' == a", "a | b == 1", "a & b == 1", "a ^ b == 1", "~a == 1", "a << 1 == 2", "a >> 1 == 2",
    "a == 1.0", "a == 1.5", "a == 0.1", "a == 1e3", "a == 1e100", "a == 1e-7", "a == 0x1F", "a == 0b11", "a == 0o17", "a == 017", "a == 9223372036854775807", "a == 9223372036854775808", "a == 18446744073709551615", "a == 18446744073709551616", "a == 2147483648", "a == -9223372036854775808", "a == NaN", "a == inf", "a == .5", "a == 5.", "a == 1.0e",
    "a == YES", "a == TRUE", "a == NO", "a == nil", "a == NULL", "a == {}", "a == {1}", "a == {1, {2, nil}}", "a == {'x', YES, 1.5}", "a IN {1, 2, 3}", "a == 'it''s'", "a == 'it\\'s'", 'a == "say \\"hi\\""', "a == 'tab\\tnew\\n'", "a == 'back\\\\slash'", "a == '\\u00e9'", "a == '\\x41'", "a == 'é😀'", "a == ''",
    "SELF == 1", "SELF.a == 1", "SELF.a.b == 1", "a.b.c == 1", "a.SELF == 1", "#a == 1", "a.#size == 1", "@count == 1", "a.@count == 1", "a.@sum.b == 1", "a.@avg.b.c == 1", "a.b.@distinctUnionOfObjects.c == {}", "$a == 1", "$a.b == 1", "$a.b.c == 1", "$a[0] == 1",
    "a[0] == 1", "a['k'] == 1", "a[b] == 1", "a[FIRST] == 1", "a[LAST] == 1", "a[SIZE] == 1", "a[first] == 1", "a[0].b == 1", "a.b[0].c == 1", "a[0][1] == 1", "{1, 2}[0] == 1", "(a.b).c == 1", "(a)[0] == 1", "a[1 + 1] == 1", "first == 11", "size == 12",
    "a CONTAINS 'x'", "a BEGINSWITH[c] 'x'", "a ENDSWITH[d] 'x'", "a LIKE[cd] 'x'", "a MATCHES[n] 'x'", "a ==[c] 'x'", "a ==[cdnl] 'x'", "a IN[c] 'x'", "a <[c] 'x'", "a BETWEEN {1, 2}", "a BETWEEN[c] {1, 2}", "ALL a > 1", "ANY a > 1", "SOME a > 1", "ANY a.b CONTAINS[c] 'x'", "a =< 1", "a => 1", "a <> 1", "a = 1", "a <= 1", "a !== 1", "ALL a IN {1}",
    "sum:({1, 2}) == 3", "average:(a) == 3", "count:(a.b) == 3", "abs:(-1) == 1", "random:(2) == 1", "now() > a", "uppercase:('a') == 'A'", "add:to:(1, 2) == 3", "from:subtract:(1, 2) == 3", "bitwiseAnd:with:(1, 3) == 1", "onesComplement:(1) == 1", "castObject:toType:('1', 'NSNumber') == 1", "length:('abc') == 3", "noindex:(a) == 1", "distanceToLocation:fromLocation:(a, b) < 1", "mode:({1, 1}) == {1}", "stddev:({1, 2}) == 1",
    "CAST('1', 'NSNumber') == 1", "CAST(1, 'NSString') == '1'", "CAST(1.5, 'NSDate') == a", "CAST(a, 'NSDate') == b", "CAST(a, b) == 1", "CAST('NSString', 'Class') == a", "FUNCTION(1, 'add:', 2) == 3", "TERNARY(a == 1, 'x', 'y') == 'x'", "TERNARY(a == 1 AND b == 2, 1, 2) == 1", "SUBQUERY(a, $x, $x == 1).@count == 1", "SUBQUERY(a, $x, $x.b == $y AND $x.c == SELF.c).@count > 0", "SUBQUERY(a, $x, SUBQUERY($x.b, $y, $y == $x).@count > 0).@count == 1", "SUBQUERY({1, 2}, $x, $x > 1) == {2}", "ANYKEY == 1", "ANYKEY CONTAINS[c] 'x'",
    "a UNION b == c", "a INTERSECT b == c", "a MINUS b == c", "a UNION {1} == {1}", "TRUEPREDICATE", "FALSEPREDICATE", "TRUEPREDICATE AND a == 1", "true == a", "a.true == 1", "a.nil == 1", "a.'b c' == 1", "'a b' == 1", "a.b == a.c", "a == b.c", "%K == 1", "a == \"\\U0001F600\"", "`a b` == 1", "a\\b == 1", "_a.b_c == 1", "a-b == 1", "a.class == 1",
]

# with the object above
KEYS = [
    "n == 3", "r == 2.5", "s == 'Abc'", "b == YES", "b == 1", "z == nil", "z != nil", "nope == nil", "nope.x == nil", "z.x == nil", "s.nope == nil", "n.nope == nil", "s.length == 3", "n.stringValue == '3'", "n.intValue == 3", "s.intValue == 0", "s.uppercaseString == 'ABC'", "s.capitalizedString == 'Abc'", "s.integerValue == 0", "s.longLongValue == 0", "s.boolValue == NO", "s.doubleValue == 0", "r.intValue == 2", "r.stringValue == '2.5'", "r.description == '2.5'", "n.integerValue == 3", "n.unsignedIntegerValue == 3", "n.charValue == 3", "b.stringValue == '1'", "b.description == '1'",
    "s.lowercaseString == 'abc'", "t.timeIntervalSinceReferenceDate == 86400", "t.timeIntervalSince1970 == 978393600", "t.description == '2001-01-02 00:00:00 +0000'", "y.length == 3", "y.description == '<616263>'", "y.description == '{length = 3, bytes = 0x616263}'", "l.description CONTAINS '1'", "l.count == 3", "l.@count == 3", "l.@sum.self == 6", "l.@avg.self == 2", "l.@max.self == 3", "l.@min.self == 1", "m.@count == 3", "m.description != nil", "e.@count == 0", "e.@sum.self == 0", "e.@avg.self == nil", "e.@max.self == nil", "e.x == {}", "e.@nope == 1", "l.@nope.self == 1",
    "p.k == {1, 2, nil}", "p.k == {1, 2, NULL}", "p.k.@count == 3", "ANY p.k == 1", "ALL p.k == 1", "ANY p.k == nil", "p.@sum.k == 3", "p.@max.k == 2", "p.@avg.k == 1.5", "p.@distinctUnionOfObjects.k == {1, 2}", "p.@unionOfObjects.k == {1, 2}", "p.@unionOfArrays.l == {1, 2, 3}", "p.@distinctUnionOfArrays.l == {1, 2, 3}", "p.l.@count == 3", "p[0].k == 1", "p[0].l[1] == 2", "p[LAST].k == nil", "p[SIZE] == 3", "p[FIRST].k == 1", "p[9].k == 1", "l[0] == 1", "l[2] == 3", "l[3] == nil", "e[0] == nil", "l[-1] == 3", "l[LAST] == 3", "e[FIRST] == nil", "s[0] == 'A'", "n[0] == 3", "z[0] == nil", "nope[0] == nil",
    "d.k == 'v'", "d['k'] == 'v'", "d.length == 9", "d.count == 7", "d.@count == 1", "d.nope == nil", "d.z == nil", "d['z'] == nil", "d[SIZE] == 5", "d[FIRST] == 'v'", "d[0] == 'v'", "#first == 11", "first == 11", "size == 12", "SELF.n == 3", "SELF['n'] == 3", "SELF[n] == 3", "SELF.@count == 15", "'n' IN SELF", "3 IN SELF", "SELF CONTAINS 3", "SUBQUERY(p, $x, $x.k == 1).@count == 1", "SUBQUERY(p, $x, $x.k == nil).@count == 1", "SUBQUERY(p, $x, $x.k > 0)[0].k == 1", "SUBQUERY(l, $x, $x == n).@count == 1", "SUBQUERY(l, $x, $x == SELF.n).@count == 1", "ANY m == nil", "ANY m == 1", "ANY m == 'x'", "ANY m > 0", "NONE m == nil", "nil IN m", "NULL IN m", "z IN m", "m CONTAINS nil", "count:(m) == 3", "sum:(l) == 6",
]

# (format, variables): None is no dictionary at all, {} an empty one
BOUND = [
    ("a == $x", None), ("a == $x", {}), ("a == $x", {"x": 1}), ("a == $x", {"x": NULL}), ("a == $x", {"y": 1}), ("a == $x AND b == $y", {"x": 1}), ("a == 1", {}), ("a == 1", None), ("$x == $x", {"x": "a"}), ("$x.b == 1", {"x": {"dictionary": {"b": 1}}}), ("$x[0] == 1", {"x": [1, 2]}), ("$x.length == 1", {"x": "a"}),
    ("a IN $x", {"x": [1, NULL]}), ("a IN {$x, 2}", {"x": 1}), ("a == $x", {"x": {"real": "1"}}), ("a == $x", {"x": {"real": "0.1"}}), ("a == $x", {"x": True}), ("a == $x", {"x": {"date": "2001-01-02T00:00:00Z"}}), ("a == $x", {"x": {"data": "YWJj"}}), ("a == $x", {"x": {"dictionary": {"k": 1}}}), ("a == $x", {"x": {"set": [1]}}), ("a == $x", {"x": []}), ("a == $x", {"x": "it's \"q\" \\ \n"}),
    ("SUBQUERY(l, $x, $x == $y).@count == 1", {"y": 1}), ("SUBQUERY(l, $x, $x == 1).@count == 1", {"x": 5}), ("SUBQUERY(l, $x, $x == $y).@count == 1", {}), ("abs:($x) == 1", {"x": -1}), ("CAST($x, 'NSString') == '1'", {"x": 1}), ("$x + 1 == 2", {"x": 1}), ("-$x == 2", {"x": 1}), ("ANY $x == 1", {"x": [1, 2]}), ("NOT $x == 1", {"x": 1}), ("TERNARY($x == 1, $y, 3) == 2", {"x": 1, "y": 2}), ("$x BETWEEN {$y, $z}", {"x": 1, "y": 0, "z": 2}), ("$x UNION {1} == {1}", {"x": {"set": [1]}}), ("$x CONTAINS 'a'", {"x": {"set": ["a", "b"]}}), ("'a' IN $x", {"x": {"set": ["a", "b"]}}), ("ANY $x == 1", {"x": {"set": [1, 2]}}), ("$x.@count == 2", {"x": {"set": [1, 2]}}), ("$x[0] == 1", {"x": {"set": [1]}}),
]


def main():
    out = []
    for i, (a, b) in enumerate(SAME):
        out.append({"id": "equal:%d" % i, "request": {"format": a}, "equal": b})
    for i, f in enumerate(SHAPES):
        out.append({"id": "shape:%d" % i, "request": {"format": f}})
    for i, f in enumerate(KEYS):
        out.append({"id": "key:%d" % i, "request": {"format": f, "object": OBJECT}})
    for i, (f, v) in enumerate(BOUND):
        out.append({"id": "bound:%d" % i, "request": {"format": f} if v is None else {"format": f, "variables": v}, "substitute": True})
    for q in out:
        q["request"] = json.dumps(q["request"], ensure_ascii=False)
        print(json.dumps(q, ensure_ascii=False))


if __name__ == "__main__":
    main()
