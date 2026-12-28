"""
make_texts.py > text-questions.ndjson

Questions for the recorder about predicates that no format makes, and about how NSPredicate prints values, strings, numbers and parentheses. A view is written here as spec/foundation/nspredicate/built.yml has it, with the nodes in one another, by the functions below. An id has a number where the list it comes from has one, so add at the end of a list.

Some values are ones that a request of this library can't have: a 32-bit float, an NSDecimalNumber and half of a surrogate pair. Those questions only record what NSPredicate does.
"""
import base64
import json
import os

FIELDS = {"comparison": ["left_expression", "right_expression"], "compound": ["subpredicates"], "function": ["operand", "arguments"], "subquery": ["collection", "predicate"], "aggregate": ["collection"], "conditional": ["predicate", "true_expression", "false_expression"]}
FIELDS.update({name: ["left_expression", "right_expression"] for name in ["union_set", "intersect_set", "minus_set"]})


def flat(view):
    """A view as spec/foundation/wire.md has it, with the nodes one after the other."""
    nodes = []

    def add(node):
        if node is None:
            return None
        if isinstance(node, list):
            return [add(n) for n in node]
        ((kind, fields),) = node.items()
        nodes.append({kind: {**fields, **{name: add(fields[name]) for name in FIELDS.get(kind, [])}}})
        return len(nodes) - 1

    return {"nodes": nodes, "root": add(view)}


def constant(v):
    return {"constant_value": {"constant_value": v}}


def key(path):
    return {"key_path": {"key_path": path}}


def variable(name):
    return {"variable": {"variable": name}}


def aggregate(*items):
    return {"aggregate": {"collection": list(items)}}


def function(name, *arguments, operand=None):
    return {"function": {"function": name, "operand": operand, "arguments": list(arguments)}}


def subquery(collection, name, predicate):
    return {"subquery": {"collection": collection, "variable": name, "predicate": predicate}}


def compare(left, right, operator=4, modifier=0, options=0):
    return {"comparison": {"left_expression": left, "right_expression": right, "comparison_predicate_modifier": modifier, "predicate_operator_type": operator, "options": options}}


def compound(kind, *subpredicates):
    return {"compound": {"compound_predicate_type": kind, "subpredicates": list(subpredicates)}}


def negate(p):
    return compound(0, p)


def both(*of):
    return compound(1, *of)


def either(*of):
    return compound(2, *of)


def sets(kind, left, right):
    return {kind: {"left_expression": left, "right_expression": right}}


SELF = {"evaluated_object": {}}
TRUE = {"constant": {"value": True}}
FALSE = {"constant": {"value": False}}
OBJECT = {"dictionary": {"a": 1, "b": 2, "c": 3, "t": "ABC", "l": ["ABC", "x"], "n": {"dictionary": {"k": 1, "b c": 2}}, "z": None}}
VARIABLES = {"v": {"dictionary": {"k": 1}}, "x": "abc", "n": 2}

STRINGS = [
    "", "abc", '"', "'", "\\", '\\"', "\\'", "\"'", "\\n", "\n", "\t", "\r", "\r\n", "\0", "\x01", "\x07", "\x08", "\x0b", "\x0c", "\x1b", "\x7f", "\x85", "\xa0", "\xad", "\u2028", "\u2029", "\u200b", "\u200f", "\ufeff", "\ufffe", "\uffff", "\ue000", "\u00e9", "e\u0301", "\u0301", "\u4e2d",
    "\U0001f600", "\U00010400", "\U0010ffff", "%@", "%%", "%", "$x", "nil", "YES", "TRUEPREDICATE", "a b", "1", "a.b", "{", "a\nb\"c\\d'e", "\\u0041", "//", "/", "a" * 3000,
    {"utf16": "d83d"}, {"utf16": "de00"}, {"utf16": "0061d83d0062"}, {"utf16": "de00d83d"}, {"utf16": "d83dde00d83d"},
]
# strings as a format writes them
LITERALS = ["''", '""', "'\"'", '"\'"', "'\\''", '"\\""', "'\\\\'", "'\\n'", "'\\t'", "'\\r'", "'\\a'", "'\\b'", "'\\f'", "'\\v'", "'\\0'", "'\\x41'", "'\\u0041'", "'\\101'", "'\\q'", "'\\/'", "'a\nb'", "'\u00e9'", "'\U0001f600'", "'%'", "'%@'", "'$x'"]
REALS = [
    "0", "-0", "1", "-1", "0.1", "0.5", "2.5", "-2.5", "0.3333333333333333", "3.141592653589793", "100000", "123456", "1234567", "12345678.9", "1e15", "1e16", "1e17", "123456789012345680", "1e20", "1e21", "1e22", "1e100", "1e300", "1.7976931348623157e308", "0.001", "0.0001", "0.00001", "1.5e-7", "1e-300", "5e-324",
    "0.30000000000000004", "9007199254740993", "4294967296", "NaN", "+Inf", "-Inf",
]
WHOLES = [0, 1, -1, 10, 2**31 - 1, 2**31, -(2**31), 2**53, 2**53 + 1, 2**63 - 1, -(2**63), True, False]
FLOATS = ["0", "-0", "1", "0.1", "0.5", "2.5", "3.4028235e38", "1e10", "16777216", "1e-45", "nan", "inf"]
DECIMALS = ["0", "-0", "1", "1.0", "1.50", "0.1", "-2.5", "1e10", "1e-10", "1e100", "12345678901234567890", "12345678901234567890123456789012345678", "0.3333333333333333333333333333333333", "NaN"]
DATES = ["2001-01-01T00:00:00Z", "2001-01-01T00:00:00.5Z", "2001-01-01T00:00:00.1Z", "2020-07-01T12:34:56Z", "2020-01-01T23:59:59.999Z", "1970-01-01T00:00:00Z", "1900-01-01T00:00:00Z", "1582-10-15T00:00:00Z", "1582-10-14T00:00:00Z", "1000-01-01T00:00:00Z", "0001-01-01T00:00:00Z", "4001-01-01T00:00:00Z", "9999-12-31T23:59:59Z"]
DATA = ["", "YQ==", "YWJj", "YWJjZA==", "YWJjZGVmZ2g=", "YWJjZGVmZ2hpamtsbW5vcA==", "YWJjZGVmZ2hpamtsbW5vcHFyc3R1dnd4eXo="]


def of(**members):
    return {"dictionary": members}


COLLECTIONS = [
    [], [1], [1, 2], ["a"], ["a", 1, {"real": "2.5"}, True, None], [None], [[]], [[1, 2], ["a"]], [[[1]]], ["a b", "c"], ["\u00e9"], ["\U0001f600", "x"], ['"', "\n"], [""],
    of(), of(k=1), of(k="v"), of(k="v w"), of(k=None), of(k=[]), of(k=[1, "a"]), of(k=of(j=1)), of(k=of(j=of(i=1))), {"dictionary": {"a b": 1}}, {"dictionary": {"": 1}}, {"dictionary": {"\u00e9": "\u00e9"}}, {"dictionary": {"1": 1}},
    [of(k=1)], [of(k=1), of(k=2)], of(a=1, b=2), of(b="x", a=[1], c=None), of(one=1, two=2, three=3, four=4, five=5), [[of(k=[1])]], [{"date": DATES[1]}, {"data": "YWJj"}], of(k={"date": DATES[0]}), of(k={"data": "YWJj"}),
    {"set": []}, {"set": [1]}, {"set": ["a b"]}, {"set": [1, 2]}, {"set": ["a", "b", "c", 1, {"real": "2.5"}]}, {"set": [[1]]}, of(k={"set": [1]}), [{"set": [1]}],
]

# expressions as a format writes them, for the parentheses that NSPredicate prints
ARITHMETIC = [
    "-1", "- 1", "-(1)", "--1", "-(-1)", "-1.0", "-0", "-0.0", "-a", "--a", "-(-a)", "---a", "a - -1", "a - (-1)", "a - -b", "a - (-b)", "a + -b", "-a - b", "-(a - b)", "-(a + b)", "-a ** 2", "(-a) ** 2", "-(a ** 2)", "a ** -2", "a ** -b", "2 ** a ** 2", "(2 ** a) ** 2", "2 ** (a ** 2)", "a - b - c",
    "(a - b) - c", "a - (b - c)", "a - (b + c)", "a + b + c", "a + (b + c)", "(a + b) * c", "a + b * c", "(a * b) + c", "a * (b * c)", "a / b / c", "a / (b / c)", "a / (b * c)", "(a - b) / c", "a * (b + c) - 1", "(a + 1) ** (b - 1)", "1 + 2", "1 + 2 * 3", "(1 + 2) * 3", "a * -1", "-1 * a", "-1 ** 2",
    "(a)", "((a))", "(1)", "(a).k", "(a + b)[0]", "{a, -b}", "{(a + b), c}", "abs:(-a)", "abs:(a - (b - c))", "sum:({a, b})", "sum:({1, 2})", "max:(l)", "-sum:({a, b})", "a + sum:({b, c})", "FUNCTION(t, 'lowercaseString')", "FUNCTION(t, 'lowercaseString').length", "FUNCTION(t, 'stringByAppendingString:', 'x')",
    "CAST(a, 'NSString')", "CAST(-1, 'NSString')", "CAST(a + b, 'NSString')", "-CAST(a, 'NSNumber')", "SUBQUERY(l, $i, $i == 'x')", "SUBQUERY(l, $i, $i == 'x').@count", "SUBQUERY(l, $i, $i == 'x' AND $i != 'y')", "SUBQUERY(l, $i, NOT $i == 'x' OR $i == 'y')", "SUBQUERY(l, $i, $i == 'x').@count - 1", "$v", "$v.k", "-$n", "$v.k - $n", "$v['k']",
    "SELF", "SELF.a", "self.a", "SELF['a']", "n.k", "n['k']", "n.'k'", "n.'b c'", "l[0]", "l[FIRST]", "l[LAST]", "l[SIZE]", "n[t]", "n.k[0]", "(n.k)[0]", "l.@count", "#a", "#self", "n.#k", "nil", "NULL", "TRUE", "NO", "{}", "{nil}", "{1}", "{1, 2}", "{1, a}", "{{1}, {a}}", "{'a', \"b\"}", "0x1F", "1e3", "1.50", ".5", "0b11", "0o17", "1_000", "bitwiseAnd:with:(a, b)", "a & b", "a | b ^ c", "~a",
    "distanceToLocation:fromLocation:(a, b)", "TERNARY(a == 1, 'x', 'y')", "ANYKEY", "l UNION l", "$x := 1", "random()", "now()",
]
# predicates as a format writes them
GROUPS = [
    "a == 1 AND (b == 2 OR c == 3) AND a == 1", "(a == 1 AND b == 2) OR c == 3", "a == 1 AND b == 2 OR c == 3", "a == 1 OR b == 2 AND c == 3", "(a == 1 OR b == 2) AND (b == 2 OR c == 3)", "a == 1 AND (b == 2 OR (c == 3 AND a == 1))", "a == 1 AND ((b == 2 OR (c == 3 AND a == 1)) AND b == 2)",
    "NOT a == 1", "NOT (a == 1)", "NOT (a == 1 AND b == 2)", "NOT (a == 1 OR b == 2)", "NOT a == 1 AND b == 2", "NOT (NOT a == 1)", "NOT NOT NOT a == 1", "NOT (NOT a == 1 AND b == 2)", "(NOT a == 1) OR NOT b == 2", "NOT (a == 1 AND NOT (b == 2 OR c == 3))", "NONE l == 'x'", "NOT ANY l == 'x'", "NOT NONE l == 'x'", "NONE l == 'x' AND a == 1",
    "TRUEPREDICATE", "NOT TRUEPREDICATE", "NOT FALSEPREDICATE", "TRUEPREDICATE AND FALSEPREDICATE", "TRUEPREDICATE OR (FALSEPREDICATE AND TRUEPREDICATE)", "ANY l == 'x'", "SOME l == 'x'", "ALL l != 'x'", "ANY l ==[c] 'abc'", "NOT ALL l ==[cd] 'abc'", "t BETWEEN {'A', 'B'}", "a BETWEEN {1, b}", "a BETWEEN {-1, 1 + 1}", "NOT a BETWEEN {1, 2}", "a IN {1, 2}", "NOT a IN {1, 2}", "a in l", "t IN[cd] l",
    "l CONTAINS 'x'", "l CONTAINS[cdn] 'x'", "t CONTAINS[n] 'x'", "t ==[l] 'x'", "t ==[cl] 'x'", "t ==[dc] 'x'", "t ==[ndlc] 'abc'", "t LIKE[c] 'a*'", "t MATCHES[cd] 'a.*'", "t MATCHES '\\\\w+'", "t BEGINSWITH[n] 'A'", "t ENDSWITH[cdl] 'c'", "a = 1", "a <> 1", "a => 1", "a =< 1", "a == 1 && !(b == 2) || c == 3",
]

# what a subscript is when it's read from the object or a variable
INDEXED = {"dictionary": {"a": 1, "t": "k", "n": {"dictionary": {"k": 5, "FIRST": 6, "1": 7}}, "l": [7, 8, 9], "d": {"real": "1.5"}, "b": True, "i": -1, "s": "1", "f": "FIRST", "big": 9, "e": [], "when": {"date": DATES[0]}, "z": None}}
SUBSCRIPTS = [
    "{4, 5}[a]", "l[a]", "n[t]", "n[a]", "n[f]", "n[s]", "n[b]", "n[d]", "n[l]", "n[zz]", "n[z]", "n[SELF]", "l[t]", "l[f]", "l[s]", "l[b]", "l[d]", "l[i]", "l[big]", "l[l]", "l[zz]", "l[z]", "l[SELF]", "l[when]", "t[a]", "a[a]", "e[a]", "e[zz]", "zz[a]", "zz[zz]", "z[a]", "l[n.k]", "l[$w]", "n[$v]", "n[$nope]", "l[a + 1]", "l[1.5]", "n[t][a]", "n['k'][a]",
    "SUBQUERY(l, $x, $x > 7)[a]", "{}[a]", "{nil}[zz]", "{{1, 2}, {3}}[a][FIRST]", "n.(t)", "l[a].description",
]
# values that only a difference of a release was known of, not what it says instead
VALUES = [
    "'\\u0041'", "'\\u00e9'", "'\\u4e2d'", "'a\\u0041b'", "'\\U00000041'", "'\\U0001f600'", "'\\ud83d\\ude00'", "'\\ud83d'", "'\\ude00'", "'\\x41'", "'\\xe9'", "'\\101'", "'\\351'", "'\\u0'", "'\\u'", "'\\U0041'", "'\\u00e9\\u0301'", "'\\u6162'",
    *["%s(%s)" % (name, items) for name in ["max:", "min:", "median:"] for items in ["{1, 2}", "{2, 1}", "{1, 5, 2}", "{5, 1, 2}", "{1, 2, 5}", "{1, 2, 3, 4}", "{4, 3, 2, 1}", "{2, 2}", "{1, 5, 5, 2}", "{3}", "{-1, -2, -3}", "{1.5, 1, 2.5}", "{4, 9, 3, 8, 7}", "l", "{a, big, d}"]],
    "CAST(nil, 'NSString')", "CAST(z, 'NSString')", "CAST(zz, 'NSString')", "CAST($nope, 'NSString')", "CAST($z, 'NSString')", "CAST(when, 'NSString')", "when.description",
]

# strings that aren't an identifier, as keys and as the names of variables
KEYS = [
    "a", "a.b", "n.k", "b c", "n.b c", "", "a.", ".a", ".", "a..b", "@count", "l.@count", "l.@count.x", "@sum.a", "self", "SELF", "self.a", "a.self", "Self", "first", "FIRST", "last", "SIZE", "l.first", "#a", "#self", "a.#b", "1a", "a1", "_a", "a-b", "a:b", "and", "AND", "n.and", "in", "like.or", "nil", "null", "TRUE", "yes", "n.nil", "any", "between", "cast",
    "function", "subquery", "l[0]", "n['k']", "\u00e9", "\u4e2d.\u6587", "\U0001f600", "$a", "a$b", "%K", "%@", "a'b", 'a"b', "a\\b", "a\nb", "a\tb", "a\0b", "(a)", "a+b", " a", "a ", "a,b",
]
NAMES = ["x", "X", "", "$x", "x y", "\u00e9", "self", "1", "x.k", "and", "#x", "_", "x\n"]

# words of the format language, for which of them get a # as a key: the ones that the parser reserves, then ones that it reads only in some places or not at all
WORDS = """AND OR NOT ALL ANY SOME NONE IN LIKE MATCHES CONTAINS BEGINSWITH ENDSWITH BETWEEN NULL NIL SELF TRUE YES FALSE NO FIRST LAST SIZE ANYKEY SUBQUERY FETCH CAST FUNCTION TERNARY TRUEPREDICATE FALSEPREDICATE UNION INTERSECT MINUS
INTERSECTION APPLY TOKENMATCHES UTI-EQUALS UTI-CONFORMS-TO EQUALS CD C N L COUNT SUM NOW RANDOM INDEX KEY WHERE IF THEN ELSE""".split()
# letters that aren't ASCII and have one that is as their upper case or without the difference of case
FOLDED = ["\u017felf", "f\u0131rst", "\ufb01rst", "li\u212ae", "\uff21\uff2e\uff24", "\u00e5nd", "in\u0301"]
IN_FORMATS = ["first", "last", "size", "true", "false", "nil", "null", "self", "yes", "no"]


def words():
    """Keys that are words of the format language, as (name, key)."""
    for w in WORDS:
        for i, one in enumerate(dict.fromkeys([w, w.lower(), w.capitalize(), w[0].lower() + w[1:]])):
            yield "%s:%d" % (w.lower(), i), one
    for i, w in enumerate(FOLDED):
        yield "folded:%d" % i, w


# Every word that is a value is a key here too, with a value of its own, so that an answer shows which of the two was read.
MEANINGS = {
    **{"first": "a", "last": 3, "size": 10, "FIRST": "A", "SIZE": 11, "true": 4, "TRUE": 44, "yes": 8, "no": 7, "false": 9, "nil": 5, "null": "first", "self": 1},
    "name": {"dictionary": {"first": "a", "last": "b", "size": 2, "true": 1, "no": 3, "nil": 1, "null": 2}},
    "items": [{"dictionary": {"size": 10, "first": 1}}, {"dictionary": {"size": 1}}],
    **{"s": "abc", "n": 5, "l": [1, 2], "e": [], "z": None, "d": {"date": "2020-01-01T00:00:00Z"}, "b": {"data": "YQ=="}},
}


def meanings():
    """The lines of words.txt, which are formats, and expressions after an E."""
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "words.txt")) as lines:
        for line in lines:
            line = line.rstrip("\n")
            yield {"expression": line[2:]} if line.startswith("E ") else {"format": line}


def complements():
    a, two, plus, times = key("a"), constant(2), "add:to:", "multiply:by:"
    not_a = function("onesComplement:", a)
    of = [two, constant(-2), constant({"real": "2.5"}), a, key("n.k"), variable("n"), function(plus, a, two), function(times, a, two), function("from:subtract:", constant(0), a), not_a, function("onesComplement:", not_a), function("bitwiseAnd:with:", a, two), function("abs:", a), aggregate(a, two), function("objectFrom:withIndex:", key("l"), constant(0))]
    yield from [function("onesComplement:", x) for x in of]
    yield from [function(name, *sides) for name in [plus, times, "raise:toPower:", "bitwiseOr:with:"] for sides in [(not_a, two), (two, not_a)]]


def long_arguments():
    """Functions with arguments of about the length from which 10.4 writes them over several lines, as (name, expression, object). Each is that many characters long with the commas, the spaces and the quotes, but without the parentheses. The object has all of the keys, since some functions end the process there when a number is missing."""
    for n in range(68, 85):
        yield "string:%d" % n, function("abs:", constant("s" * (n - 2))), None
        yield "accents:%d" % n, function("abs:", constant("\u00e9" * (n - 2))), None
        k = "k" * n
        yield "key:%d" % n, function("abs:", key(k)), {k: 1}
        yield "sum:%d" % n, function("add:to:", constant(1), function("abs:", key(k))), {k: 1}
        rest = "k" * (n - 6)
        yield "inner:%d" % n, function("abs:", function("abs:", key(rest))), {rest: 1}
        yield "subscript:%d" % n, function("abs:", function("objectFrom:withIndex:", constant([1]), key("k" * (n - 5)))), {"k" * (n - 5): 0}


def values():
    for i, s in enumerate(STRINGS):
        yield "string:%d" % i, s
    for r in REALS:
        yield "real:" + r.lstrip("+").lower(), {"real": r}
    for w in WHOLES:
        yield "whole:%s" % w, w
    for f in FLOATS:
        yield "float:%s" % f, {"float": f}
    for d in DECIMALS:
        yield "decimal:%s" % d, {"decimal": d}
    for i, d in enumerate(DATES):
        yield "date:%d" % i, {"date": d}
    for i, d in enumerate(DATA):
        yield "data:%d" % i, {"data": d}
    for i, c in enumerate(COLLECTIONS):
        yield "collection:%d" % i, c
    yield "nil", None


def compounds():
    a, b, c = (compare(key(k), constant(n)) for k, n in [("a", 1), ("b", 1), ("c", 3)])
    inner = [a, TRUE, FALSE, both(a, b), either(a, b), negate(a), both(), either(), both(a), either(a), negate(both(a, b)), negate(both()), both(both()), compare(key("l"), constant("x"), modifier=2)]
    for x in inner:
        yield from [x, negate(x), both(x), either(x), both(x, c), either(x, c), both(c, x), either(c, x), negate(both(x, c)), negate(either(x)), both(either(x, c), a), either(both(x, c), a), both(both(x, c), a), either(either(x, c), a), negate(negate(x)), negate(negate(negate(x)))]
    yield from [both(x, y) for x in inner[3:6] for y in inner[3:6]]
    yield from [either(x, y) for x in inner[3:6] for y in inner[3:6]]
    yield from [either(both(either(a, b), c), both(a, either(both(b, c), a))), both(a, b, c, a, b), either(a, both(), negate(either())), compound(0), compound(0, TRUE, FALSE), compound(0, a, b), compound(0, both(a, b), c), compound(3, a), compound(3, a, b), compound(3), compound(4, a)]


def expressions():
    a, b, c, n = key("a"), key("b"), key("c"), constant(2)
    minus, plus, times, over, power = "from:subtract:", "add:to:", "multiply:by:", "divide:by:", "raise:toPower:"
    names = [minus, plus, times, over, power]
    zero = constant(0)
    for one in names:
        yield from [function(one, a, b), function(one, n, constant(3)), function(one, constant(-1), a), function(one, a, constant(-1)), function(one, constant({"real": "-1.5"}), n), function(one, zero, a), function(one, function(minus, zero, a), b), function(one, a, function(minus, zero, b)), function(one, aggregate(a, b), n)]
        for other in names:
            yield from [function(one, function(other, a, b), c), function(one, a, function(other, b, c)), function(minus, zero, function(one, a, function(other, b, c)))]
    yield from [function(minus, zero, zero), function(minus, zero, n), function(minus, zero, constant(-2)), function(minus, constant({"real": "0"}), a), function(minus, zero, function(minus, zero, a)), function(minus, zero, function(minus, zero, function(minus, zero, a))), function(minus, zero, constant(None)), function(minus, zero, constant("x"))]
    for name in ["sum:", "count:", "min:", "max:", "average:", "median:", "mode:", "stddev:"]:
        yield from [function(name, constant([1, 2, 2])), function(name, aggregate(a, b)), function(name, key("l")), function(name, constant([]))]
    for name in ["sqrt:", "log:", "ln:", "exp:", "floor:", "ceiling:", "abs:", "trunc:", "onesComplement:", "uppercase:", "lowercase:", "noindex:", "length:", "canonical:"]:
        yield from [function(name, a), function(name, constant(-2)), function(name, constant("aB")), function(name, function(minus, zero, a))]
    for name in ["modulus:by:", "bitwiseAnd:with:", "bitwiseOr:with:", "bitwiseXor:with:", "leftshift:by:", "rightshift:by:", "distanceToLocation:fromLocation:"]:
        yield from [function(name, a, b), function(name, constant(5), n)]
    yield from [function("nonsense:", a), function("sum:"), function("", a), function("abs", a), function("sum", key("l")), function("CAST", a, constant("NSString")), function("FUNCTION", a, constant("description"))]
    for to in ["NSString", "NSNumber", "NSDate", "Nope"]:
        yield from [function("castObject:toType:", a, constant(to)), function("castObject:toType:", constant("5"), constant(to)), function("castObject:toType:", function(plus, a, b), constant(to))]
    for operand in [key("t"), constant("aBc"), variable("x"), SELF, function("uppercase:", key("t")), aggregate(a, b), function(minus, zero, a), subquery(key("l"), "i", TRUE), key("n")]:
        yield from [function("description", operand=operand), function("lowercaseString", operand=operand), function("stringByAppendingString:", constant("z"), operand=operand)]
        yield from [function("valueForKeyPath:", x, operand=operand) for x in [constant("length"), constant("k"), key("k"), SELF, constant("@count"), constant("k.j"), constant(""), function("objectFrom:withIndex:", constant("k"), zero)]]
        yield function("valueForKey:", constant("k"), operand=operand)
        yield from [function("objectFrom:withIndex:", operand, x) for x in [zero, constant("k"), constant(-1), constant("FIRST"), key("a"), SELF, constant({"real": "0"})]]
    for items in [[], [constant(1)], [constant(1), constant("a"), constant(None)], [a], [a, constant([1, 2])], [aggregate(), aggregate(a)], [aggregate(constant(1))], [SELF], [variable("x"), b], [function(plus, a, b)], [constant({"dictionary": {"k": 1}}), a], [subquery(key("l"), "i", TRUE)]]:
        yield aggregate(*items)
    i = compare(variable("i"), constant("x"))
    for predicate in [TRUE, i, negate(i), both(i, i), either(both(i, i), i), both(), negate(both(i, i)), compare(key("a"), constant(1)), compare(subquery(key("l"), "j", i), constant(None))]:
        yield from [subquery(key("l"), "i", predicate), subquery(constant(["x", "y"]), "i", predicate), subquery(aggregate(a, constant("x")), "i", predicate), function("count:", subquery(key("l"), "i", predicate))]
    yield from [subquery(key("l"), name, compare(variable(name), constant("x"))) for name in NAMES]
    yield from [{"any_key": {}}, sets("union_set", key("l"), key("l")), sets("intersect_set", key("l"), constant(["x"])), sets("minus_set", constant([1, 2]), aggregate(a)), sets("union_set", sets("minus_set", key("l"), key("l")), key("l")), {"conditional": {"predicate": compare(a, constant(1)), "true_expression": constant("x"), "false_expression": key("b")}}, {"conditional": {"predicate": both(TRUE, FALSE), "true_expression": a, "false_expression": function(plus, a, b)}}]


# deep and long is what a printer that goes down with each level, or copies what it has at each, is slow at or can't do
def large():
    a = compare(key("a"), constant(1))
    down, mixed, left, right, minus, items = a, a, key("a"), key("a"), key("a"), constant(1)
    for i in range(100):
        down, mixed = negate(down), compound(1 + i % 2, a, mixed)
        left, right, minus = function("from:subtract:", left, constant(i)), function("from:subtract:", constant(i), right), function("from:subtract:", constant(0), minus)
        items = aggregate(items)
    yield from [("nots", down), ("mixed", mixed), ("wide", both(*[a] * 400)), ("wide-or", either(*[both(a, a)] * 200))]
    yield from [(name, compare(e, constant(1))) for name, e in [("left", left), ("right", right), ("minus", minus), ("lists", items), ("list", constant(list(range(500)))), ("aggregate", aggregate(*[key("a")] * 300)), ("path", key(".".join(["a"] * 200)))]]


def questions():
    def ask(name, view=None, other=None, object=OBJECT, variables=VARIABLES, **more):
        request = {**({"view": flat(view)} if view else {}), **({"other": flat(other)} if other else {}), **more, "object": object, "variables": variables}
        return {"id": "text:" + name, "request": json.dumps(request)}

    a = key("a")
    for name, v in values():
        yield ask("argument:" + name, format="a == %@", arguments=[{"value": v}])
        yield ask("built:" + name, compare(a, constant(v)))
        yield ask("aggregate:" + name, compare(a, aggregate(constant(v), a)))
        yield ask("list:" + name, compare(a, constant([v])))
        yield ask("member:" + name, compare(a, constant({"dictionary": {"k": v}})))
    for i, s in enumerate(LITERALS):
        yield ask("literal:%d" % i, format="t == " + s)
    for i, e in enumerate(ARITHMETIC):
        yield ask("format:%d" % i, format=e + " == 1")
        yield ask("expression:%d" % i, expression=e)
    for name, group in [("subscript", SUBSCRIPTS), ("value", VALUES)]:
        for i, e in enumerate(group):
            yield ask("%s:%d" % (name, i), expression=e, object=INDEXED, variables={"w": 2, "v": "k", "z": None})
    for i, f in enumerate(GROUPS):
        yield ask("group:%d" % i, format=f)
    for i, k in enumerate(KEYS):
        yield ask("key:%d" % i, compare(key(k), constant(1)))
        yield ask("key-argument:%d" % i, format="%K == 1", arguments=[{"keypath": k}])
        yield ask("key-of-variable:%d" % i, compare(function("valueForKeyPath:", constant(k), operand=variable("v")), constant(1)))
    for i, n in enumerate(NAMES):
        yield ask("variable:%d" % i, compare(variable(n), constant(1)), variables={n: 1})
    for i, p in enumerate(compounds()):
        yield ask("compound:%d" % i, p)
    for i, e in enumerate(expressions()):
        yield ask("made:%d" % i, compare(e, constant(1)))
    for operator in [*range(15), 50, 97, 98, 99, 100, 101, 1000]:
        right = constant(["abd", "x"]) if operator in (10, 100) else constant("abc")
        for options in [*range(16), 16, 4096] if operator in (4, 8, 99, 100) else [0, 1, 2, 3, 4, 7, 8, 15]:
            yield ask("operator:%d:%d" % (operator, options), compare(key("t"), right, operator, 0, options))
        for modifier in [1, 2, 3]:
            for options in [0, 5]:
                yield ask("modifier:%d:%d:%d" % (operator, modifier, options), compare(key("l"), right, operator, modifier, options))
    # whether the options of a BETWEEN are part of it
    for options in [0, 1, 4, 15]:
        yield ask("between-equal:%d" % options, compare(key("t"), constant(["a", "b"]), 100, 0, options), compare(key("t"), constant(["a", "b"]), 100))
    numbers = [("nan", {"real": "NaN"}), ("inf", {"real": "+Inf"}), ("zero", {"real": "0"}), ("minus-zero", {"real": "-0"}), ("whole-zero", 0), ("false", False), ("one", 1), ("nil", None)]
    for one, x in numbers:
        for other, y in numbers:
            yield ask("equal:%s:%s" % (one, other), compare(a, constant(x)), compare(a, constant(y)))
    for name, wrap in [("list", lambda v: constant([v])), ("member", lambda v: constant({"dictionary": {"k": v}})), ("aggregate", lambda v: aggregate(constant(v), a)), ("argument", lambda v: function("abs:", constant(v))), ("operand", lambda v: function("description", operand=constant(v)))]:
        for one, other in [("nan", "nan"), ("nan", "one"), ("one", "one"), ("zero", "minus-zero"), ("false", "whole-zero"), ("nil", "nil")]:
            yield ask("equal:%s:%s:%s" % (name, one, other), compare(a, wrap(dict(numbers)[one])), compare(a, wrap(dict(numbers)[other])))
    for name, p in large():
        yield ask("large:" + name, p)
    # numbers of the same value in two collections
    alike = [("whole-real", 1, {"real": "1"}), ("whole-true", 1, True), ("real-true", {"real": "1"}, True), ("whole-false", 0, False), ("whole-zero", 0, {"real": "0"}), ("whole-minus-zero", 0, {"real": "-0"}), ("zeros", {"real": "0"}, {"real": "-0"}), ("large", 2**53 + 1, {"real": "9007199254740992"}), ("nans", {"real": "NaN"}, {"real": "NaN"})]
    for one, x, y in alike:
        for name, wrap in [("alone", lambda v: v), ("list", lambda v: [v]), ("member", lambda v: {"dictionary": {"k": v}}), ("deep", lambda v: [[v]])]:
            yield ask("alike:%s:%s" % (name, one), compare(a, constant(wrap(x))), compare(a, constant(wrap(y))))
            yield ask("alike-values:%s:%s" % (name, one), format="$x == $y AND $y == $x", variables={"x": wrap(x), "y": wrap(y)})
            yield ask("alike-in:%s:%s" % (name, one), format="$x IN $y", variables={"x": wrap(x), "y": [wrap(y)]})
    for name, k in words():
        yield ask("word:" + name, compare(key(k), constant(1)))
        yield ask("word-second:" + name, compare(key("a." + k), constant(1)))
        yield ask("word-argument:" + name, format="%K == 1", arguments=[{"keypath": k}])
        yield ask("word-second-argument:" + name, format="%K == 1", arguments=[{"keypath": "a." + k}])
    for w in IN_FORMATS:
        for case, one in [("lower", w), ("upper", w.upper())]:
            for name, form in [("alone", "%s == 1"), ("dot", "a.%s == 1"), ("dots", "a.%s.b == 1"), ("before", "%s.a == 1"), ("subscript", "l[%s] == 1"), ("subscript-dot", "n.l[%s].a == 1"), ("subscript-sharp", "l[#%s] == 1"), ("sharp", "#%s == 1"), ("dot-sharp", "a.#%s == 1"), ("right", "a == %s")]:
                yield ask("word-format:%s:%s:%s" % (name, w, case), format=form % one)
    # one of the words in quotes is a key, and NSNull is an object that a key path is read from
    quoted = {"dictionary": {"a": {"dictionary": {"b": 1, "SIZE": 9, "FIRST": None}}, "l": [3], "s": "xy", "z": None}}
    for w in ["SIZE", "FIRST", "LAST", "size"]:
        for i, form in enumerate(["a['%s'] == 9", "a['%s'] == nil", "l['%s'] == 3", "s['%s'] == 2", "z['%s'] == nil", "x['%s'] == nil", "a['%s'].x == nil", "z.a['%s'] == nil"]):
            yield ask("quoted:%s:%d" % (w, i), format=form % w, object=quoted)
    for i, f in enumerate(["z.self == nil", "z.#self == nil", "z.'self' == nil", "z.x.self == nil", "z.self.x == nil", "z.nil == nil", "z.l[0] == nil", "z.l[9] == nil", "z.s[0] == nil", "z.a['x'] == nil", "z.size[0] == nil", "z.self[0] == nil", "x.self == nil", "x.l[0] == nil", "x.l[9] == nil", "x.size[0] == nil"]):
        yield ask("null-path:%d" % i, format=f, object=quoted)
    # a SUBQUERY whose collection reads a variable of the one around it, or of one inside, or one that is passed in
    apps = {"dictionary": {"apps": [{"dictionary": {"n": "a", "v": ["4.1", "4.2"], "k": 2}}, {"dictionary": {"n": "b", "v": ["5"], "k": 1}}], "l": [1, 2, 3]}}
    for i, f in enumerate([
        "SUBQUERY(apps, $a, SUBQUERY($a.v, $v, $v BEGINSWITH '4').@count == $a.k).@count == 1", "SUBQUERY(SUBQUERY(l, $x, $x > 1), $y, $y > 2).@count == 1", "SUBQUERY(SUBQUERY(l, $y, $y > 1), $y, $y > 2).@count == 1",
        "SUBQUERY(apps, $a, SUBQUERY($a.v, $v, $v != $x).@count == 2).@count == 1", "SUBQUERY(apps, $a, SUBQUERY(SUBQUERY($a.v, $v, $v != '4.1'), $w, $w != '5').@count == 1).@count == 1",
        "SUBQUERY(apps, $a, SUBQUERY({$a.k, $n}, $v, $v == 1).@count == 1).@count == 1", "SUBQUERY(apps, $a, SUBQUERY($a.v, $a, $a == '5').@count == 1).@count == 1", "SUBQUERY(apps, $a, SUBQUERY($b.v, $v, $v == '5').@count == 1).@count == 1",
        "SUBQUERY(apps, $a, SUBQUERY($v.k, $v, $v == '5').@count == 1).@count == 1", "SUBQUERY(apps, $a, $a.v[0] IN SUBQUERY($a.v, $v, $v != '5')).@count == 1", "SUBQUERY({$n}, $a, $a == 2).@count == 1", "SUBQUERY(l, $n, SUBQUERY({$n}, $v, $v == 2).@count == 1).@count == 1",
    ]):
        yield ask("nested:%d" % i, format=f, object=apps)
    for i, e in enumerate(complements()):
        yield ask("complement:%d" % i, compare(e, constant(1)))
    for i, e in enumerate(["~2", "~-2", "~a", "~n.k", "~$n", "~(a + 2)", "~(a * 2)", "~a + 2", "~~a", "~~~a", "~(-a)", "-~a", "~l[0]", "~abs:(a)"]):
        yield ask("complement-format:%d" % i, format=e + " == 1")
    parts = [compare(key(k), constant(n)) for k, n in [("a", 1), ("b", 2), ("c", 3)]]
    for kind, name in enumerate(["not", "and", "or"]):
        for n in range(4):
            yield ask("parts:%s:%d" % (name, n), compound(kind, *parts[:n]))
            yield ask("parts-inside:%s:%d" % (name, n), either(both(compound(kind, *parts[:n]), parts[0]), parts[1]))
    # nil is what a view has for NSNull, so it's an argument or the value of a variable here
    for i, f in enumerate(["$x == 1", "a == $x", "$x IN l", "{$x, 1} == l", "$x.k == 1", "a == 1 AND $x != nil", "abs:($x) == 1", "CAST($x, 'NSString') == nil"]):
        yield ask("null:%d" % i, format=f, variables={"x": None})
        yield ask("null-argument:%d" % i, format=f.replace("$x", "%@"), arguments=[{"value": None}])
    for name, e, keys in long_arguments():
        yield ask("long:" + name, compare(e, constant(1)), object={"dictionary": keys or {}})
    day, other_day = {"date": DATES[0]}, {"date": DATES[3]}
    sized = [
        ("dictionary-2", of(b=1, a="x")), ("dictionary-3", of(c=1, a="x", b={"real": "2.5"})), ("dictionary-3-words", of(first="a b", last="c", size="d")), ("dictionary-dates", of(a=day, b=other_day)),
        ("set-2", {"set": ["b", "a"]}), ("set-3", {"set": ["c", "a", "b"]}), ("set-3-numbers", {"set": [3, 1, 2]}), ("set-dates", {"set": [day, other_day]}),
        ("date", [day]), ("dates", [day, other_day]), ("date-and-string", [day, "a b"]), *[("data-%d" % n, {"data": base64.b64encode(bytes(range(97, 97 + n))).decode()}) for n in [0, 1, 7, 8, 9, 15, 16, 17, 23, 24, 25, 26, 32, 33, 100]],
    ]
    for name, v in sized:
        yield ask("sized:argument:" + name, format="a == %@", arguments=[{"value": v}])
        yield ask("sized:built:" + name, compare(a, constant(v)))
        yield ask("sized:list:" + name, compare(a, constant([v])))
        yield ask("sized:member:" + name, compare(a, constant(of(k=v))))


    for i, q in enumerate(meanings()):
        yield ask("meaning:%d" % i, **q, object={"dictionary": MEANINGS}, variables={"v": of(first="a", k=1), "x": 1})


def main():
    for q in questions():
        print(json.dumps(q))


if __name__ == "__main__":
    main()
