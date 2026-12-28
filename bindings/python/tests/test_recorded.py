"""Every question of the files of recorded answers about regular expressions and string comparison, asked through the public names."""

import json
import pathlib
import unittest

from moof.foundation import NSRegularExpression, NSTextCheckingResult, FoundationError, _regex, compare

SPEC = pathlib.Path(__file__).resolve().parents[3] / "spec" / "foundation"


def ask(op, request):
    """The members of the response, asked for as a program would."""
    string, within = request.get("string"), request.get("range")
    options = request.get("matchingOptions", 0)
    if op == "string_compare":
        return {"result": compare(request["a"], request["b"], request.get("options", 0), within)}
    if op == "regex_escape":
        escape = NSRegularExpression.escaped_template_for_string if request.get("template") else NSRegularExpression.escaped_pattern_for_string
        return {"string": escape(string)}
    expression = NSRegularExpression(request["pattern"], request.get("options", 0))
    if op == "regex_info":
        return {"groups": expression.number_of_capture_groups, "names": expression._names}
    if op == "regex_count":
        return {"count": expression.number_of_matches_in_string(string, options, within)}
    if op == "regex_matches":
        limit = request.get("limit")
        if limit is None:
            matches = expression.matches_in_string(string, options, within)
        else:
            assert limit == 1, "no method has a limit of %d" % limit
            first = expression.first_match_in_string(string, options, within)
            matches = [] if first is None else [first]
        return {"matches": [match._ranges for match in matches]}
    if op == "regex_replace":
        replaced = expression.string_by_replacing_matches_in_string(string, options, within, template=request["template"])
        return {"string": replaced, "count": expression.number_of_matches_in_string(string, options, within)}
    assert op == "regex_replacement", op
    result = NSTextCheckingResult._new(request["match"], expression._names, _regex._Positions(string))
    return {"string": expression.replacement_string_for_result(result, string, request["offset"], request["template"])}


class RecordedTests(unittest.TestCase):
    def test_every_question(self):
        if not SPEC.is_dir():
            self.skipTest("the spec isn't here")
        # A str can hold half of a surrogate pair, so every question can be asked.
        for name, count in (("regular-expressions.ndjson", 633), ("string-comparisons.ndjson", 520)):
            asked, wrong = 0, []
            with open(SPEC / name, encoding="utf-8") as lines:
                for line in lines:
                    question = json.loads(line)
                    asked += 1
                    try:
                        got = ask(question["op"], question["request"])
                    except FoundationError as error:
                        got = error.code
                    want = question.get("error") or question["response"]
                    if got != want:
                        wrong.append((question["op"], question["request"], got, want))
            with self.subTest(name):
                self.assertEqual((asked, len(wrong), wrong[:10]), (count, 0, []))


if __name__ == "__main__":
    unittest.main()
