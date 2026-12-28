"""Runs every line of spec/foundation/nspredicate/fixtures/*.ndjson through the raw functions, both the ones the package calls and UniFFI's. The request string goes in verbatim and the response must match exactly."""

import json
import pathlib
import unittest

from moof import _bridge, _native

FIXTURES = pathlib.Path(__file__).resolve().parents[3] / "spec" / "foundation" / "nspredicate" / "fixtures"


def answer(library, name, request):
    if name == "releases":
        return _native.releases_json()
    if name == "call":
        # The request of a "call" line names the op, and holds its request as text.
        named = json.loads(request)
        return library.call_json(named["op"], named["request"])
    return {"parse": library.parse_json, "evaluate": library.evaluate_json}[name](request)


class FixtureTests(unittest.TestCase):
    def test_fixtures(self):
        files = sorted(FIXTURES.glob("*.ndjson"))
        self.assertTrue(files, "no fixture files found")
        count = 0
        calls = set()
        for path in files:
            with path.open(encoding="utf-8") as f:
                for line in f:
                    if not line.strip():
                        continue
                    fixture = json.loads(line)
                    with self.subTest(id=fixture["id"]):
                        for library in (_bridge, _native):
                            self.assertEqual(answer(library, fixture["call"], fixture["request"]), fixture["response"], library.__name__)
                    count += 1
                    calls.add(fixture["call"])
        self.assertGreater(count, 23000)
        self.assertEqual(calls, {"parse", "evaluate", "call", "releases"})


if __name__ == "__main__":
    unittest.main()
