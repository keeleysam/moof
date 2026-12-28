"""Compiled predicates: the NSPredicate class and its errors."""

import copy
import datetime as dt
import json
import pickle
import threading
import unittest
from unittest import mock

from moof import _bridge
from moof.foundation import _compiled
from moof.foundation import (
    ErrorCode,
    PredicateResult,
    PredicateEvaluationError,
    KeyPath,
    NSComparisonPredicate,
    NSCompoundPredicate,
    NSCompoundPredicateType,
    NSExpression,
    NSPredicate,
    PredicateParseError,
    PredicateError,
    PredicateWarning,
    evaluate_predicate,
    parse_predicate,
    releases,
)

UTC = dt.timezone.utc


def spy():
    """Records every (op, request) that reaches the library, and lets it through."""
    real = _bridge.call_json
    calls = []

    def record(op, request):
        calls.append((op, json.loads(request)))
        return real(op, request)

    return calls, mock.patch.object(_bridge, "call_json", record)


def forget_everything():
    """Compiles more predicates than the library remembers, so that every earlier id is forgotten."""
    for i in range(1100):
        NSPredicate.predicate_with_format("forgotten == %@", i)


class CompileTests(unittest.TestCase):
    def test_compile_once_and_evaluate_objects(self):
        p = NSPredicate.predicate_with_format("name BEGINSWITH[c] %@", "mac")
        objects = [{"name": "Mac mini"}, {"name": "iPad"}, {"name": "macbook"}]
        self.assertEqual([p.evaluate_with_object(o) for o in objects], [True, False, True])
        self.assertIs(p(objects[0]), True)
        self.assertEqual(list(filter(p, objects)), [objects[0], objects[2]])

    def test_variables_key_paths_and_now(self):
        p = NSPredicate.predicate_with_format("%K == $v AND now() == %@", KeyPath("a"), dt.datetime(2026, 1, 2, tzinfo=UTC))
        self.assertTrue(p.evaluate_with_object({"a": 1}, {"v": 1}, now=dt.datetime(2026, 1, 2, tzinfo=UTC)))
        self.assertTrue(p({"a": 1}, {"v": 1}, now="2026-01-02T00:00:00Z"))
        self.assertFalse(p({"a": 1}, {"v": 2}, now="2026-01-02T00:00:00Z"))

    def test_predicate_with_value(self):
        self.assertIs(NSPredicate.predicate_with_value(True).evaluate_with_object(), True)
        self.assertIs(NSPredicate.predicate_with_value(False).evaluate_with_object(), False)
        self.assertEqual(NSPredicate.predicate_with_value(False), NSPredicate.predicate_with_format("FALSEPREDICATE"))
        with self.assertRaises(TypeError):
            NSPredicate.predicate_with_value(1)

    def test_release_and_warnings(self):
        latest = next(r.name for r in releases() if r.default)
        for release in (None, ""):
            p = NSPredicate.predicate_with_format("a == 1", release=release)
            self.assertEqual(p.release, latest)
            self.assertEqual(p.warnings, ())
        p = NSPredicate.predicate_with_format("a == 4", release="15.5")
        self.assertNotEqual(p.release, "15.5")
        self.assertIsInstance(p.warnings[0], PredicateWarning)
        self.assertEqual(p.warnings[0].code, ErrorCode.RELEASE_NOT_RECORDED)
        # a plain evaluate_with_object still answers, and the detailed form shows the warning
        self.assertIs(p.evaluate_with_object({"a": 4}), True)
        self.assertEqual(p.evaluate_detailed({"a": 4}).warnings, p.warnings)
        with self.assertRaises(TypeError):
            NSPredicate.predicate_with_format("a == 1", release=27)

    def test_detailed_matches_the_one_shot_function(self):
        p = NSPredicate.predicate_with_format("a == $v", release="15.5")
        for variables in ({"v": 1}, None):
            self.assertEqual(p.evaluate_detailed({"a": 1}, variables), evaluate_predicate("a == $v", {"a": 1}, variables, release="15.5"))

    def test_immutable_and_no_constructor(self):
        with self.assertRaisesRegex(TypeError, "predicate_with_format"):
            NSPredicate("a == 1")
        with self.assertRaisesRegex(TypeError, "predicate_with_format"):
            NSPredicate()
        p = NSPredicate.predicate_with_format("a == 1")
        for name in ("release", "warnings", "canonical_format", "_key", "anything"):
            with self.subTest(name=name), self.assertRaises(AttributeError):
                setattr(p, name, None)
        with self.assertRaises(AttributeError):
            del p._key
        self.assertFalse(hasattr(p, "__dict__"))
        self.assertTrue(p)

    def test_subclasses_get_their_own_type(self):
        class Special(NSPredicate):
            __slots__ = ()

        p = Special.predicate_with_format("a == 1")
        for q in (p, p.with_release("27"), p.predicate_with_substitution_variables({}), pickle.loads(pickle.dumps(NSPredicate.predicate_with_format("a == 1")))):
            self.assertIsInstance(q, NSPredicate)
        self.assertIs(type(p.with_release("27")), Special)
        self.assertEqual(p, NSPredicate.predicate_with_format("a == 1"))

    def test_canonical_format_round_trips(self):
        arguments = [b"\x00\x01", dt.datetime(2001, 1, 1, 0, 0, 0, 5, tzinfo=UTC), {"b": [1.5, float("inf"), None, True]}]
        p = NSPredicate.predicate_with_format("a IN {%@, %@, %@} AND %K == 1", *arguments, KeyPath("a key"))
        format, args = p.canonical_format
        self.assertIn(KeyPath("a key"), args)
        self.assertEqual([a for a in args if isinstance(a, KeyPath)], ["a key"])
        for a in arguments:
            self.assertIn(a, args)
        self.assertTrue(NSPredicate.from_canonical(format, *args, release=p.release).same_tree(p))

    def test_a_canonical_date_finer_than_a_microsecond_keeps_its_text(self):
        text = "2001-01-01T00:00:00.123456789Z"
        cut = dt.datetime(2001, 1, 1, 0, 0, 0, 123456, tzinfo=UTC)
        wire = {"date": text}
        request = {"format": "a IN {%@, %@}", "arguments": [{"value": wire}, {"value": {"dictionary": {"d": [wire]}}}]}
        p = NSPredicate._make("compile", json.dumps(request))
        format, (date, nested) = p.canonical_format
        inner = nested["d"][0]
        for d in (date, inner):
            self.assertIsInstance(d, dt.datetime)
            self.assertEqual(d, cut)
            self.assertEqual(hash(d), hash(cut))
            self.assertEqual(repr(d), repr(cut))
        self.assertEqual(NSPredicate.from_canonical(format, date, nested, release=p.release), p)
        for other in (pickle.loads(pickle.dumps(date)), copy.copy(date), copy.deepcopy(date)):
            self.assertEqual(NSPredicate.from_canonical(format, other, nested, release=p.release), p)
        copied_format, copied = copy.deepcopy(p.canonical_format)
        self.assertEqual(NSPredicate.from_canonical(copied_format, *copied, release=p.release), p)
        # one made from it is another date, and is written as what it holds
        for derived in (date + dt.timedelta(0), date.replace(tzinfo=UTC), date.astimezone(dt.timezone(dt.timedelta(hours=1)))):
            self.assertEqual(derived, cut)
            self.assertEqual(NSPredicate.predicate_with_format("a == %@", derived), NSPredicate.predicate_with_format("a == %@", cut))
            self.assertEqual(pickle.loads(pickle.dumps(derived)), cut)

    def test_predicate_with_substitution_variables_takes_a_mapping(self):
        with self.assertRaisesRegex(TypeError, "moof: substitution_variables must be a mapping, not NoneType"):
            NSPredicate.predicate_with_format("a == $v").predicate_with_substitution_variables(None)

    def test_with_release(self):
        p = NSPredicate.predicate_with_format("a == 1")
        q = p.with_release("15.5")
        self.assertNotEqual(q.release, p.release)
        self.assertEqual(q.warnings[0].code, ErrorCode.RELEASE_NOT_RECORDED)
        self.assertEqual(q.with_release(None), p.with_release(""))
        with self.assertRaises(PredicateParseError) as raised:
            NSPredicate.predicate_with_format("a ==[c] 'x'").with_release("10.4.11")
        self.assertEqual(raised.exception.code, ErrorCode.RELEASE_DOESNT_PARSE)
        self.assertEqual(raised.exception.phase, "parse")
        self.assertIsNone(raised.exception.position)

    def test_predicate_with_substitution_variables(self):
        p = NSPredicate.predicate_with_format("a == $v AND b == $w")
        q = p.predicate_with_substitution_variables({"v": 1})
        self.assertIn("a == 1", q.canonical_format[0])
        self.assertEqual(q.warnings, ())
        old = NSPredicate.predicate_with_format("a == $v", release="10.4.11")
        self.assertEqual(old.predicate_with_substitution_variables({"v": None}).warnings[0].code, ErrorCode.SUBSTITUTION_UNCONFIRMED)
        self.assertTrue(q.evaluate_with_object({"a": 1, "b": 2}, {"w": 2}))
        with self.assertRaises(PredicateParseError) as raised:
            NSPredicate.predicate_with_format("-$v == -1", release="10.4.11").predicate_with_substitution_variables({"v": None})
        self.assertEqual(raised.exception.code, ErrorCode.SUBSTITUTION_CHANGES_ANSWER)
        with self.assertRaises(TypeError):
            p.predicate_with_substitution_variables({1: 1})


class ErrorTests(unittest.TestCase):
    def test_parse_error(self):
        with self.assertRaises(PredicateParseError) as raised:
            NSPredicate.predicate_with_format('"\U0001F600" ==')
        e = raised.exception
        self.assertIsInstance(e, PredicateError)
        self.assertIsInstance(e, ValueError)
        self.assertIs(e.code, ErrorCode.EXPECTED_VALUE)
        self.assertEqual(e.phase, "parse")
        self.assertEqual(e.position, 6)
        self.assertEqual(str(e), e.message)

    def test_release_error(self):
        with self.assertRaises(PredicateParseError) as raised:
            NSPredicate.predicate_with_format("a == 1", release="nonsense")
        self.assertEqual((raised.exception.code, raised.exception.phase), (ErrorCode.RELEASE_INVALID, "release"))

    def test_evaluation_error(self):
        p = NSPredicate.predicate_with_format("a == $v", release="15.5")
        with self.assertRaises(PredicateEvaluationError) as raised:
            p.evaluate_with_object({"a": 1})
        e = raised.exception
        self.assertIs(e.code, ErrorCode.VARIABLE_NOT_BOUND)
        self.assertEqual(e.phase, "evaluate")
        self.assertIsNone(e.position)
        self.assertEqual(e.warnings, p.warnings)
        detailed = p.evaluate_detailed({"a": 1})
        self.assertIsInstance(detailed, PredicateResult)
        self.assertIsNone(detailed.result)
        self.assertEqual(detailed.error.code, ErrorCode.VARIABLE_NOT_BOUND)

    def test_exceptions_pickle_and_copy(self):
        errors = [
            PredicateParseError(ErrorCode.EXPECTED_VALUE, "m", "parse", 6, (PredicateWarning("w", "n"),)),
            PredicateEvaluationError("a-code-from-later", "m", "evaluate"),
            PredicateError(ErrorCode.SUBSCRIPT_OF_NIL, "m"),
        ]
        for e in errors:
            e.extra = 1
            for other in (pickle.loads(pickle.dumps(e)), copy.copy(e), copy.deepcopy(e)):
                self.assertIs(type(other), type(e))
                self.assertEqual(other.args, e.args)
                self.assertEqual(vars(other), vars(e))

    def test_values_that_cannot_be_encoded_are_not_predicate_errors(self):
        p = NSPredicate.predicate_with_format("a == $v")
        bad = [
            lambda: NSPredicate.predicate_with_format("a == %@", object()),
            lambda: p.evaluate_with_object(object()),
            lambda: p.evaluate_with_object({"a": 1}, {"v": object()}),
            lambda: p.evaluate_with_object({"a": 1}, now=dt.datetime(2026, 1, 1)),
            lambda: NSPredicate.predicate_with_format(b"a == 1"),
            lambda: NSPredicate.evaluate_all([p, "a == 1"], {}),
            lambda: p.same_tree("a == 1"),
            lambda: p.is_equal(None),
        ]
        for i, f in enumerate(bad):
            with self.subTest(i=i), self.assertRaises(TypeError) as raised:
                f()
            self.assertNotIsInstance(raised.exception, PredicateError)

    def test_an_engine_failure_is_a_runtime_error_except_in_a_batch(self):
        p = NSPredicate.predicate_with_format("a == 1")
        failure = '{"error":{"code":"internal-error","message":"a bug","phase":"internal"},"warnings":[]}'
        with mock.patch.object(_bridge, "call_json", lambda op, request: failure):
            for f in (lambda: NSPredicate.predicate_with_format("a == 1"), lambda: p.evaluate_with_object({}), lambda: p.evaluate_detailed({}), lambda: p.evaluate_many([{}])):
                with self.assertRaisesRegex(RuntimeError, "a bug"):
                    f()
        with mock.patch.object(_bridge, "call_json", lambda op, request: '{"results":[' + failure + "]}"):
            self.assertEqual(p.evaluate_many([{}])[0].error.code, ErrorCode.INTERNAL_ERROR)


class EqualityTests(unittest.TestCase):
    def test_strict_equality_and_hashing(self):
        integer = NSPredicate.predicate_with_format("x / 7 == 1")
        real = NSPredicate.predicate_with_format("x / 7.0 == 1")
        again = NSPredicate.predicate_with_format("x / 7 == 1")
        self.assertEqual(integer, again)
        self.assertEqual(hash(integer), hash(again))
        self.assertNotEqual(integer, real)
        self.assertEqual(len({integer, real, again}), 2)
        self.assertNotEqual(integer, "x / 7 == 1")
        self.assertIs(integer.__eq__("x / 7 == 1"), NotImplemented)

    def test_is_equal_and_same_tree(self):
        one, real, two = (NSPredicate.predicate_with_format(f) for f in ("x == 1", "x == 1.0", "x == 2"))
        older = NSPredicate.predicate_with_format("x == 1", release="15.5")
        calls, patched = spy()
        with patched:
            self.assertNotEqual(one, real)
            self.assertTrue(one.is_equal(real))
            self.assertFalse(one.is_equal(two))
            self.assertFalse(one.same_tree(real))
            self.assertNotEqual(one, older)
            self.assertTrue(one.same_tree(older))
        self.assertEqual(calls, [])

    def test_is_equal_past_2_to_the_53(self):
        # as on a Mac, a real past 2^53 is equal to both of two integers that aren't equal to each other
        one, two, both = (NSPredicate.predicate_with_format(f) for f in ("a == 9007199254740992", "a == 9007199254740993", "a == 9007199254740992.0"))
        self.assertEqual([one.is_equal(both), both.is_equal(two), two.is_equal(two), one.is_equal(two)], [True, True, True, False])

    def test_is_equal_with_nan(self):
        nan = NSPredicate.predicate_with_format("x == %@", float("nan"))
        other = NSPredicate.predicate_with_format("x == 1")
        calls, patched = spy()
        with patched:
            self.assertEqual((nan.is_equal(other), other.is_equal(nan), nan.is_equal(nan)), (False, False, True))
        self.assertEqual(calls, [])
        self.assertEqual(nan, NSPredicate.predicate_with_format("x == %@", float("nan")))

    def test_pickle_and_copy(self):
        p = NSPredicate.predicate_with_format("a == %@", 1, release="15.5")
        for q in (pickle.loads(pickle.dumps(p)), copy.copy(p), copy.deepcopy(p)):
            self.assertEqual(q, p)
            self.assertEqual((q.release, q.warnings, q.canonical_format), (p.release, p.warnings, p.canonical_format))

    def test_a_changed_pickle_is_refused(self):
        data = pickle.dumps(NSPredicate.predicate_with_format("abc == 1"), protocol=4)
        self.assertIn(b'"path":"abc"', data)
        with self.assertRaises(PredicateParseError) as raised:
            pickle.loads(data.replace(b'"path":"abc"', b'"path":"abd"'))
        self.assertEqual(raised.exception.code, ErrorCode.COMPILED_SOURCE_MISMATCH)

    def test_a_pickle_that_isnt_an_encoding_is_refused_as_one(self):
        encoding = NSPredicate.predicate_with_format("abc == 1").__reduce__()[1][1]
        for text in ("", "nope", "{", encoding[:-1], encoding + "}", encoding + ',"remember":true', "null", '"' + "a" * 5 + '"'):
            # what unpickling calls
            load = pickle.dumps(_Reduced((NSPredicate, text)))
            with self.assertRaises(PredicateParseError, msg=text) as raised:
                pickle.loads(load)
            self.assertIs(raised.exception.code, ErrorCode.COMPILED_INVALID, text)

    def test_a_pickle_of_a_newer_library_says_so(self):
        encoding = NSPredicate.predicate_with_format("abc == 1").__reduce__()[1][1]
        for newer, named in (('{"version":2,"tree":[]}', "2"), (encoding.replace("27.2.1-26B131", "99.1-45A123", 1), "99.1-45A123")):
            with self.assertRaises(PredicateParseError) as raised:
                pickle.loads(pickle.dumps(_Reduced((NSPredicate, newer))))
            self.assertIs(raised.exception.code, ErrorCode.COMPILED_TOO_NEW)
            self.assertIn(named, str(raised.exception))

    def test_json_is_the_encoding_every_language_loads(self):
        moment = dt.datetime(2026, 1, 2, tzinfo=dt.timezone.utc)
        for p in (
            NSPredicate.predicate_with_format("a == %@ AND b IN %@", 2**63 - 1, [1.5, "\u00e9\U0001f600", b"\x00", moment, None], release="15.5"),
            NSPredicate.predicate_with_format("a == $x").predicate_with_substitution_variables({"x": True}),
            NSPredicate.predicate_with_value(True),
        ):
            text = p.to_json()
            self.assertEqual(json.loads(text)["version"], 1)
            # and as part of a document of the caller's, since Python's json keeps integers whole
            for stored in (text, text.encode("utf-8"), bytearray(text, "utf-8"), json.dumps(json.loads(text))):
                q = NSPredicate.from_json(stored)
                self.assertEqual(q, p)
                self.assertEqual((q.release, q.warnings, q.canonical_format, q.to_json()), (p.release, p.warnings, p.canonical_format, text))
        self.assertIs(type(Named.from_json(NSPredicate.predicate_with_value(True).to_json())), Named)

    def test_json_that_isnt_a_stored_predicate_is_refused(self):
        encoding = NSPredicate.predicate_with_format("abc == 1").to_json()
        for text, code in (
            ("", ErrorCode.COMPILED_INVALID),
            ("nope", ErrorCode.COMPILED_INVALID),
            (b"\xff", ErrorCode.COMPILED_INVALID),
            ("\ud800", ErrorCode.COMPILED_INVALID),
            (json.dumps(encoding), ErrorCode.COMPILED_INVALID),
            (encoding.replace('"path":"abc"', '"path":"abd"'), ErrorCode.COMPILED_SOURCE_MISMATCH),
            ('{"version":2}', ErrorCode.COMPILED_TOO_NEW),
        ):
            with self.assertRaises(PredicateParseError, msg=text) as raised:
                NSPredicate.from_json(text)
            self.assertIs(raised.exception.code, code, text)
        for value in (None, 1, json.loads(encoding), NSPredicate.predicate_with_value(True)):
            with self.assertRaisesRegex(TypeError, "from_json takes the str or bytes"):
                NSPredicate.from_json(value)

    def test_a_subclass_pickles_as_itself(self):
        p = Named.predicate_with_format("a == 1")
        q = pickle.loads(pickle.dumps(p))
        self.assertEqual((type(q), q, q.release), (Named, p, p.release))
        self.assertEqual(repr(q), "Named('a == 1', release=%r)" % q.release)

    def test_key_path_repr(self):
        self.assertEqual(repr(KeyPath("a.b")), "KeyPath('a.b')")
        self.assertEqual(str(KeyPath("a.b")), "a.b")

    def test_printing_gives_the_predicate_format(self):
        for format, arguments, text in (
            ("size == 10", (), "SIZE == 10"),
            ("%K == 1", (KeyPath("a key"),), "a key == 1"),
            ("d == %@", (dt.datetime(2001, 1, 1, tzinfo=UTC),), 'd == CAST(0.000000, "NSDate")'),
        ):
            with self.subTest(format=format):
                p = NSPredicate.predicate_with_format(format, *arguments)
                self.assertEqual(str(p), p.predicate_format)
                self.assertEqual("%s" % p, text)
                self.assertEqual(repr(p), "NSComparisonPredicate(%r, release=%r)" % (text, p.release))
        deep = []
        for _ in range(100):
            deep = [deep]
        self.assertTrue(repr(NSPredicate.predicate_with_format("a == %@", deep)).startswith("NSComparisonPredicate("))

    def test_printing_a_predicate_without_a_text_says_what_it_is(self):
        key = NSExpression.expression_for_key_path("a")
        odd = NSComparisonPredicate(key, NSExpression.expression_for_constant_value(1), 0, 77)
        with self.assertRaises(PredicateParseError):
            odd.predicate_format
        for text in (str(odd), repr(odd)):
            self.assertTrue(text.startswith("<NSComparisonPredicate "), text)
            self.assertRegex(text, r", with no predicateFormat: .*OperatorType 77>$")


class PlaceOfABadValueTests(unittest.TestCase):
    def test_the_error_says_where_it_is(self):
        p = NSPredicate.predicate_with_value(True)
        bad = {"a": [1, {"b c": object()}]}
        for name, call, where in (
            ("object", lambda: p.evaluate_with_object(bad), 'object["a"][1]["b c"]'),
            ("one-shot", lambda: evaluate_predicate("a == 1", bad), 'object["a"][1]["b c"]'),
            ("batch", lambda: p.evaluate_many([{}, bad]), 'object 1["a"][1]["b c"]'),
            ("evaluate_all", lambda: NSPredicate.evaluate_all([p], bad), 'object["a"][1]["b c"]'),
            ("variable", lambda: p.evaluate_with_object({}, {"x": [object()]}), 'variables["x"][0]'),
            ("substitution", lambda: p.predicate_with_substitution_variables({"x": object()}), 'variables["x"]'),
            ("argument", lambda: NSPredicate.predicate_with_format("a == %@", {"k": object()}), 'arguments[0]["k"]'),
        ):
            with self.subTest(name), self.assertRaises(TypeError) as raised:
                call()
            self.assertEqual(str(raised.exception), "moof: %s: cannot encode a value of type object" % where)
        with self.assertRaisesRegex(TypeError, r"^moof: cannot encode a value of type object$"):
            p.evaluate_with_object(object())
        itself = []
        itself.append(itself)
        with self.assertRaisesRegex(ValueError, r"^moof: value is nested more than"):
            p.evaluate_with_object(itself)


    def test_a_constant_says_where(self):
        with self.assertRaisesRegex(TypeError, r'^moof: constant_value\["y"\]: cannot encode a value of type object$'):
            NSExpression.expression_for_constant_value({"y": object()})

    def test_a_long_path_is_cut(self):
        deep = object()
        for _ in range(900):
            deep = [deep]
        p = NSPredicate.predicate_with_value(True)
        with self.assertRaises(TypeError) as raised:
            p.evaluate_with_object({"k" * 1000: deep})
        self.assertEqual(str(raised.exception), 'moof: object["%s..."]%s...: cannot encode a value of type object' % ("k" * 200, "[0]" * 6))


class ParseTests(unittest.TestCase):
    def test_parse_has_the_warnings_of_the_predicate(self):
        self.assertEqual(parse_predicate("size == 10").warnings, NSPredicate.predicate_with_format("size == 10").warnings)
        self.assertEqual([w.code for w in parse_predicate("size == 10").warnings], ["bare-word"])
        self.assertEqual(parse_predicate("a == 1").warnings, ())
        self.assertEqual(parse_predicate("a ==").warnings, ())


class _Reduced:
    """Pickles as a predicate does, with other arguments for the function that loads it."""

    def __init__(self, arguments):
        self.arguments = arguments

    def __reduce__(self):
        return NSPredicate.predicate_with_value(True).__reduce__()[0], self.arguments


class Named(NSPredicate):
    __slots__ = ()


class BatchTests(unittest.TestCase):
    def test_evaluate_many_over_a_generator(self):
        p = NSPredicate.predicate_with_format("a > 1")
        results = p.evaluate_many({"a": i} for i in range(4))
        self.assertEqual([r.result for r in results], [False, False, True, True])
        self.assertEqual(p.evaluate_many([]), [])

    def test_an_item_error_is_that_items_result(self):
        results = NSPredicate.predicate_with_format("a + 1 == 2").evaluate_many([{"a": 1}, {"a": None}, {"a": 1}])
        self.assertEqual([r.result for r in results], [True, None, True])
        self.assertEqual(results[1].error.code, ErrorCode.ARITHMETIC_WITH_NIL)

    def test_a_batch_that_fails_as_a_whole_raises(self):
        p = NSPredicate.predicate_with_format("a == 1")
        with self.assertRaises(PredicateParseError) as raised:
            p.evaluate_many([{}], now="never")
        self.assertIs(raised.exception.code, ErrorCode.REQUEST_INVALID)

    def test_an_empty_batch_has_what_it_shares_checked(self):
        p = NSPredicate.predicate_with_value(True)
        for call in (lambda: p.evaluate_many([], now="never"), lambda: NSPredicate.evaluate_all([], now="never"), lambda: NSPredicate.evaluate_all([], {}, now="never")):
            with self.assertRaises(PredicateParseError) as raised:
                call()
            self.assertIs(raised.exception.code, ErrorCode.REQUEST_INVALID)
        for now in (None, "2026-12-20T00:00:00Z", dt.datetime(2026, 12, 20, tzinfo=UTC)):
            self.assertEqual((p.evaluate_many([], now=now), NSPredicate.evaluate_all([], now=now)), ([], []))

    def test_only_the_items_count_towards_a_chunk(self):
        large = "x" * (2 << 20)
        p = NSPredicate.predicate_with_format("a == 1")
        predicates = [p, NSPredicate.predicate_with_format("a == 2")]
        for call, member in ((lambda: p.evaluate_many([{"a": 1}] * 10, {"v": large}), "objects"), (lambda: NSPredicate.evaluate_all(predicates * 5, {"a": 1, "b": large}), "compiled")):
            calls, patched = spy()
            with patched:
                self.assertEqual(len(call()), 10)
            self.assertEqual([len(request[member]) for _, request in calls], [10])

    def test_chunks_by_count_and_size_with_one_clock(self):
        p = NSPredicate.predicate_with_format("now() == now() AND a != 0")
        for objects, sizes in (([{"a": 1}] * 5000, [4096, 904]), ([{"a": "x" * 400_000}] * 5, [2, 2, 1]), ([{"a": "é" * 700_000}] * 2, [1, 1])):
            calls, patched = spy()
            with patched:
                self.assertEqual([r.result for r in p.evaluate_many(objects)], [True] * len(objects))
            self.assertEqual([len(request["objects"]) for _, request in calls], sizes)
            self.assertEqual(len({request["now"] for _, request in calls}), 1)

    def test_random_numbers_are_those_of_the_item(self):
        p = NSPredicate.predicate_with_format("randomn:(1000) == n")
        self.assertTrue(p.evaluate_with_object({"n": 718}, random=1))
        self.assertTrue(p({"n": 718}, random=1))
        numbers = [next(n for n in range(1000) if p({"n": n}, random=seed)) for seed in (2**64 - 1, 0, 1)]
        self.assertEqual(numbers[2], 718)
        # the third item is in the second chunk
        with mock.patch.object(_compiled, "_CHUNK_ITEMS", 2):
            got = p.evaluate_many([{"n": n} for n in numbers], random=2**64 - 1)
            self.assertEqual([r.result for r in got], [True] * 3)
            for forgotten in (False, True):
                predicates = [NSPredicate.predicate_with_format("randomn:(1000) == %@", n) for n in numbers]
                if forgotten:
                    forget_everything()
                    self.assertTrue(predicates[1].evaluate_detailed(None, random=0).result)
                got = NSPredicate.evaluate_all(predicates, random=2**64 - 1)
                self.assertEqual([r.result for r in got], [True] * 3)
        self.assertEqual(NSExpression.expression_with_format("randomn:(1000)").expression_value_with_object(None, random=1), 718)

    def test_one_that_cant_be_compiled_keeps_its_place(self):
        coin = NSPredicate.predicate_with_format("randomn:(2) == 0")
        nothing = NSCompoundPredicate(NSCompoundPredicateType.NSNotPredicateType, [])
        for count in (2, 200, 5000):
            expected = [r.result for r in coin.evaluate_many([None] * (count + 1), random=7)][1:]
            got = NSPredicate.evaluate_all([nothing] + [coin] * count, random=7)
            self.assertIsNotNone(got[0].error)
            self.assertEqual([r.result for r in got[1:]], expected, count)
        # and among ones that the library has forgotten
        predicates = [NSPredicate.predicate_with_format("randomn:(2) == 0 AND %d == %d" % (i, i)) for i in range(40)]
        expected = [r.result for r in NSPredicate.evaluate_all([coin] + predicates, random=7)][1:]
        forget_everything()
        got = NSPredicate.evaluate_all([nothing] + predicates, random=7)
        self.assertEqual([r.result for r in got[1:]], expected)

    def test_random_has_to_be_a_seed(self):
        p = NSPredicate.predicate_with_format("random() < 1")
        for seed, error in ((-1, ValueError), (2**64, ValueError), (True, TypeError), ("1", TypeError), (1.0, TypeError)):
            for call in (p.evaluate_detailed, p.evaluate_with_object, lambda random: p.evaluate_many([], random=random), lambda random: NSPredicate.evaluate_all([], random=random), lambda random: evaluate_predicate("random() < 1", random=random)):
                with self.assertRaises(error):
                    call(random=seed)
        # without one they are new each time
        self.assertEqual([r.result for r in NSPredicate.predicate_with_format("randomn:(1000000) == randomn:(1000000)").evaluate_many([None] * 20)].count(True), 0)

    def test_objects_are_read_one_chunk_at_a_time(self):
        read = []

        def objects():
            for i in range(9000):
                read.append(i)
                yield {}

        real, seen = _bridge.call_json, []

        def record(op, request):
            seen.append(len(read))
            return real(op, request)

        p = NSPredicate.predicate_with_value(True)
        with mock.patch.object(_bridge, "call_json", record):
            p.evaluate_many(objects())
        self.assertEqual(seen[0], 4096)

    def test_an_object_that_cannot_be_encoded_is_named_by_index(self):
        p = NSPredicate.predicate_with_value(True)
        for bad, error in ((object(), TypeError), (2**64, OverflowError), ("\ud800", ValueError)):
            with self.subTest(bad=bad), self.assertRaisesRegex(error, "object 2: "):
                p.evaluate_many([{}, {}, bad])

    def test_an_exception_of_the_objects_own_code_comes_through_as_from_evaluate_with_object(self):
        class Lazy(dict):
            def __init__(self, load):
                super().__init__(a=None)
                self.load = load

            def __getitem__(self, key):
                return self.load()

        p = NSPredicate.predicate_with_value(True)
        for load, error in ((lambda: json.loads("{"), json.JSONDecodeError), (lambda: b"\xff".decode("utf-8"), UnicodeDecodeError)):
            for name, call in (("evaluate_with_object", lambda: p.evaluate_with_object(Lazy(load))), ("evaluate_many", lambda: p.evaluate_many([{}, Lazy(load)]))):
                with self.subTest(error=error.__name__, call=name):
                    with self.assertRaises(error) as raised:
                        call()
                    self.assertIs(type(raised.exception), error)

    def test_the_encoders_own_error_is_the_cause_of_the_indexed_one(self):
        with self.assertRaisesRegex(TypeError, "object 1: cannot encode a value of type object") as raised:
            NSPredicate.predicate_with_value(True).evaluate_many([{}, object()])
        self.assertIsInstance(raised.exception.__cause__, TypeError)

    def test_evaluate_all(self):
        predicates = [NSPredicate.predicate_with_format("a == 1"), NSPredicate.predicate_with_format("a == 2", release="15.5"), NSPredicate.predicate_with_format("a == $v")]
        results = NSPredicate.evaluate_all(iter(predicates), {"a": 1})
        self.assertEqual(results, [p.evaluate_detailed({"a": 1}) for p in predicates])
        self.assertEqual([r.result for r in results], [True, False, None])
        self.assertEqual(NSPredicate.evaluate_all([], {}), [])


class ForgottenIdTests(unittest.TestCase):
    def test_evaluate_by_id_and_send_the_encoding_again_once(self):
        p = NSPredicate.predicate_with_format("a == 1")
        calls, patched = spy()
        with patched:
            self.assertTrue(p.evaluate_with_object({"a": 1}))
        self.assertEqual([list(r["compiled"]) for _, r in calls], [["id"]])
        forget_everything()
        calls, patched = spy()
        with patched:
            self.assertTrue(p.evaluate_with_object({"a": 1}))
            self.assertTrue(p.evaluate_with_object({"a": 1}))
        self.assertEqual(["nodes" in r["compiled"] for _, r in calls], [False, True, False])
        self.assertEqual([r.get("remember") for _, r in calls], [None, True, None])
        self.assertEqual(calls[0][1]["now"], calls[1][1]["now"])

    def test_evaluate_many(self):
        p = NSPredicate.predicate_with_format("a == 1")
        forget_everything()
        calls, patched = spy()
        with patched:
            self.assertEqual([r.result for r in p.evaluate_many([{"a": 1}, {"a": 2}])], [True, False])
        self.assertEqual(len(calls), 2)

    def test_evaluate_all_resends_only_the_missed_items(self):
        a = NSPredicate.predicate_with_format("a == 1")
        b = NSPredicate.predicate_with_format("a == 2")
        forget_everything()
        c = NSPredicate.predicate_with_format("a >= 1")
        calls, patched = spy()
        with patched:
            results = NSPredicate.evaluate_all([a, c, b], {"a": 1})
        self.assertEqual([r.result for r in results], [True, True, False])
        self.assertEqual([len(r["compiled"]) for _, r in calls], [3, 2])
        self.assertTrue(all("nodes" in item for item in calls[1][1]["compiled"]))
        self.assertIs(calls[1][1]["remember"], True)
        self.assertEqual(calls[0][1]["now"], calls[1][1]["now"])

    def test_an_encoding_too_long_to_remember_is_sent_directly(self):
        p = NSPredicate.predicate_with_format("a == %@", "x" * 1_100_000)
        calls, patched = spy()
        with patched:
            self.assertFalse(p.evaluate_with_object({"a": ""}))
            self.assertEqual([r.result for r in NSPredicate.evaluate_all([p, p], {"a": ""})], [False, False])
        self.assertEqual([op for op, _ in calls], ["evaluate", "evaluate_all", "evaluate_all"])
        self.assertIn("nodes", calls[0][1]["compiled"])
        self.assertNotIn("remember", calls[0][1])


class ThreadTests(unittest.TestCase):
    def test_threads_share_one_predicate(self):
        p = NSPredicate.predicate_with_format("a > 500 AND b BEGINSWITH 'x'")
        objects = [{"a": i, "b": "x" if i % 3 else "y"} for i in range(1000)]
        serial = [p.evaluate_with_object(o) for o in objects]
        results = [None] * 8

        def run(n):
            results[n] = [p.evaluate_with_object(o) for o in objects]

        threads = [threading.Thread(target=run, args=(n,)) for n in range(8)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual(results, [serial] * 8)


if __name__ == "__main__":
    unittest.main()
