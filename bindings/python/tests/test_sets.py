"""Sets as values: NSSet, what is read as one, and nodes that have one."""

import collections.abc
import copy
import datetime as dt
import json
import os
import pathlib
import pickle
import subprocess
import sys
import unittest
from unittest import mock

from moof.foundation import NSComparisonPredicate, NSCompoundPredicate, NSExpression, NSPredicate, NSSet, PredicateParseError, _set, evaluate_predicate

FIXTURES = pathlib.Path(__file__).resolve().parents[3] / "spec" / "foundation" / "nspredicate" / "fixtures"

with_format = NSPredicate.predicate_with_format
constant = NSExpression.expression_for_constant_value
key = NSExpression.expression_for_key_path


def value_of(format, object=None, *arguments):
    return NSExpression.expression_with_format(format, *arguments).expression_value_with_object(object)


class NSSetTests(unittest.TestCase):
    def test_is_a_read_only_set(self):
        s = NSSet([3, 1, 2, 3])
        self.assertEqual((len(s), list(s)), (3, [3, 1, 2]))
        self.assertIsInstance(s, collections.abc.Set)
        self.assertNotIsInstance(s, collections.abc.MutableSet)
        self.assertEqual(repr(s), "NSSet([3, 1, 2])")
        self.assertEqual(repr(NSSet()), "NSSet([])")
        for other in ({1, 2, 3}, frozenset({1, 2, 3}), NSSet([1, 2, 3])):
            self.assertTrue(s == other and other == s, other)
            self.assertFalse(s != other or other != s, other)
            self.assertEqual(hash(s), hash(frozenset(other)))
        for other in ({1, 2}, {1, 2, 4}, [3, 1, 2], (3, 1, 2), None):
            self.assertTrue(s != other and other != s, other)
        self.assertEqual({s: 1}[frozenset({1, 2, 3})], 1)
        self.assertTrue(1 in s and 4 not in s and [1] not in s and {1} not in s)
        self.assertEqual((s & {1, 9}, s | {9}, s - {1}, s ^ {1, 9}), ({1}, {1, 2, 3, 9}, {2, 3}, {2, 3, 9}))
        self.assertIsInstance(s | {9}, NSSet)
        self.assertTrue(s <= {1, 2, 3} and {1} < s and s.isdisjoint([7]))
        self.assertRaises(AttributeError, setattr, s, "_items", ())
        self.assertIs(copy.copy(s), s)

    def test_holds_what_python_cannot_hash(self):
        a = NSSet([{"a": 1}, [2], 3, NSSet([4])])
        self.assertEqual(len(a), 4)
        self.assertTrue({"a": 1} in a and [2] in a and {4} in a and frozenset({4}) in a and [3] not in a)
        self.assertEqual(a, NSSet([NSSet([4]), 3, [2], {"a": 1}]))
        self.assertNotEqual(a, NSSet([NSSet([4]), 3, [2], {"a": 2}]))
        self.assertRaises(TypeError, hash, a)
        self.assertEqual(NSSet([{"a": 1}, {"a": 1}]), NSSet([{"a": 1}]))
        deep = copy.deepcopy(a)
        next(iter(deep))["a"] = 2
        self.assertEqual(next(iter(a)), {"a": 1})
        self.assertEqual(pickle.loads(pickle.dumps(a)), a)

    def test_every_operator_takes_what_python_cannot_hash(self):
        n = NSSet([{"a": 1}, [1], 1])
        for other in ({1, 2, 3, 4}, frozenset({1}), NSSet([1, 2, 3, 4]), {2}):
            with self.subTest(other=other):
                self.assertEqual(n - other, NSSet([{"a": 1}, [1]] + ([] if 1 in other else [1])))
                self.assertEqual(other - n, {x for x in other if x != 1})
                both = NSSet([{"a": 1}, [1]] + ([] if 1 in other else [1]) + [x for x in other if x != 1])
                self.assertEqual((n ^ other, other ^ n), (both, both))
                self.assertEqual((n & other, other & n), ({x for x in other if x == 1},) * 2)
                self.assertEqual(len(n | other), 3 + len([x for x in other if x != 1]))
                self.assertEqual(len(other | n), len(n | other))
                self.assertFalse(n <= other or n < other or other >= n or other > n or n == other or other == n)
                self.assertEqual((n >= other, other <= n, n > other, other < n), (set(other) <= {1},) * 4)
                self.assertEqual(n.isdisjoint(other), 1 not in other)
        bigger = NSSet([[1], {"a": 1}, 1, 2])
        self.assertTrue(n <= bigger and n < bigger and bigger >= n and bigger > n)
        self.assertEqual((bigger - n, n - bigger, n ^ bigger), ({2}, set(), {2}))
        self.assertEqual(n - [1], NSSet([{"a": 1}, [1]]))
        self.assertEqual([1, 5] - n, {5})
        self.assertEqual(n & [[1], 5], NSSet([[1]]))
        for operator in (lambda: n <= [1], lambda: n - 1, lambda: n & 1, lambda: n ^ 1):
            self.assertRaises(TypeError, operator)

    def test_items_that_python_has_as_one_stay_two_where_the_library_has_two(self):
        s = with_format("a == %@", NSSet([1])).right_expression.constant_value
        self.assertEqual(s, {1})
        read = NSExpression.expression_for_constant_value(1)
        view = {"nodes": [{"constant_value": {"constant_value": {"set": [1, True, {"real": "1"}]}}}], "root": 0}
        from moof.foundation import _nodes

        read = _nodes.read_view(view, "27.3")
        value = read.constant_value
        self.assertEqual([repr(v) for v in value], ["1", "True", "1.0"])
        self.assertTrue(value != {1} and {1} != value)
        self.assertEqual(read, constant(value))
        self.assertEqual(read, constant(pickle.loads(pickle.dumps(value))))
        self.assertEqual(read, constant(copy.deepcopy(value)))
        self.assertNotEqual(read, constant({1}))

    def counting(self, limit):
        """A kind of int that counts how often any of them are compared, and fails past the limit. A clock would depend on what else the machine does."""
        calls = [0]

        class Counting(int):
            __hash__ = int.__hash__

            def __eq__(self, other):
                calls[0] += 1
                if calls[0] > limit:
                    raise AssertionError("more than %d comparisons" % limit)
                return int(self) == other

        return Counting

    def test_comparing_large_ones_is_not_quadratic(self):
        count = 20_000
        n = self.counting(20 * count)
        a, b = NSSet(map(n, range(count))), NSSet(map(n, reversed(range(count))))
        self.assertTrue(a == b and a == set(b) and set(a) == b)

    def test_large_ones_of_dictionaries_and_lists_are_not_quadratic(self):
        count = 4_000
        n = self.counting(200 * count)

        def items():
            return [{"i": n(i), "l": [n(i), NSSet([n(i)])]} for i in range(count)] + [[n(i)] for i in range(count)]

        a, b = NSSet(items()), NSSet(reversed(items()))
        self.assertTrue(a == b and a <= b and a >= b)
        self.assertEqual((len(a - b), len(a & b), len(a ^ b), len(a | b), a.isdisjoint(b)), (0, 2 * count, 0, 2 * count, False))


class DeepSetTests(unittest.TestCase):
    """The library takes about 60 sets inside of each other, and each operation on two that deep has to take time by their size."""

    def deep(self, levels, innermost):
        value = innermost
        for level in range(levels):
            value = NSSet([value, level])
        return value_of("x", {"x": value})

    def counted(self, limit):
        """Counts the items that are compared and keyed, and fails past the limit, so that a doubling doesn't hang."""
        calls = [0]

        def count(function):
            def counting(*arguments):
                calls[0] += 1
                if calls[0] > limit:
                    self.fail("more than %d calls" % limit)
                return function(*arguments)

            return counting

        return mock.patch.multiple(_set, _key=count(_set._key)), mock.patch.object(NSSet, "__eq__", count(NSSet.__eq__))

    def test_the_deepest_sets_take_time_by_their_size(self):
        for innermost in (0, "a", {"a": 1}, [1]):
            a, b = self.deep(60, innermost), self.deep(60, innermost)
            operations = {
                "==": lambda: self.assertTrue(a == b and not a != b),
                "<= >=": lambda: self.assertTrue(a <= b and a >= b and not a < b),
                "in": lambda: self.assertTrue(all(item in b for item in a)),
                "operators": lambda: self.assertEqual((len(a & b), len(a - b), len(a ^ b), len(a | b), a.isdisjoint(b)), (2, 0, 0, 2, False)),
                "NSSet()": lambda: self.assertEqual(len(NSSet([a, b])), 1),
            }
            if innermost in (0, "a"):
                operations["hash"] = lambda: self.assertEqual({a: 1}[b], 1)
            for name, operation in operations.items():
                keys, equals = self.counted(20 * 120)
                with self.subTest(innermost=innermost, operation=name), keys, equals:
                    operation()

    def test_a_kept_hash_stays_in_its_process(self):
        s = NSSet(["a", NSSet(["b"])])
        hash(s)
        load = "import pickle, sys; s = pickle.loads(sys.stdin.buffer.read()); inner = frozenset(['b']); print(hash(s) == hash(frozenset(['a', inner])) and s in {frozenset(['a', inner])} and inner in s)"
        for seed in ("1", "2"):
            with self.subTest(seed=seed):
                out = subprocess.run([sys.executable, "-c", load], input=pickle.dumps(s), env={**os.environ, "PYTHONHASHSEED": seed}, capture_output=True, check=True).stdout
                self.assertEqual(out.strip(), b"True")

    def test_the_views_of_a_dictionary_are_pythons_own(self):
        d, n = {"k": 1}, NSSet([[1]])
        for operator in (lambda: d.keys() - n, lambda: d.keys() | n, lambda: d.keys() & n, lambda: d.keys() ^ n):
            self.assertRaises(TypeError, operator)
        self.assertEqual(NSSet(d.keys()) - n, {"k"})
        self.assertEqual(len(NSSet(d.keys()) | n), 2)


class SetValueTests(unittest.TestCase):
    def test_in_an_object_an_argument_a_variable_and_a_constant(self):
        for of in (set, frozenset, NSSet, lambda items: dict.fromkeys(items).keys()):
            s = of([1, 2])
            with self.subTest(type=type(s).__name__):
                self.assertTrue(with_format("s.@count == 2")({"s": s}))
                self.assertTrue(with_format("ANY s == 2")({"s": s}))
                self.assertTrue(with_format("2 IN s")({"s": s}))
                self.assertTrue(with_format("s IN {%@}", s)({"s": {2, 1}}))
                self.assertTrue(with_format("x IN %@", s)({"x": 1}))
                self.assertTrue(with_format("%@ == s", s)({"s": {2, 1}}))
                self.assertTrue(with_format("$v == s").evaluate_with_object({"s": s}, {"v": {2, 1}}))
                self.assertTrue(NSComparisonPredicate(key("s"), constant(s), 0, 4)({"s": NSSet([2, 1])}))
                self.assertTrue(evaluate_predicate("s == %@", {"s": s}, arguments=[s]).result)
                self.assertFalse(with_format("s == %@", s)({"s": [1, 2]}))
                self.assertFalse(with_format("s == %@", [1, 2])({"s": s}))

    def test_comes_back_as_an_nsset(self):
        for value in (value_of("s", {"s": {2, 1}}), value_of("s.k", {"s": NSSet([{"k": 2}, {"k": 1}])}), value_of("%@", None, frozenset({2, 1}))):
            self.assertIs(type(value), NSSet)
            self.assertEqual(list(value), [1, 2])
        self.assertIs(type(value_of("x", {"x": set()})), NSSet)
        self.assertEqual(value_of("x", {"x": set()}), set())
        nested = value_of("x", {"x": NSSet([{"a": 1}, NSSet([NSSet(), 2])])})
        self.assertEqual(nested, NSSet([NSSet([2, NSSet()]), {"a": 1}]))
        inside = value_of("x", {"x": {"y": [{1}]}})
        self.assertIs(type(inside["y"][0]), NSSet)

    def test_in_constants_arguments_and_substitution(self):
        p = with_format("a == %@ AND b == $v", {2, 1})
        self.assertEqual(list(p.subpredicates[0].right_expression.constant_value), [1, 2])
        self.assertIs(type(p.canonical_format[1][0]), NSSet)
        format, arguments = p.canonical_format
        self.assertEqual(NSPredicate.from_canonical(format, *arguments), p)
        substituted = p.predicate_with_substitution_variables({"v": {4, 3}})
        self.assertEqual(list(substituted.subpredicates[1].right_expression.constant_value), [3, 4])
        self.assertEqual(substituted.canonical_format[1], [{1, 2}, {3, 4}])
        self.assertIn("NSSet([1, 2])", repr(p.subpredicates[0].right_expression))

    def test_equality_hash_and_stored_forms_do_not_depend_on_the_order(self):
        items = ["b", "a", 3, 1.5, True, None, [1, 2], {"k": NSSet([1, 2])}]
        a, b = NSSet(items), NSSet(reversed(items))
        for one, other in [
            (constant(a), constant(b)),
            (with_format("x == %@", a), with_format("x == %@", b)),
            (NSComparisonPredicate(key("x"), constant(a), 0, 4), NSComparisonPredicate(key("x"), constant(b), 0, 4)),
        ]:
            self.assertEqual((one, hash(one)), (other, hash(other)))
            for copied in (copy.copy(one), copy.deepcopy(one), pickle.loads(pickle.dumps(one))):
                self.assertEqual((copied, hash(copied)), (one, hash(one)))
        self.assertNotEqual(constant({1, 2}), constant([1, 2]))
        self.assertNotEqual(constant({1, 2}), constant({1, 3}))
        p = with_format("x == %@", a)
        self.assertEqual(NSPredicate.from_json(p.to_json()), p)
        self.assertEqual(NSPredicate.from_canonical(p.canonical_format[0], *p.canonical_format[1]), p)
        # a key of a dictionary that is named like the tag is only a key
        self.assertNotEqual(constant({"set": [1, 2]}), constant({"set": [2, 1]}))

    def test_arguments_are_in_an_order(self):
        for arguments in ({"x", "y"}, frozenset(), NSSet([1]), {"a": 1}.keys()):
            with self.subTest(arguments=arguments):
                self.assertRaisesRegex(TypeError, "arguments must be a list or tuple", evaluate_predicate, "a == %@", {}, arguments=arguments)

    def test_parts_are_in_an_order(self):
        a, b = key("a"), key("b")
        p, q = with_format("a == 1"), with_format("b == 2")
        calls = {
            "arguments": [lambda s: NSExpression.expression_for_function("sum:", s), lambda s: NSExpression.expression_for_function(a, "valueForKeyPath:", s)],
            "subexpressions": [NSExpression.expression_for_aggregate],
            "subpredicates": [lambda s: NSCompoundPredicate(1, s), NSCompoundPredicate.and_predicate_with_subpredicates, NSCompoundPredicate.or_predicate_with_subpredicates],
        }
        for name, constructors in calls.items():
            parts = [p, q] if name == "subpredicates" else [a, b]
            for constructor in constructors:
                for s in (set(parts), NSSet(parts), dict.fromkeys(parts).keys()):
                    with self.subTest(name=name, type=type(s).__name__):
                        self.assertRaisesRegex(TypeError, "%s must be in an order" % name, constructor, s)
        # any other iterable has one
        self.assertEqual(NSExpression.expression_for_aggregate(iter([a, b])), NSExpression.expression_for_aggregate((a, b)))

    def test_a_set_that_changes_later_changes_nothing(self):
        inner = [1]
        s = {1, 2}
        arguments = NSSet([inner])
        p, q, c = with_format("x == %@", s), with_format("x == %@", arguments), constant(s)
        s.add(3)
        inner.append(2)
        self.assertTrue(p({"x": {1, 2}}) and q({"x": NSSet([[1]])}))
        self.assertEqual(c, constant({1, 2}))

    def test_nesting_and_what_cannot_be_written(self):
        def nested(levels):
            value = NSSet()
            for _ in range(levels - 1):
                value = NSSet([value])
            return value

        self.assertTrue(with_format("x != nil")({"x": nested(60)}))
        with self.assertRaises(PredicateParseError):
            with_format("x != nil")({"x": nested(70)})
        loop = []
        loop.append(NSSet([loop]))
        self.assertRaisesRegex(ValueError, "nested more than", constant, loop)
        with self.assertRaisesRegex(TypeError, r'variables\["v"\]\["a"\]: cannot encode a value of type object'):
            with_format("x == $v").evaluate_with_object({}, {"v": {"a": {object()}}})
        self.assertRaisesRegex(TypeError, "cannot encode a value of type dict_values", constant, {}.values())


class NodeEqualityFixtureTests(unittest.TestCase):
    def test_every_pair(self):
        from moof.foundation import _nodes

        cases = json.loads((FIXTURES / "node-equality.json").read_text(encoding="utf-8"))
        self.assertGreaterEqual(len(cases), 35)
        for case in cases:
            with self.subTest(id=case["id"]):
                a, b = (_nodes.read_view({"nodes": [{"constant_value": {"constant_value": case[side]}}], "root": 0}, "27.3") for side in ("a", "b"))
                self.assertEqual(("%016x" % a.__hash__(), "%016x" % b.__hash__()), (case["hash_a"], case["hash_b"]))
                self.assertEqual((a == b, b == a, a != b), (case["equal"], case["equal"], not case["equal"]))


class DateInANodeTests(unittest.TestCase):
    """A node is compared and hashed by its dates in the library's form, and writes them as they were."""

    SAME = [
        ('{"date":"2026-01-01T02:00:00.500+02:00"}', '{"date":"2026-01-01T00:00:00.5Z"}'),
        ('{"date":"2026-01-01T05:30:00.123456789+05:30"}', '{"date":"2026-01-01T00:00:00.123456789Z"}'),
        ('{"date":"2026-01-01T00:00:00.000000000Z"}', '{"date":"2026-01-01T00:00:00Z"}'),
        ('{"date":"2026-01-01t00:00:00z"}', '{"date":"2026-01-01T00:00:00Z"}'),
        ('{"date":"2025-12-31T23:00:00-01:00"}', '{"date":"2026-01-01T00:00:00Z"}'),
        ('{"date":"2024-02-28T23:00:00-02:00"}', '{"date":"2024-02-29T01:00:00Z"}'),
        ('{"date":"2026-12-31T23:59:60Z"}', '{"date":"2027-01-01T00:00:00Z"}'),
        ('{"date":"0000-01-01T01:00:00+01:00"}', '{"date":"0000-01-01T00:00:00Z"}'),
        ('{"date":"0001-01-01T00:00:00+00:01"}', '{"date":"0000-12-31T23:59:00Z"}'),
        ('{"date":"9999-12-31T22:00:00.9-01:59"}', '{"date":"9999-12-31T23:59:00.9Z"}'),
        ('[{"date":"2026-01-01T02:00:00.500+02:00"}]', '[{"date":"2026-01-01T00:00:00.5Z"}]'),
        ('{"dictionary":{"d":{"date":"2026-01-01T02:00:00.500+02:00"}}}', '{"dictionary":{"d":{"date":"2026-01-01T00:00:00.5Z"}}}'),
        ('{"set":[{"date":"2026-01-01T02:00:00.500+02:00"},{"date":"2026-01-01T00:00:00.5Z"}]}', '{"set":[{"date":"2026-01-01T00:00:00.5Z"}]}'),
    ]
    DIFFERENT = [
        ('{"date":"2026-01-01T01:00:00.123456789+01:00"}', '{"date":"2026-01-01T00:00:00.123456788Z"}'),
        ('{"date":"2026-01-01T00:00:00+01:00"}', '{"date":"2026-01-01T00:00:00Z"}'),
        ('{"dictionary":{"date":"2026-01-01T02:00:00+02:00"}}', '{"dictionary":{"date":"2026-01-01T00:00:00Z"}}'),
    ]

    def read(self, value):
        from moof.foundation import _nodes

        return _nodes.read_view({"nodes": [{"constant_value": {"constant_value": json.loads(value)}}], "root": 0}, "27.3")

    def test_dates_however_they_are_written(self):
        from moof.foundation import _nodes

        for pairs, equal in ((self.SAME, True), (self.DIFFERENT, False)):
            for a, b in pairs:
                with self.subTest(a=a, b=b):
                    x, y = self.read(a), self.read(b)
                    self.assertEqual((x == y, y == x, hash(x) == hash(y)), (equal, equal, equal))
                    self.assertIn(a, _nodes.view_text(x))

    def test_the_value_of_a_date_with_an_offset(self):
        value = self.read('{"date":"2026-01-01T02:00:00.500+02:00"}').constant_value
        self.assertEqual(value, dt.datetime(2026, 1, 1, 0, 0, 0, 500000, tzinfo=dt.timezone.utc))
        fine = self.read('{"date":"2026-01-01T02:00:00.123456789+02:00"}')
        self.assertEqual(constant(fine.constant_value), fine)


if __name__ == "__main__":
    unittest.main()
