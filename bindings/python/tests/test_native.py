import datetime as dt
import struct
import unittest
from unittest import mock

from moof import _native
from moof.foundation import ErrorCode, KeyPath, PredicateParseResult, Release, _build_request, _encode_now, _encode_value, _members, evaluate_predicate, parse_predicate, releases

UTC = dt.timezone.utc

# Expected texts come from writeReal in foundation/values.go, keyed by the IEEE-754 bits of the input.
REAL_CASES = [
    (0x0000000000000001, "5e-324"),
    (0x7FEFFFFFFFFFFFFF, "1.7976931348623157e+308"),
    (0x3FB999999999999A, "0.1"),
    (0x444B1AE4D6E2EF50, "1e+21"),
    (0x3EB0C6F7A0B5ED8D, "0.000001"),
    (0x3E7AD7F29ABCAF48, "1e-7"),
    (0x4341C37937E08000, "10000000000000000"),
    (0x441AC53A7E04BCDA, "123456789012345680000"),
    (0x44C52D02C7E14AF6, "2e+23"),
    (0x8000000000000000, "-0"),
    (0x0000000000000000, "0"),
    (0x7FF8000000000001, "NaN"),
    (0x7FF0000000000000, "+Inf"),
    (0xFFF0000000000000, "-Inf"),
    (0x3FF8000000000000, "1.5"),
    (0xBDF12E0BE826D695, "-2.5e-10"),
    (0x4059000000000000, "100"),
    (0x4415AF1D78B58C40, "100000000000000000000"),
    (0x40FE240C9FBE76C9, "123456.789"),
    (0x3EB0C6F784902B25, "9.999999e-7"),
    (0x45246C4F94F99599, "1.2345e+25"),
    (0xD4B249AD2594C37D, "-1e+100"),
    (0x4011666666666666, "4.35"),
    (0x3EB4B3FD5942CD96, "0.000001234"),
]


def encode(value):
    return _encode_value(value)


class RealTests(unittest.TestCase):
    def test_edge_values_match_go(self):
        for bits, text in REAL_CASES:
            x = struct.unpack(">d", struct.pack(">Q", bits))[0]
            with self.subTest(bits=hex(bits), text=text):
                self.assertEqual(encode(x), '{"real":"%s"}' % text)

    def test_named_values(self):
        self.assertEqual(encode(1e-6), '{"real":"0.000001"}')
        self.assertEqual(encode(1e-7), '{"real":"1e-7"}')
        self.assertEqual(encode(1e21), '{"real":"1e+21"}')
        self.assertEqual(encode(-0.0), '{"real":"-0"}')
        self.assertEqual(encode(float("nan")), '{"real":"NaN"}')
        self.assertEqual(encode(float("inf")), '{"real":"+Inf"}')
        self.assertEqual(encode(float("-inf")), '{"real":"-Inf"}')


class ValueTests(unittest.TestCase):
    def test_scalars(self):
        self.assertEqual(encode(None), "null")
        self.assertEqual(encode(True), "true")
        self.assertEqual(encode(False), "false")
        self.assertEqual(encode(1), "1")
        self.assertEqual(encode(-(2**63)), str(-(2**63)))
        self.assertEqual(encode(2**63 - 1), str(2**63 - 1))

    def test_int_outside_i64_overflows(self):
        for n in (2**63, -(2**63) - 1, 10**30):
            with self.subTest(n=n), self.assertRaises(OverflowError):
                encode(n)

    def test_strings(self):
        self.assertEqual(encode("a b\b\x1f\"\\/<>&é\U0001F600\t"), '"a\\u2028b\\b\\u001f\\"\\\\/<>&é\U0001F600\\t"')
        with self.assertRaises(ValueError):
            encode("\ud800")

    def test_data_is_padded_base64(self):
        self.assertEqual(encode(b"hi!"), '{"data":"aGkh"}')
        self.assertEqual(encode(b"hi"), '{"data":"aGk="}')
        self.assertEqual(encode(b""), '{"data":""}')
        self.assertEqual(encode(bytearray(b"h")), '{"data":"aA=="}')

    def test_containers(self):
        self.assertEqual(encode([1, [2.5], None]), '[1,[{"real":"2.5"}],null]')
        self.assertEqual(encode((1, 2)), "[1,2]")
        self.assertEqual(encode({"b": 1, "a": b"hi!", "é": 2, "Z": 3}), '{"dictionary":{"Z":3,"a":{"data":"aGkh"},"b":1,"é":2}}')

    def test_dictionary_keys_named_like_tags_are_plain_keys(self):
        self.assertEqual(encode({"real": "1", "int": 2}), '{"dictionary":{"int":2,"real":"1"}}')
        self.assertEqual(encode({}), '{"dictionary":{}}')

    def test_dictionary_keys_must_be_strings(self):
        with self.assertRaises(TypeError):
            encode({1: 2})

    def test_unknown_types_raise_type_error(self):
        for v in (object(), {}.values(), 1j, dt.date(2020, 1, 1), dt.timedelta(1)):
            with self.subTest(v=v), self.assertRaises(TypeError):
                encode(v)

    def test_a_float_whose_repr_is_its_own(self):
        # as numpy 2's float64, whose repr is np.float64(1e-07)
        class Float64(float):
            def __repr__(self):
                return "np.float64(%s)" % float.__repr__(self)

            def __abs__(self):
                return Float64(float.__abs__(self))

        for x in (1e-7, -1e-7, 1e16, 1e22, -1.5e300, 1.5, float("inf")):
            with self.subTest(x=x):
                self.assertEqual(encode(Float64(x)), encode(x))
                self.assertIs(evaluate_predicate("SELF == %@", Float64(x), arguments=[x]).result, True)

    def test_only_short_dictionary_keys_are_kept(self):
        _members.cache_clear()
        self.addCleanup(_members.cache_clear)
        long = {"a" * 3000: 1, "b" * 3000: 2}
        self.assertEqual(encode(long), '{"dictionary":{"%s":1,"%s":2}}' % ("a" * 3000, "b" * 3000))
        self.assertEqual(_members.cache_info().currsize, 0)
        encode({"a" * 4096: 1})
        self.assertEqual(_members.cache_info().currsize, 1)
        encode({"a" * 4097: 1})
        self.assertEqual(_members.cache_info().currsize, 1)
        for keys in ({1: 2}, {("a",): 2}, {"a": 1, 2: 3}):
            with self.subTest(keys=keys), self.assertRaisesRegex(TypeError, "dictionary keys must be str"):
                encode(keys)

    def test_dates(self):
        self.assertEqual(encode(dt.datetime(2001, 1, 1, tzinfo=UTC)), '{"date":"2001-01-01T00:00:00Z"}')
        self.assertEqual(encode(dt.datetime(2001, 1, 1, 0, 0, 0, 500000, tzinfo=UTC)), '{"date":"2001-01-01T00:00:00.5Z"}')
        self.assertEqual(encode(dt.datetime(2001, 1, 1, 0, 0, 0, 1, tzinfo=UTC)), '{"date":"2001-01-01T00:00:00.000001Z"}')
        east = dt.timezone(dt.timedelta(hours=5, minutes=30))
        self.assertEqual(encode(dt.datetime(2001, 1, 1, 5, 30, tzinfo=east)), '{"date":"2001-01-01T00:00:00Z"}')
        self.assertEqual(encode(dt.datetime(1, 1, 1, tzinfo=UTC)), '{"date":"0001-01-01T00:00:00Z"}')
        self.assertEqual(encode(dt.datetime(9999, 12, 31, 23, 59, 59, tzinfo=UTC)), '{"date":"9999-12-31T23:59:59Z"}')

    def test_naive_date_is_a_type_error(self):
        with self.assertRaises(TypeError):
            encode(dt.datetime(2001, 1, 1))

    def test_dates_outside_0000_to_9999_are_value_errors(self):
        # 0001-01-01T00:00+01:00 is year 0 in UTC, and 9999-12-31T23:59+00:00 is fine but +hours past it is year 10000.
        with self.assertRaises(ValueError):
            encode(dt.datetime(1, 1, 1, 0, 0, tzinfo=dt.timezone(dt.timedelta(hours=1))))
        with self.assertRaises(ValueError):
            encode(dt.datetime(9999, 12, 31, 23, 0, tzinfo=dt.timezone(-dt.timedelta(hours=2))))

    def test_nesting_is_capped_without_recursion_error(self):
        deep = []
        for _ in range(1000):
            deep = [deep]
        encode(deep)
        deep = [deep]
        with self.assertRaises(ValueError):
            encode(deep)
        cyclic = []
        cyclic.append(cyclic)
        with self.assertRaises(ValueError):
            encode(cyclic)
        cyclic_dict = {}
        cyclic_dict["k"] = cyclic_dict
        with self.assertRaises(ValueError):
            encode(cyclic_dict)
        wide = []
        wide.extend([wide, wide])
        with self.assertRaises(ValueError):
            encode(wide)

    def test_bool_is_not_int(self):
        now = dt.datetime(2026, 12, 20, tzinfo=UTC)
        request = _build_request("a == %@", {"a": True}, None, [True], None, now, True)
        self.assertEqual(request, '{"format":"a == %@","arguments":[{"value":true}],"object":{"dictionary":{"a":true}},"now":"2026-12-20T00:00:00Z"}')

    def test_bare_str_arguments_are_a_type_error(self):
        with self.assertRaises(TypeError):
            evaluate_predicate("a == %@", arguments="x")
        with self.assertRaises(TypeError):
            parse_predicate("a == %@", arguments=b"x")

    def test_key_path_argument(self):
        request = _build_request("%K == %@", None, None, [KeyPath("a"), 1], None, None, False)
        self.assertEqual(request, '{"format":"%K == %@","arguments":[{"keypath":"a"},{"value":1}]}')


class EvaluateTests(unittest.TestCase):
    def test_true_is_json_true(self):
        r = evaluate_predicate("a == true", {"a": True})
        self.assertIsNone(r.error)
        self.assertIs(r.result, True)
        self.assertFalse(evaluate_predicate("a == true", {"a": False}).result)

    def test_integer_versus_real_division(self):
        self.assertIs(evaluate_predicate("a / 3 == 1", {"a": 4}).result, True)
        self.assertIs(evaluate_predicate("a / 3 == 1", {"a": 4.0}).result, False)

    def test_naive_datetime_raises(self):
        with self.assertRaises(TypeError):
            evaluate_predicate("a == %@", {"a": 1}, arguments=[dt.datetime(2020, 1, 1)])
        with self.assertRaises(TypeError):
            evaluate_predicate("TRUEPREDICATE", now=dt.datetime(2020, 1, 1))

    def test_parse_error_position_counts_characters(self):
        r = evaluate_predicate('"\U0001F600" ==')
        self.assertIsNone(r.result)
        self.assertEqual(r.error.phase, "parse")
        self.assertEqual(r.error.position, 6)
        p = parse_predicate('"\U0001F600" ==')
        self.assertIsInstance(p, PredicateParseResult)
        self.assertFalse(p.ok)
        self.assertEqual(p.error.position, 6)

    def test_deep_nesting_is_an_error_and_the_engine_survives(self):
        r = evaluate_predicate("(" * 100000)
        self.assertIsNotNone(r.error)
        self.assertIs(evaluate_predicate("a == 4", {"a": 4}).result, True)

    def test_now_works_without_now(self):
        r = evaluate_predicate("now() > %@", arguments=[dt.datetime(2020, 1, 1, tzinfo=UTC)])
        self.assertIsNone(r.error)
        self.assertIs(r.result, True)
        self.assertIsNone(evaluate_predicate("now() == now()").error)

    def test_the_clock_is_written_as_a_time(self):
        for nanoseconds, text in (
            (0, '"1970-01-01T00:00:00.000000000Z"'),
            (1_798_000_000_000_000_001, '"2026-12-23T04:26:40.000000001Z"'),
            (1_798_000_000_999_999_999, '"2026-12-23T04:26:40.999999999Z"'),
            (1_798_000_001_000_000_000, '"2026-12-23T04:26:41.000000000Z"'),
        ):
            with mock.patch("time.time_ns", return_value=nanoseconds):
                self.assertEqual(_encode_now(None), text)

    def test_explicit_now(self):
        now = dt.datetime(2026, 12, 20, tzinfo=UTC)
        self.assertIs(evaluate_predicate("now() == %@", arguments=[now], now=now).result, True)
        self.assertIs(evaluate_predicate("now() == %@", arguments=[now], now="2026-12-20T00:00:00Z").result, True)

    def test_unrecorded_release_warns(self):
        r = evaluate_predicate("a == 4", {"a": 4}, release="15.5")
        self.assertIsNone(r.error)
        self.assertTrue(r.warnings)
        self.assertEqual(r.warnings[0].code, "release-not-recorded")

    def test_arguments_variables_and_dates(self):
        when = dt.datetime(2001, 1, 1, 0, 0, 0, 500, tzinfo=UTC)
        r = evaluate_predicate("%K == %@ AND $v == 2 AND d == %@", {"a": 4, "d": when}, variables={"v": 2}, arguments=[KeyPath("a"), 4, when])
        self.assertIsNone(r.error)
        self.assertIs(r.result, True)

    def test_results_are_frozen(self):
        r = evaluate_predicate("TRUEPREDICATE")
        with self.assertRaises(AttributeError):
            r.result = False

    def test_empty_or_none_release_is_the_default(self):
        latest = next(r.name for r in releases() if r.default)
        for release in ("", None):
            r = evaluate_predicate("1 == 1", release=release)
            self.assertIsNone(r.error, repr(release))
            self.assertIs(r.result, True)
            self.assertEqual(r.release, latest)
        # the raw JSON function still rejects an empty release
        self.assertIn('"code":"release-invalid"', _native.evaluate_json('{"format":"1 == 1","release":""}'))

    def test_ten_megabyte_format_is_true(self):
        pad = " " * (5 << 20)
        r = evaluate_predicate(pad + "TRUEPREDICATE" + pad)
        self.assertIsNone(r.error)
        self.assertIs(r.result, True)

    def test_releases(self):
        rs = releases()
        self.assertTrue(rs)
        self.assertIsInstance(rs[0], Release)
        self.assertEqual(sum(1 for r in rs if r.default), 1)


class ErrorCodeTests(unittest.TestCase):
    def test_constants_are_the_codes_the_library_reports(self):
        self.assertEqual(parse_predicate("a ==").error.code, ErrorCode.EXPECTED_VALUE)
        self.assertEqual(evaluate_predicate("1 == 1", release="15.5").warnings[0].code, ErrorCode.RELEASE_NOT_RECORDED)
        self.assertEqual(str(ErrorCode.EXPECTED_VALUE), "expected-value")
        self.assertEqual(f"{ErrorCode.EXPECTED_VALUE}", "expected-value")


if __name__ == "__main__":
    unittest.main()
