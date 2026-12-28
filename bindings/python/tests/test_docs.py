"""Runs the Python examples of the README and the docs, and checks what their comments say they print."""

import contextlib
import io
import pathlib
import re
import unittest

import moof.foundation

ROOT = pathlib.Path(__file__).resolve().parents[3]
# Each file's examples run in order, and a later one can use the names of an earlier one.
FILES = ("README.md", "bindings/python/README.md", "docs/installing.md", "docs/predicates.md", "docs/beyond-apple.md", "docs/releases.md", "docs/regular-expressions.md", "docs/comparing-strings.md")


class DocsTests(unittest.TestCase):
    def test_examples(self):
        if not (ROOT / "docs").is_dir():
            self.skipTest("the docs aren't here")
        for name in FILES:
            text = (ROOT / name).read_text(encoding="utf-8")
            names = {}
            for block in re.finditer(r"^```python\n(.*?)^```", text, re.M | re.S):
                line = text.count("\n", 0, block.start()) + 2
                with self.subTest("%s:%d" % (name, line)):
                    self.run_example(block.group(1), names)

    def run_example(self, code, names):
        # A comment such as "# PredicateParseError: the message" says what the block raises.
        raises = re.search(r"^# (\w+Error): (.*)$", code, re.M)
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            if raises:
                with self.assertRaises(getattr(moof.foundation, raises.group(1))) as raised:
                    exec(code, names)
                self.assertIn(raises.group(2), str(raised.exception))
                return
            exec(code, names)
        printed = output.getvalue().splitlines()
        # What is printed is in a comment after the print, or in comments on lines of their own.
        for expected in re.findall(r"(?:^|print\(.*  )# (.*)$", code, re.M):
            self.assertIn(expected, printed)


if __name__ == "__main__":
    unittest.main()
