"""What a predicate is made of: NSComparisonPredicate, NSCompoundPredicate and NSExpression, taken apart and put together."""

import copy
import datetime
import json
import pathlib
import pickle
import threading
import unittest
from unittest import mock

from moof import _bridge
from moof.foundation import _nodes
from moof.foundation import (
    ErrorCode,
    PredicateEvaluationError,
    KeyPath,
    NSAndPredicateType,
    NSAnyPredicateModifier,
    NSBeginsWithPredicateOperatorType,
    NSCaseInsensitivePredicateOption,
    NSComparisonPredicate,
    NSComparisonPredicateOptions,
    NSCompoundPredicate,
    NSConstantValueExpressionType,
    NSContainsPredicateOperatorType,
    NSDirectPredicateModifier,
    NSEqualToPredicateOperatorType,
    NSExpression,
    NSExpressionType,
    NSFunctionExpressionType,
    NSGreaterThanOrEqualToPredicateOperatorType,
    NSGreaterThanPredicateOperatorType,
    NSKeyPathExpressionType,
    NSNotPredicateType,
    NSOrPredicateType,
    NSPredicate,
    NSPredicateOperatorType,
    PredicateParseError,
)

key, constant = NSExpression.expression_for_key_path, NSExpression.expression_for_constant_value


def equal(left, right, type=NSEqualToPredicateOperatorType, options=0, **more):
    return NSComparisonPredicate.predicate_with_left_expression(left, right, NSDirectPredicateModifier, type, options, **more)


class ViewTests(unittest.TestCase):
    def test_the_same_predicate_twice(self):
        parsed = NSPredicate.predicate_with_format("age >= 18 AND name BEGINSWITH[c] 'a'")
        built = NSCompoundPredicate.and_predicate_with_subpredicates(
            [
                equal(key("age"), constant(18), NSGreaterThanOrEqualToPredicateOperatorType),
                equal(key("name"), constant("a"), NSBeginsWithPredicateOperatorType, NSCaseInsensitivePredicateOption),
            ]
        )
        self.assertIs(type(parsed), NSCompoundPredicate)
        self.assertEqual((parsed.compound_predicate_type, built.compound_predicate_type), (NSAndPredicateType, NSAndPredicateType))
        self.assertEqual(len(parsed.subpredicates), 2)
        for p, b in zip(parsed.subpredicates, built.subpredicates):
            self.assertIs(type(p), NSComparisonPredicate)
            for name in ("left_expression", "right_expression", "comparison_predicate_modifier", "predicate_operator_type", "options"):
                self.assertEqual(getattr(p, name), getattr(b, name), name)
        for object in ({"age": 20, "name": "Anna"}, {"age": 17, "name": "Anna"}, {"age": 20, "name": "Bo"}):
            self.assertIs(built.evaluate_with_object(object), parsed.evaluate_with_object(object))
        self.assertTrue(built.is_equal(parsed) and parsed.is_equal(built) and built.same_tree(parsed))
        self.assertNotEqual(built, parsed)
        self.assertEqual(built.canonical_format, parsed.canonical_format)

    def test_match(self):
        def path(e):
            match e:
                case NSExpression(expression_type=NSExpressionType.NSKeyPathExpressionType, key_path=path):
                    return path
                case NSExpression(constant_value=value):
                    return value
            return None

        p = NSPredicate.predicate_with_format("a.b == 1.5")
        self.assertEqual((path(p.left_expression), path(p.right_expression)), ("a.b", 1.5))
        match p:
            case NSComparisonPredicate(predicate_operator_type=NSPredicateOperatorType.NSEqualToPredicateOperatorType, left_expression=left):
                self.assertEqual(left, key("a.b"))
            case _:
                self.fail("no match")

    def test_classes(self):
        for format, kind in (("a == 1", NSComparisonPredicate), ("NOT a == 1", NSCompoundPredicate), ("TRUEPREDICATE", NSPredicate)):
            p = NSPredicate.predicate_with_format(format)
            for q in (p, p.with_release("15.5"), NSPredicate.from_json(p.to_json()), pickle.loads(pickle.dumps(p)), NSComparisonPredicate.predicate_with_format(format)):
                self.assertIs(type(q), kind, format)
        self.assertFalse(hasattr(NSPredicate.predicate_with_format("a == 1"), "__dict__"))

    def test_every_part_of_a_format(self):
        p = NSPredicate.predicate_with_format("NONE a.b[0] IN[cd] {$x, SELF, SUBQUERY(l, $y, $y.k == uppercase:('a'))}")
        self.assertEqual(p.compound_predicate_type, NSNotPredicateType)
        (inner,) = p.subpredicates
        self.assertEqual((inner.comparison_predicate_modifier, int(inner.options)), (NSAnyPredicateModifier, 3))
        left, right = inner.left_expression, inner.right_expression
        self.assertEqual((left.expression_type, left.function, left.operand), (NSFunctionExpressionType, "valueForKeyPath:", key("a")))
        self.assertEqual(left.arguments[0].arguments, (key("b"), constant(0)))
        variable, evaluated, subquery = right.collection
        self.assertEqual((variable, evaluated), (NSExpression.expression_for_variable("x"), NSExpression.expression_for_evaluated_object()))
        self.assertEqual((subquery.collection, subquery.variable), (key("l"), "y"))
        compared = subquery.predicate
        self.assertEqual((compared.left_expression.arguments[0].class_name, compared.left_expression.arguments[0].text), ("NSKeyPathSpecifierExpression", "k"))
        self.assertEqual(compared.left_expression.arguments[0].expression_type, 10)
        self.assertEqual((compared.right_expression.function, compared.right_expression.operand), ("uppercase:", None))
        again = NSCompoundPredicate.not_predicate_with_subpredicate(inner)
        self.assertTrue(again.is_equal(p))

    def test_parts_in_another_order(self):
        p = NSPredicate.predicate_with_format("(a == 1 OR b == 2) AND (c == 3 OR d == 4)")
        first, second = p.subpredicates
        q = NSCompoundPredicate.or_predicate_with_subpredicates([second, first.subpredicates[1], second])
        self.assertEqual(q.compound_predicate_type, NSOrPredicateType)
        self.assertEqual([q.evaluate_with_object({"a": 0, "b": b, "c": c, "d": 0}) for b, c in ((0, 0), (2, 0), (0, 3))], [False, True, True])
        self.assertEqual(q.canonical_format[0], "(c == 3 OR d == 4) OR b == 2 OR (c == 3 OR d == 4)")

    def test_every_constructor(self):
        variable, function = NSExpression.expression_for_variable, NSExpression.expression_for_function
        items = NSExpression.expression_for_aggregate([constant(1), key("b"), variable("v")])
        above = NSExpression.expression_for_subquery(items, "x", equal(variable("x"), constant(1), NSGreaterThanPredicateOperatorType))
        p = equal(function("count:", [above]), function("add:to:", [constant(1), constant(1)]))
        self.assertEqual(p.canonical_format, ("count:(SUBQUERY({1, b, $v}, $x, $x > 1)) == 1 + 1", []))
        self.assertIs(p.evaluate_with_object({"b": 2}, {"v": 3}), True)
        length = function(variable("v"), "valueForKeyPath:", [constant("a.length")])
        self.assertEqual((length.operand, length.function, length.arguments), (variable("v"), "valueForKeyPath:", (constant("a.length"),)))
        self.assertEqual(length, function(target=variable("v"), selector_name="valueForKeyPath:", arguments=[constant("a.length")]))
        self.assertIs(equal(length, constant(3)).evaluate_with_object(None, {"v": {"a": "abc"}}), True)
        self.assertEqual(function("now", []), function(name="now", arguments=()))
        for wrong in (
            lambda: function("abs:", [1]),
            lambda: function("abs:"),
            lambda: function(1, []),
            lambda: function(key("a"), []),
            lambda: function(name="abs:", target=key("a"), arguments=[]),
            lambda: NSExpression.expression_for_aggregate(key("a")),
            lambda: NSExpression.expression_for_subquery(items, "x", key("a")),
        ):
            self.assertRaises(TypeError, wrong)
        with self.assertRaises(PredicateParseError) as raised:
            equal(function("nonsense:", [constant(1)]), constant(1)).evaluate_with_object({})
        self.assertIs(raised.exception.code, ErrorCode.VIEW_INVALID)

    def test_set_expressions_conditionals_and_any_key(self):
        E = NSExpression
        one = equal(key("a"), constant(1))
        data = {"a": 1, "l": [1, 2], "r": [2, 3]}
        forms = [
            (E.expression_for_union_set(key("l"), key("r")), "l UNION r"),
            (E.expression_for_intersect_set(key("l"), key("r")), "l INTERSECT r"),
            (E.expression_for_minus_set(key("l"), key("r")), "l MINUS r"),
            (E.expression_for_conditional(one, constant(2), constant(3)), "TERNARY(a == 1, 2, 3)"),
            (E.expression_for_any_key(), "ANYKEY"),
        ]
        for built, text in forms:
            with self.subTest(text):
                parsed = E.expression_with_format(text)
                self.assertEqual((built, hash(built), str(built), built.expression_type), (parsed, hash(parsed), text, parsed.expression_type))
                self.assertTrue(equal(built, key("a")).is_equal(NSPredicate.predicate_with_format(text + " == a")))
                if text == "ANYKEY":
                    for expression in (built, parsed):
                        with self.assertRaises(PredicateEvaluationError) as raised:
                            expression.expression_value_with_object(data)
                        self.assertIs(raised.exception.code, ErrorCode.ANY_KEY)
                else:
                    self.assertEqual(built.expression_value_with_object(data), parsed.expression_value_with_object(data))
        union, intersect, minus, conditional, any_key = (built for built, _ in forms)
        self.assertEqual(union.expression_value_with_object(data), {1, 2, 3})
        self.assertEqual([intersect.expression_value_with_object(data), minus.expression_value_with_object(data)], [{2}, {1}])
        self.assertEqual([conditional.expression_value_with_object({"a": a}) for a in (1, 0)], [2, 3])
        for built, make in ((union, E.expression_for_union_set), (intersect, E.expression_for_intersect_set), (minus, E.expression_for_minus_set)):
            read = equal(built, key("a")).left_expression
            self.assertEqual(make(read.left_expression, read.right_expression), built)
        read = equal(conditional, key("a")).left_expression
        self.assertEqual((read.predicate, read.true_expression, read.false_expression), (one, constant(2), constant(3)))
        self.assertEqual(E.expression_for_conditional(read.predicate, read.true_expression, read.false_expression), conditional)
        for expression, name in ((union, "predicate"), (conditional, "left_expression"), (any_key, "collection")):
            with self.assertRaisesRegex(AttributeError, "has no " + name):
                getattr(expression, name)
        for wrong in (
            lambda: E.expression_for_union_set(key("l"), [1]),
            lambda: E.expression_for_minus_set("l", key("r")),
            lambda: E.expression_for_conditional(key("a"), constant(2), constant(3)),
            lambda: E.expression_for_conditional(one, 2, constant(3)),
        ):
            self.assertRaises(TypeError, wrong)

    def test_older_releases_of_the_forms_made_from_parts(self):
        E = NSExpression
        union = E.expression_for_union_set(key("l"), key("r"))
        conditional = E.expression_for_conditional(equal(key("a"), constant(1)), constant(2), constant(3))
        for expression, release, works in ((union, "10.4.11", False), (union, "10.5.8", True), (conditional, "10.5.8", False), (conditional, "10.6.8", True)):
            with self.subTest((str(expression), release)):
                p = equal(key("a"), expression, release=release)
                if works:
                    self.assertEqual(p.evaluate_detailed({"a": 1, "l": [], "r": []}).error, None)
                else:
                    with self.assertRaises(PredicateParseError) as raised:
                        p.release
                    self.assertIs(raised.exception.code, ErrorCode.CONSTRUCTOR_UNAVAILABLE)

    def test_an_assignment_is_read_printed_and_compared(self):
        first, second = (NSExpression.expression_with_format("$x := 5") for _ in range(2))
        self.assertEqual((first, hash(first), str(first)), (second, hash(second), "$x := 5"))
        self.assertEqual((first.expression_type, first.class_name, first.text), (12, "NSVariableAssignmentExpression", "$x := 5"))
        self.assertNotEqual(first, NSExpression.expression_with_format("$x := 6"))
        for evaluate in (lambda: first.expression_value_with_object({}), lambda: equal(key("a"), first).evaluate_with_object({})):
            with self.assertRaises(PredicateParseError) as raised:
                evaluate()
            self.assertIs(raised.exception.code, ErrorCode.VIEW_NOT_MODELLED)
            self.assertIn("$x := 5", str(raised.exception))

    def test_compounds_that_no_format_has(self):
        both, either = NSCompoundPredicate.and_predicate_with_subpredicates, NSCompoundPredicate.or_predicate_with_subpredicates
        self.assertEqual([both([])({}), either([])({}), both([equal(key("a"), constant(1))])({"a": 1})], [True, False, True])
        p = both([either([])], release="27.3")
        self.assertEqual(p.canonical_format, ("FALSEPREDICATE", []))
        self.assertEqual([w.code for w in p.canonical_warnings], [ErrorCode.CANONICAL_APPROXIMATE])
        self.assertEqual((p.warnings, both([p, p]).subpredicates), ((), (p, p)))
        self.assertEqual(NSPredicate.predicate_with_format("a == 1").canonical_warnings, ())
        self.assertEqual([w.code for w in p.with_release("12.7.6").warnings], [])
        with self.assertRaises(PredicateParseError) as raised:
            NSCompoundPredicate(NSNotPredicateType, []).release
        self.assertIs(raised.exception.code, ErrorCode.NOT_WITHOUT_PREDICATE)
        # a NOT of several answers for the first
        several = NSCompoundPredicate(NSNotPredicateType, [equal(key("a"), constant(2)), equal(key("a"), constant(1))])
        self.assertTrue(several({"a": 1}))
        self.assertEqual([w.code for w in several.warnings], [ErrorCode.NOT_IGNORES_PREDICATES])
        self.assertEqual((several.canonical_format, [w.code for w in several.canonical_warnings]), (("NOT a == 2", []), [ErrorCode.CANONICAL_APPROXIMATE]))
        with self.assertRaises(PredicateParseError) as raised:
            equal(key("a"), constant("b"), NSContainsPredicateOperatorType, release="10.4.11").release
        self.assertIs(raised.exception.code, ErrorCode.CONSTRUCTOR_UNAVAILABLE)

    def test_an_expression_has_the_fields_of_its_type(self):
        e = key("a")
        for name in ("constant_value", "variable", "function", "operand", "arguments", "collection", "predicate", "left_expression", "true_expression", "class_name", "text"):
            with self.assertRaisesRegex(AttributeError, "NSKeyPathExpressionType has no " + name):
                getattr(e, name)
        self.assertEqual(constant(1).expression_type, NSConstantValueExpressionType)

    def test_expressions_never_change(self):
        with self.assertRaisesRegex(TypeError, "expression_for_key_path"):
            NSExpression("a")
        values = [1, [2]]
        e = constant(values)
        values[1].append(3)
        e.constant_value.append(4)
        self.assertEqual(e.constant_value, [1, [2]])
        for change in (lambda: setattr(e, "_fields", {}), lambda: setattr(e, "key_path", "a"), lambda: delattr(e, "_kind")):
            self.assertRaises(AttributeError, change)
        self.assertIs(copy.deepcopy(e), e)
        self.assertEqual(pickle.loads(pickle.dumps(e)), e)

    def test_equality_of_expressions_is_strict(self):
        values = [1, 1.0, True, "1", None, float("nan"), -0.0, 0.0, [1], [1.0]]
        self.assertEqual(len({constant(v) for v in values}), len(values))
        self.assertEqual(constant(float("nan")), constant(float("nan")))
        self.assertNotEqual(constant("a"), key("a"))
        self.assertNotEqual(key("a"), "a")

    def test_equality_of_built_predicates(self):
        a, b = equal(key("a"), constant(1)), equal(key("a"), constant(1))
        self.assertEqual((a, hash(a)), (b, hash(b)))
        self.assertNotEqual(a, equal(key("a"), constant(1.0)))
        self.assertTrue(a.is_equal(equal(key("a"), constant(1.0))))
        self.assertNotEqual(a, equal(key("a"), constant(1), release="10.9"))
        both = NSCompoundPredicate.and_predicate_with_subpredicates
        self.assertFalse(both([both([a, b]), a]).is_equal(NSPredicate.predicate_with_format("(a == 1 AND a == 1) AND a == 1")))
        self.assertTrue(both([a, b, a]).is_equal(NSPredicate.predicate_with_format("a == 1 AND a == 1 AND a == 1")))
        for again in (NSPredicate.from_json(a.to_json()), pickle.loads(pickle.dumps(a)), a.with_release("")):
            self.assertEqual((again, hash(again)), (a, hash(a)))
        old = equal(key("a"), constant(1), release="10.9")
        self.assertEqual((old, hash(old)), (NSPredicate.from_json(old.to_json()), hash(NSPredicate.from_json(old.to_json()))))
        self.assertEqual(a.with_release("10.9"), old)
        # the release is as it was given, whatever it is found to be
        self.assertNotEqual(old, equal(key("a"), constant(1), release=old.release))
        self.assertEqual(equal(key("a"), constant(1), release=""), a)
        # neither is the one with a format, whichever way it is asked
        parsed = NSPredicate.predicate_with_format("a == 1")
        self.assertFalse(a == parsed or parsed == a or parsed.predicate_with_substitution_variables({}) == a)
        self.assertEqual(both([parsed]), both([a]))
        # nothing has to be compiled for it
        odd = equal(key("a"), constant(1), 77)
        self.assertEqual((odd, len({odd, equal(key("a"), constant(1), 77), a, b, parsed})), (equal(key("a"), constant(1), 77), 3))

    def test_every_view_of_the_fixtures(self):
        """Each is read, written again as it was, hashed, and compared with itself read again and with the one before."""
        path = pathlib.Path(__file__).resolve().parents[3] / "spec" / "foundation" / "nspredicate" / "fixtures" / "view.ndjson"
        views, before, kinds = 0, None, set()
        with path.open(encoding="utf-8") as lines:
            for line in (json.loads(text) for text in lines):
                if "hash" not in line:
                    continue
                with self.subTest(id=line["id"]):
                    holder = line["response"] if line["response"].startswith('{"view":') else json.loads(line["request"])["request"]
                    view = json.loads(holder)["view"]
                    one, again = _nodes.read_view(view, "27.3"), _nodes.read_view(view, "27.3")
                    text = _nodes.view_text(one)
                    self.assertTrue(holder.startswith('{"view":' + text), text)
                    self.assertEqual("%016x" % one.__hash__(), line["hash"])
                    self.assertEqual(one, again)
                    if before is not None and before[1] != text:
                        self.assertNotEqual(one, before[0])
                    before = one, text
                    kinds.update(kind for node in view["nodes"] for kind in node)
                    views += 1
        self.assertGreater(views, 1300)
        self.assertEqual(kinds, set(_nodes._view.NUMBERS))

    def test_a_constant_read_is_as_one_made(self):
        for value in ["\u2028\u2029\u00e9\U0001f600\0", {"b": [1.5, True, None], "a": b"\0", "\uffff": 1, "\U0001f600": 2}, 2**63 - 1, float("nan"), -0.0]:
            read = NSPredicate.predicate_with_format("a == %@", value).right_expression
            self.assertEqual((read, hash(read)), (constant(value), hash(constant(value))))
        year_0 = _nodes.read_view({"nodes": [{"constant_value": {"constant_value": {"date": "0000-01-01T00:00:00Z"}}}], "root": 0}, "")
        self.assertRaises(ValueError, lambda: year_0.constant_value)

    def test_nodes_that_are_in_many_places(self):
        def wide(value):
            p = equal(key("a"), constant(value))
            for _ in range(60):
                p = NSCompoundPredicate.and_predicate_with_subpredicates([p, p])
            return p

        a, b = wide(1), wide(1)
        self.assertEqual((a, hash(a)), (b, hash(b)))
        self.assertNotEqual(a, wide(2))
        deep = [key("a"), key("a")]
        for _ in range(20_000):
            deep = [NSExpression.expression_for_aggregate([e]) for e in deep]
        self.assertEqual((deep[0], hash(deep[0])), (deep[1], hash(deep[1])))

    def test_the_release_of_a_built_one(self):
        old = equal(key("a"), constant(1), release="10.9")
        self.assertTrue(old.release.startswith("10.9.5"))
        self.assertTrue(old.with_release("10.11").release.startswith("10.11.6"))
        self.assertEqual(NSPredicate.predicate_with_format("NOT a == 1", release="10.9").subpredicates[0].release, old.release)
        with self.assertRaises(TypeError):
            equal(key("a"), constant(1), release=10)

    def test_an_error_of_the_parts_is_a_result(self):
        good, odd = equal(key("a"), constant(1)), equal(key("a"), constant(1), 77)
        with mock.patch.object(_bridge, "call_json", wraps=_bridge.call_json) as calls:
            for _ in range(3):
                result = odd.evaluate_detailed({"a": 1})
                self.assertEqual((result.result, result.error.code, result.error.phase), (None, "operator-type-unknown", "request"))
            # it isn't compiled again
            self.assertEqual(calls.call_count, 1)
        results = NSPredicate.evaluate_all([odd, good, odd, NSPredicate.predicate_with_format("a == 2")], {"a": 1})
        self.assertEqual([r.result for r in results], [None, True, None, False])
        self.assertEqual([r.error and r.error.code for r in results], ["operator-type-unknown", None, "operator-type-unknown", None])
        self.assertEqual([r.error.code for r in NSPredicate.evaluate_all([odd])], ["operator-type-unknown"])
        # what the predicates share is still read
        with self.assertRaises(PredicateParseError):
            NSPredicate.evaluate_all([odd], now="soon")
        wide = good
        for _ in range(60):
            wide = NSCompoundPredicate.and_predicate_with_subpredicates([wide, wide])
        self.assertEqual(wide.evaluate_detailed({"a": 1}).error.code, "compiled-too-large")

    def test_a_pickled_expression_keeps_its_releases(self):
        def subquery(predicate):
            return NSExpression.expression_for_subquery(key("l"), "x", predicate)

        both = NSCompoundPredicate.and_predicate_with_subpredicates([equal(key("a"), constant(1), release="10.9"), equal(key("a"), constant(2))], release="15.5")
        parts = [subquery(both), subquery(NSPredicate.predicate_with_format("a == 1", release="10.11"))]
        again = pickle.loads(pickle.dumps(NSExpression.expression_for_aggregate(parts))).collection
        self.assertEqual(list(again), parts)
        for a, b in zip(parts, again):
            self.assertEqual(a.predicate.release, b.predicate.release)
        self.assertEqual([p.release for p in both.subpredicates], [p.release for p in again[0].predicate.subpredicates])

    def test_a_date_in_the_year_0(self):
        e = NSExpression.expression_with_format("CAST(-63145526400, 'NSDate')")
        self.assertIn("0000-01-01T00:00:00Z", repr(e))
        with self.assertRaises(ValueError):
            e.constant_value
        stored = NSPredicate.from_json(NSPredicate.predicate_with_format("d == %@", datetime.datetime(1, 1, 1, tzinfo=datetime.timezone.utc)).to_json().replace("0001-01-01", "0000-01-01"))
        self.assertIn("0000-01-01T00:00:00Z", repr(stored.right_expression))

    def test_what_cannot_be_compiled(self):
        odd = equal(key("a"), constant(1), 77)
        self.assertEqual((odd.predicate_operator_type, odd), (77, equal(key("a"), constant(1), 77)))
        hash(odd)
        self.assertIn("77", repr(odd))
        for use in (lambda: odd.evaluate_with_object({"a": 1}), lambda: odd.release, odd.to_json, lambda: odd.evaluate_many([{"a": 1}])):
            with self.assertRaises(PredicateParseError) as raised:
                use()
            self.assertIs(raised.exception.code, ErrorCode.OPERATOR_TYPE_UNKNOWN)
        deep = equal(key("a"), constant(1))
        for _ in range(20_000):
            deep = NSCompoundPredicate.not_predicate_with_subpredicate(deep)
        with self.assertRaises(PredicateParseError) as raised:
            deep.evaluate_with_object({})
        self.assertIs(raised.exception.code, ErrorCode.NESTING_TOO_DEEP)
        wide = equal(key("a"), constant(1))
        for _ in range(60):
            wide = NSCompoundPredicate.and_predicate_with_subpredicates([wide, wide])
        with self.assertRaises(PredicateParseError) as raised:
            wide.evaluate_with_object({})
        self.assertIs(raised.exception.code, ErrorCode.COMPILED_TOO_LARGE)

    def test_wrong_arguments(self):
        a, one = key("a"), constant(1)
        for wrong in (
            lambda: equal("a", one),
            lambda: equal(a, 1),
            lambda: equal(a, one, "=="),
            lambda: equal(a, one, True),
            lambda: NSCompoundPredicate(NSAndPredicateType, [a]),
            lambda: key(1),
            lambda: NSExpression.expression_for_variable(None),
            lambda: constant(object()),
        ):
            self.assertRaises(TypeError, wrong)
        self.assertRaises(ValueError, equal, a, one, -1)
        self.assertRaises(ValueError, key, "\ud800")

    def test_options_keep_unknown_bits(self):
        p = equal(key("a"), constant("A"), options=NSCaseInsensitivePredicateOption | 8)
        self.assertEqual((int(p.options), NSCaseInsensitivePredicateOption in p.options), (9, True))
        self.assertIsInstance(p.options, NSComparisonPredicateOptions)
        self.assertTrue(p({"a": "a"}))

    def test_threads_share_the_first_read(self):
        for _ in range(20):
            p = NSPredicate.predicate_with_format("a == 1 AND b == 2")
            q = NSCompoundPredicate.and_predicate_with_subpredicates(p.subpredicates)
            seen, start = [], threading.Barrier(8)

            def read():
                start.wait()
                seen.append((p.subpredicates[1].left_expression.key_path, q({"a": 1, "b": 2}), q.canonical_format[0]))

            threads = [threading.Thread(target=read) for _ in range(8)]
            for t in threads:
                t.start()
            for t in threads:
                t.join()
            self.assertEqual(seen, [("b", True, "a == 1 AND b == 2")] * 8)

    def test_a_forgotten_id_is_sent_again(self):
        kept = [NSPredicate.predicate_with_format("a == %d" % i) for i in range(5000)]
        self.assertEqual(json.dumps([p.right_expression.constant_value for p in kept]), json.dumps(list(range(5000))))


class Expressions(unittest.TestCase):
    """An expression on its own, from a format or from its parts, and its value."""

    value = staticmethod(lambda format, *arguments, **more: NSExpression.expression_with_format(format, *arguments).expression_value_with_object({"a": {"b": 2}, "l": [1, 2, 3]}, **more))

    def test_a_format_makes_what_its_parts_do(self):
        e = NSExpression.expression_with_format("%K + %@", KeyPath("a.b"), 1)
        self.assertEqual(e, NSExpression.expression_for_function("add:to:", [key("a.b"), constant(1)]))
        self.assertEqual(NSExpression.expression_with_format("(1)"), constant(1))
        # it goes into a predicate as any other does
        self.assertTrue(equal(e, constant(3)).evaluate_with_object({"a": {"b": 2}}))

    def test_values(self):
        self.assertEqual(self.value("a.b + 1"), 3)
        self.assertEqual(self.value("a"), {"b": 2})
        self.assertIsNone(self.value("missing"))
        self.assertEqual(self.value("{a.b, 'x', $v}", context={"v": 1.5}), [2, "x", 1.5])
        self.assertEqual(self.value("SUBQUERY(l, $x, $x > $least)", context={"least": 1}), [2, 3])
        self.assertEqual(self.value("9223372036854775807"), 2**63 - 1)
        self.assertIs(self.value("YES"), True)
        self.assertIs(type(self.value("4 / 2.0")), float)
        now = datetime.datetime(2026, 12, 20, tzinfo=datetime.timezone.utc)
        self.assertEqual(self.value("now()", now=now), now)
        self.assertEqual(key("a.b").expression_value_with_object({"a": {"b": 2}}), 2)
        self.assertIsNone(key("a.b").expression_value_with_object(None))

    def test_a_release(self):
        e = NSExpression.expression_with_format("CAST(1, 'NSString')", release="10.4")
        self.assertEqual(e.expression_value_with_object(None, release="10.4"), "1")
        with self.assertRaises(PredicateParseError) as raised:
            NSExpression.expression_with_format("uppercase:('a')", release="10.4")
        self.assertEqual(raised.exception.code, ErrorCode.RELEASE_DOESNT_PARSE)
        with self.assertRaises(PredicateParseError):
            e.expression_value_with_object(None, release="99.x")

    def test_errors(self):
        for format, code, position in [
            ("", ErrorCode.EXPECTED_VALUE, 0),
            ("a +", ErrorCode.EXPECTED_VALUE, 3),
            ("a == 1", ErrorCode.NOT_AN_EXPRESSION, None),
        ]:
            with self.subTest(format=format), self.assertRaises(PredicateParseError) as raised:
                NSExpression.expression_with_format(format)
            self.assertEqual((raised.exception.code, raised.exception.position), (code, position))
        with self.assertRaises(PredicateEvaluationError) as raised:
            self.value("$v")
        self.assertEqual(raised.exception.code, ErrorCode.VARIABLE_NOT_BOUND)
        # an expression is checked when it is used
        with self.assertRaises(PredicateParseError) as raised:
            NSExpression.expression_for_function("no:", []).expression_value_with_object(None)
        self.assertEqual(raised.exception.code, ErrorCode.VIEW_INVALID)
        for wrong in [lambda: NSExpression.expression_with_format(1), lambda: key("a").expression_value_with_object(object())]:
            self.assertRaises(TypeError, wrong)

    def test_a_between_has_no_options(self):
        between = NSComparisonPredicate(key("a"), constant([1, 2]), 0, 100, 5)
        self.assertEqual(between.options, 0)
        self.assertEqual(pickle.loads(pickle.dumps(between)), between)
        self.assertTrue(between.evaluate_with_object({"a": 2}))

if __name__ == "__main__":
    unittest.main()
