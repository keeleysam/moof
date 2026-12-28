"""The package's own way into the native library, at the edges that its callers never reach."""

import ctypes
import json
import sys
import threading
import unittest
from unittest import mock

from moof import _bridge
from moof.foundation import ErrorCode, evaluate_predicate


def code(response):
    return json.loads(response)["error"]["code"]


class BridgeTests(unittest.TestCase):
    def test_empty_texts(self):
        self.assertEqual(code(_bridge.parse_json("")), ErrorCode.REQUEST_INVALID)
        self.assertEqual(code(_bridge.evaluate_json("")), ErrorCode.REQUEST_INVALID)
        self.assertEqual(code(_bridge.call_json("", "")), ErrorCode.REQUEST_INVALID)
        self.assertEqual(code(_bridge._answer(_bridge._call, None, 0, None, 0)), ErrorCode.REQUEST_INVALID)

    def test_a_text_that_is_not_utf_8(self):
        for text in (b"\xff", b'{"format":"\xc3"}', b'{"format":"a"}\xed\xa0\x80'):
            with self.subTest(text=text):
                self.assertEqual(code(_bridge._answer(_bridge._evaluate, text, len(text))), ErrorCode.REQUEST_INVALID)
                self.assertEqual(code(_bridge._answer(_bridge._call, b"compile", 7, text, len(text))), ErrorCode.REQUEST_INVALID)
        self.assertEqual(code(_bridge._answer(_bridge._call, b"\xff", 1, b"{}", 2)), ErrorCode.REQUEST_INVALID)
        with self.assertRaises(UnicodeEncodeError):
            _bridge.evaluate_json("\ud800")

    def test_huge_texts(self):
        text = "é" * (10 << 20)
        self.assertEqual(json.loads(_bridge.evaluate_json('{"format":"SELF == %@","arguments":[{"value":"' + text + '"}],"object":"' + text + '"}'))["result"], True)
        # and an answer as long: the encoding holds the text
        response = json.loads(_bridge.call_json("compile", '{"format":"SELF == %@","arguments":[{"value":"' + text[: 1 << 20] + '"}]}'))
        self.assertIn(text[: 1 << 20], response["compiled"])

    def test_a_nul_does_not_end_a_text(self):
        self.assertEqual(code(_bridge.evaluate_json('{"format":"1 == 1"}\0')), ErrorCode.REQUEST_INVALID)

    def test_threads_get_their_own_answers(self):
        wrong = []

        def run(n):
            for i in range(300):
                object = {"n": n * 1000 + i, "s": "x" * n * 50}
                if evaluate_predicate("n == %d AND s == '%s'" % (object["n"], object["s"]), object).result is not True:
                    wrong.append(object)
                if 'no op \\"%d\\"' % object["n"] not in _bridge.call_json(str(object["n"]), "{}"):
                    wrong.append(object["n"])

        threads = [threading.Thread(target=run, args=(n,)) for n in range(8)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual(wrong, [])

    def test_other_threads_run_during_a_call(self):
        # a pattern that goes on until the engine's limit of work
        request = json.dumps({"format": "SELF MATCHES '(a|aa)+[bc]'", "object": "a" * 40})

        def seen_running():
            started, ended = threading.Event(), []

            def run():
                started.set()
                _bridge.evaluate_json(request)
                ended.append(True)

            t = threading.Thread(target=run)
            t.start()
            started.wait()
            running = not ended
            t.join()
            return running

        # No thread is made to give up the interpreter, so this one goes on during the other's call only if the call lets it go, however the two are timed. A few tries, in case this one isn't scheduled in the tens of milliseconds the call takes.
        interval = sys.getswitchinterval()
        sys.setswitchinterval(1000)
        try:
            self.assertTrue(any(seen_running() for _ in range(5)))
        finally:
            sys.setswitchinterval(interval)

    def test_a_stopped_call_is_a_runtime_error(self):
        with self.assertRaises(RuntimeError):
            _bridge._answer(lambda *arguments: None)

    def test_an_answer_is_freed_when_reading_it_fails(self):
        freed = []

        def free(answer, length):
            freed.append(length.value)
            real(answer, length)

        real = _bridge._free
        with mock.patch.object(_bridge, "_free", free):
            answer = _bridge.parse_json('{"format":"a == 1"}')
            with mock.patch.object(ctypes, "string_at", side_effect=MemoryError), self.assertRaises(MemoryError):
                _bridge.parse_json('{"format":"a == 1"}')
        self.assertEqual(freed, [len(answer)] * 2)


if __name__ == "__main__":
    unittest.main()
