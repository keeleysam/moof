import json
import pathlib
import unittest

from moof.installerjs import compare_versions

VERSIONS = pathlib.Path(__file__).resolve().parents[3] / "spec" / "installerjs" / "versions.json"


class InstallerJSTests(unittest.TestCase):
    def test_the_versions_of_the_spec(self):
        if not VERSIONS.is_file():
            self.skipTest("the spec isn't here")
        cases = json.loads(VERSIONS.read_text(encoding="utf-8"))
        wrong = [(a, b, got, want) for a, b, want in cases if (got := compare_versions(a, b)) != want]
        self.assertEqual((len(cases) > 0, len(wrong), wrong[:10]), (True, 0, []))

    def test_what_is_not_a_version(self):
        self.assertRaises(TypeError, compare_versions, 1, "1")
        self.assertRaisesRegex(ValueError, "lone surrogate", compare_versions, "\ud800", "1")


if __name__ == "__main__":
    unittest.main()
