"""predicateFormat and description: NSPredicate's own text of a predicate."""

import json
import pathlib
import pickle
import threading
import unittest

from moof.foundation import (
    KeyPath,
    NSComparisonPredicate,
    NSCompoundPredicate,
    NSDirectPredicateModifier,
    NSEqualToPredicateOperatorType,
    NSExpression,
    NSPredicate,
    PredicateParseError,
    _nodes,
)

FIXTURES = pathlib.Path(__file__).resolve().parents[3] / "spec" / "foundation" / "nspredicate" / "fixtures"

key, constant = NSExpression.expression_for_key_path, NSExpression.expression_for_constant_value


def parsed(format, *arguments, **more):
    return NSPredicate.predicate_with_format(format, *arguments, **more)


def equal(left, right, **more):
    return NSComparisonPredicate.predicate_with_left_expression(left, right, NSDirectPredicateModifier, NSEqualToPredicateOperatorType, **more)


def codes(warnings):
    return [str(w.code) for w in warnings]


class PredicateFormatTests(unittest.TestCase):
    def test_quotes_backslashes_and_past_the_bmp(self):
        p = parsed("a == %@", "q\"uo'te\\ \U0001f600")
        self.assertEqual(p.predicate_format, 'a == "q\\"uo\'te\\\\ \U0001f600"')
        self.assertEqual(p.predicate_format_warnings, ())
        self.assertTrue(parsed(p.predicate_format).same_tree(p))

    def test_a_reserved_word_as_a_key(self):
        p = parsed("%K == 1 AND %K.%K == 2", KeyPath("in"), KeyPath("a"), KeyPath("not"))
        self.assertEqual(p.predicate_format, "#in == 1 AND a.#not == 2")

    def test_the_warnings_of_an_expression(self):
        codes = lambda e: [str(w.code) for w in e.predicate_format_warnings]
        nil = NSExpression.expression_with_format("%@", None)
        self.assertEqual((str(nil), codes(nil)), ("nil", ["text-differs"]))
        self.assertEqual(codes(NSExpression.expression_with_format("a.b + 1")), [])
        self.assertEqual(codes(NSExpression.expression_for_constant_value({"a": 1, "b": 2})), ["text-unconfirmed"])
        part = parsed("a == %@", None).right_expression
        self.assertEqual(codes(part), ["text-differs"])
        self.assertEqual(codes(NSExpression.expression_for_aggregate([part])), ["text-differs"])
        subquery = NSExpression.expression_for_subquery(NSExpression.expression_for_key_path("a"), "x", parsed("$x == %@", None))
        self.assertEqual(codes(subquery), ["text-differs"])

    def test_half_a_surrogate_pair(self):
        # an argument with one is refused before there is a predicate, and an escape in a format leaves it out
        with self.assertRaises(ValueError):
            parsed("a == %@", "\ud83d")
        self.assertEqual(parsed('a == "x\\ud83d"').predicate_format, 'a == "x"')

    def test_a_function_on_10_5_is_over_several_lines(self):
        p = parsed("sum:({1, 2}) == 3", release="10.5.8")
        self.assertEqual(p.predicate_format, "sum:(\n    {1, 2}\n) == 3")
        self.assertEqual(p.with_release(None).predicate_format, "sum:({1, 2}) == 3")
        self.assertEqual(str(p.left_expression), "sum:(\n    {1, 2}\n)")
        self.assertEqual(str(pickle.loads(pickle.dumps(p.left_expression))), str(p.left_expression))

    def test_warnings_also_on_the_parts(self):
        p = parsed("a == %@ AND b == 1", None)
        self.assertEqual(p.predicate_format, "a == nil AND b == 1")
        self.assertEqual(codes(p.predicate_format_warnings), ["text-differs"])
        # the view doesn't say which part it is about, so each has it
        for part in p.subpredicates:
            self.assertEqual(codes(part.predicate_format_warnings), ["text-differs"])
        self.assertEqual(p.subpredicates[0].predicate_format, "a == nil")
        self.assertEqual(parsed("a == 1 AND b == 2").subpredicates[0].predicate_format_warnings, ())

    def test_a_key_path_and_one_by_its_selector(self):
        item = parsed("a.b[0] == 1")
        called = equal(NSExpression.expression_for_function(key("a"), "valueForKeyPath:", [constant("b")]), constant(1))
        same = parsed("a.'b' == 1")
        both = NSCompoundPredicate.and_predicate_with_subpredicates([item, called, same])
        text = 'a.b[0] == 1 AND FUNCTION(a, "valueForKeyPath:" , "b") == 1 AND a."b" == 1'
        for p in (both, NSPredicate.from_json(both.to_json()), pickle.loads(pickle.dumps(both))):
            self.assertEqual((p.predicate_format, p.predicate_format_warnings), (text, ()))
        self.assertEqual((item.predicate_format, item.predicate_format_warnings), ("a.b[0] == 1", ()))
        # NSPredicate finds the two equal
        self.assertEqual(called.left_expression, same.left_expression)
        self.assertEqual(hash(called.left_expression), hash(same.left_expression))
        self.assertTrue(called.is_equal(same))
        self.assertEqual((called.left_expression.class_name, same.left_expression.class_name), ("NSFunctionExpression", None))
        self.assertNotIn("class_name", repr(same.left_expression))

    def test_a_predicate_made_from_others_keeps_their_text_differs(self):
        warned, other = parsed("a == %@", None), parsed("b == 1")
        both = NSCompoundPredicate.and_predicate_with_subpredicates([warned, other])
        made = {
            "and": both,
            "not of one": NSCompoundPredicate.not_predicate_with_subpredicate(warned),
            "or of an and": NSCompoundPredicate.or_predicate_with_subpredicates([other, both]),
            "of its sides": equal(warned.left_expression, warned.right_expression),
            "of a part": NSCompoundPredicate.not_predicate_with_subpredicate(parsed("a == %@ AND b == 1", None).subpredicates[0]),
            "in a function": equal(NSExpression.expression_for_function("count:", [NSExpression.expression_for_aggregate([warned.right_expression])]), constant(1)),
            "in a subquery": equal(NSExpression.expression_for_subquery(key("l"), "x", warned), constant(1)),
            "from an expression's format": equal(key("a"), NSExpression.expression_with_format("%@", None)),
            "with another release": both.with_release("14.0"),
            "with variables": NSCompoundPredicate.and_predicate_with_subpredicates([warned, parsed("c == $v")]).predicate_with_substitution_variables({"v": 1}),
            "a part with another release": both.subpredicates[0].with_release("14.0"),
        }
        for name, p in made.items():
            with self.subTest(name):
                self.assertEqual(codes(p.predicate_format_warnings), ["text-differs"])
        # and each part of one made from them
        self.assertEqual(codes(made["with variables"].subpredicates[0].predicate_format_warnings), ["text-differs"])
        self.assertEqual(NSCompoundPredicate.and_predicate_with_subpredicates([other, other]).predicate_format_warnings, ())

    def test_an_expression_has_the_release_of_the_predicate_that_hands_it_out(self):
        data = b"\1\2"
        old = parsed("a == %@", data, release="10.14.6")
        new = equal(old.left_expression, old.right_expression, release="27.3")
        self.assertEqual(new.predicate_format, "a == {length = 2, bytes = 0x0102}")
        self.assertEqual(str(new.right_expression), "{length = 2, bytes = 0x0102}")
        self.assertEqual(new.right_expression, old.right_expression)
        unnamed = equal(key("a"), old.right_expression)
        self.assertEqual(str(unnamed.right_expression), "{length = 2, bytes = 0x0102}")
        for p in (equal(key("a"), constant(data), release="10.14.6"), equal(key("a"), NSExpression.expression_for_function("abs:", [constant(data)]), release="10.14.6")):
            side = p.right_expression
            inner = side.arguments[0] if side.expression_type == 4 else side
            self.assertEqual(str(inner), "<0102>")
            self.assertEqual(str(pickle.loads(pickle.dumps(p)).right_expression), str(side))

    def test_built_and_substituted(self):
        built = equal(key("a"), constant("x"))
        self.assertEqual(built.predicate_format, 'a == "x"')
        self.assertEqual(NSCompoundPredicate.and_predicate_with_subpredicates([built, built]).predicate_format, 'a == "x" AND a == "x"')
        self.assertEqual(parsed("a == $v").predicate_with_substitution_variables({"v": [1, "x"]}).predicate_format, 'a == {1, "x"}')
        self.assertEqual(str(NSExpression.expression_for_function("add:to:", [key("a"), constant(1)])), "a + 1")
        self.assertEqual(str(NSExpression.expression_with_format("a.b + 1")), "a.b + 1")
        self.assertEqual(str(constant("x")), '"x"')

    def test_one_that_cant_be_compiled_still_has_a_text(self):
        named = equal(NSExpression.expression_for_variable("é b"), constant(1))
        with self.assertRaises(PredicateParseError):
            named.evaluate_with_object({})
        self.assertEqual(named.predicate_format, "$é b == 1")
        self.assertEqual(named.predicate_format_warnings, ())

    def test_from_many_threads(self):
        p = parsed("a == 1 AND b IN {'x', 'y'}")
        texts = []

        def read():
            for _ in range(50):
                texts.append((p.predicate_format, str(p.subpredicates[1].right_expression)))

        threads = [threading.Thread(target=read) for _ in range(8)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual(set(texts), {('a == 1 AND b IN {"x", "y"}', '{"x", "y"}')})
        self.assertEqual(len(texts), 400)

    def test_every_text_of_the_fixtures(self):
        """A compiled predicate of a line, or what its view is of, prints what the line has."""
        count = 0
        for name in ("compiled", "view"):
            with (FIXTURES / (name + ".ndjson")).open(encoding="utf-8") as lines:
                for line in (json.loads(text) for text in lines):
                    if "format" not in line:
                        continue
                    with self.subTest(id=line["id"]):
                        request = json.loads(json.loads(line["request"])["request"])
                        response = json.loads(line["response"])
                        compiled = response.get("compiled") or request.get("compiled")
                        # an expression has no warnings to ask for
                        warnings = None
                        if compiled is not None:
                            p = NSPredicate.from_json(compiled)
                            text, warnings = p.predicate_format, codes(p.predicate_format_warnings)
                        else:
                            holder, release = (response, response.get("release")) if "view" in response else (request, request.get("release"))
                            node = _nodes.read_view(holder["view"], release)
                            if isinstance(node, NSPredicate):
                                text, warnings = node.predicate_format, codes(node.predicate_format_warnings)
                            else:
                                text = str(node)
                        self.assertEqual(text, line["format"])
                        if warnings is not None:
                            self.assertEqual(warnings, line.get("format_warnings", []))
                        count += 1
        self.assertGreater(count, 3000)


if __name__ == "__main__":
    unittest.main()
