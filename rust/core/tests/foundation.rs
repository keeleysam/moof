//! NSRegularExpression and compare:options: against the answers of a Mac in spec/foundation/regular-expressions.ndjson and spec/foundation/string-comparisons.ndjson, and what those don't show.

use moof::call_json;
use moof::foundation::{compare, NSComparisonResult, NSMatchingOptions, NSNotFound, NSRange, NSRegularExpression, NSRegularExpressionOptions, NSStringCompareOptions, NSTextCheckingResult};
use serde_json::{json, Value as J};

use NSMatchingOptions as M;
use NSRegularExpressionOptions as O;

fn regex(pattern: &str) -> NSRegularExpression {
    NSRegularExpression::regular_expression_with_pattern(pattern, O::default()).unwrap()
}

fn range(location: usize, length: usize) -> NSRange {
    NSRange::new(location, length)
}

fn recorded(name: &str) -> Vec<String> {
    let path = format!("{}/../../spec/foundation/{name}.ndjson", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.lines().map(str::to_string).collect()
}

// The parts of a line as text, since serde_json's values can't have half of a surrogate pair.
fn parts(line: &str) -> (&str, &str, &str) {
    let (op, rest) = line.strip_prefix(r#"{"op":""#).unwrap().split_once(r#"","request":"#).unwrap();
    let at = rest.rfind(r#","response":"#).or_else(|| rest.rfind(r#","error":"#)).unwrap();
    (op, &rest[..at], &rest[at + 1..rest.len() - 1])
}

#[test]
fn answers_as_a_mac() {
    for name in ["regular-expressions", "string-comparisons"] {
        let lines = recorded(name);
        assert!(lines.len() > 300, "{name}");
        for line in &lines {
            let (op, request, want) = parts(line);
            let got = call_json(op, request);
            match want.strip_prefix(r#""response":"#) {
                Some(want) => assert_eq!(got, want, "{op} {request}"),
                None => {
                    let code = want.strip_prefix(r#""error":"#).unwrap();
                    assert!(got.starts_with(&format!(r#"{{"error":{{"code":{code},"#)), "{op} {request}: {got}");
                }
            }
        }
    }
}

fn number(q: &J, name: &str) -> u64 {
    q[name].as_u64().unwrap_or(0)
}

fn given_range(q: &J) -> Option<NSRange> {
    q.get("range").map(|r| range(r[0].as_u64().unwrap() as usize, r[1].as_u64().unwrap() as usize))
}

fn flat(result: &NSTextCheckingResult) -> Vec<i64> {
    let ranges = (0..result.number_of_ranges()).map(|n| result.range_at_index(n).unwrap());
    ranges.flat_map(|r| if r == NSRange::NOT_FOUND { [-1, 0] } else { [r.location as i64, r.length as i64] }).collect()
}

// The same through the types, but for what a Rust string can't hold.
#[test]
fn the_types_answer_as_a_mac() {
    let mut asked = 0;
    for line in recorded("regular-expressions").iter().chain(&recorded("string-comparisons")) {
        let Ok(line) = serde_json::from_str::<J>(line) else { continue };
        let (op, q) = (line["op"].as_str().unwrap(), &line["request"]);
        let text = |name: &str| q[name].as_str().unwrap();
        let answer = || {
            let matching = M(number(q, "matchingOptions"));
            if op == "string_compare" {
                let order = compare(text("a"), text("b"), NSStringCompareOptions(number(q, "options")), given_range(q))?;
                return Ok(json!({"result": order as i8}));
            }
            if op == "regex_escape" {
                let escape = if q["template"] == true {
                    NSRegularExpression::escaped_template_for_string
                } else {
                    NSRegularExpression::escaped_pattern_for_string
                };
                return Ok(json!({"string": escape(text("string"))}));
            }
            let regex = NSRegularExpression::regular_expression_with_pattern(text("pattern"), O(number(q, "options")))?;
            assert_eq!((regex.pattern(), regex.options().0), (text("pattern"), number(q, "options")));
            Ok(match op {
                "regex_info" => json!({"groups": regex.number_of_capture_groups(), "names": regex.group_names().collect::<std::collections::BTreeMap<_, _>>()}),
                "regex_count" => json!({"count": regex.number_of_matches_in_string(text("string"), matching, given_range(q))?}),
                "regex_replace" => json!({
                    "string": regex.string_by_replacing_matches_in_string(text("string"), matching, given_range(q), text("template"))?,
                    "count": regex.number_of_matches_in_string(text("string"), matching, given_range(q))?,
                }),
                "regex_replacement" => {
                    let flat: Vec<i64> = serde_json::from_value(q["match"].clone()).unwrap();
                    let ranges: Vec<NSRange> = flat.chunks(2).map(|r| usize::try_from(r[0]).map_or(NSRange::NOT_FOUND, |at| range(at, r[1] as usize))).collect();
                    let result = NSTextCheckingResult::regular_expression_checking_result_with_ranges(&ranges, &regex).unwrap();
                    json!({"string": regex.replacement_string_for_result(&result, text("string"), q["offset"].as_i64().unwrap_or(0) as isize, text("template"))?})
                }
                _ if q.get("limit").is_some() => {
                    let first = regex.first_match_in_string(text("string"), matching, given_range(q))?;
                    let found = regex.range_of_first_match_in_string(text("string"), matching, given_range(q))?;
                    assert_eq!(found, first.as_ref().map_or(NSRange::NOT_FOUND, NSTextCheckingResult::range));
                    json!({"matches": first.iter().map(flat).collect::<Vec<_>>()})
                }
                _ => json!({"matches": regex.matches_in_string(text("string"), matching, given_range(q))?.iter().map(flat).collect::<Vec<_>>()}),
            })
        };
        let answer: Result<J, moof::foundation::FoundationError> = answer();
        asked += 1;
        match answer {
            Ok(answer) => assert_eq!(answer, line["response"], "{op} {q}"),
            // the range divided a pair, which leaves half of it
            Err(e) if e.code == "string-half-pair" => assert_eq!(line.get("error"), None, "{op} {q}"),
            Err(e) => assert_eq!(e.code, line["error"], "{op} {q}"),
        }
    }
    assert!(asked > 900, "{asked}");
}

#[test]
fn a_result_has_its_groups() {
    let dates = regex(r"(?<year>\d{4})-(?<month>\d{2})(?<day>-\d{2})?");
    let found = dates.first_match_in_string("due 2025-11", M::default(), None).unwrap().unwrap();
    assert_eq!((found.range(), found.number_of_ranges()), (range(4, 7), 4));
    assert_eq!(found.range_with_name("month"), range(9, 2));
    assert_eq!(found.range_with_name("day"), NSRange::NOT_FOUND);
    assert_eq!(found.range_with_name("nope"), range(NSNotFound, 0));
    assert_eq!((found.range_at_index(3), found.range_at_index(4)), (Some(NSRange::NOT_FOUND), None));
    assert_eq!(found.regular_expression(), &dates);
    let moved = found.result_by_adjusting_ranges_with_offset(-4).unwrap();
    assert_eq!((moved.range(), moved.range_at_index(3)), (range(0, 7), Some(NSRange::NOT_FOUND)));
    assert_eq!(found.result_by_adjusting_ranges_with_offset(-5), None);
    assert_eq!(NSTextCheckingResult::regular_expression_checking_result_with_ranges(&[], &dates), None);
    // the string has changed before the match by the time its replacement is made
    assert_eq!(dates.replacement_string_for_result(&found, "it is due 2025-11", 6, "$2/$1").unwrap(), "11/2025");
}

#[test]
fn equal_with_the_same_pattern_and_options() {
    let with = |pattern, options| NSRegularExpression::regular_expression_with_pattern(pattern, options).unwrap();
    assert_eq!(with("a", O::CASE_INSENSITIVE), with("a", O::CASE_INSENSITIVE));
    assert_ne!(with("a", O::CASE_INSENSITIVE), with("a", O::default()));
    assert_ne!(with("a", O::IGNORE_METACHARACTERS), with("a", O::default()));
    assert_ne!(with("a.", O::IGNORE_METACHARACTERS), with(r"a\.", O::IGNORE_METACHARACTERS));
}

#[test]
fn errors_have_codes() {
    let error = |op: &str, request: J| {
        let response: J = serde_json::from_str(&call_json(op, &request.to_string())).unwrap();
        assert_eq!(response.as_object().unwrap().len(), 1, "{response}");
        response["error"].clone()
    };
    assert_eq!(
        error("regex_info", json!({"pattern": "("})),
        json!({"code": "regex-invalid", "message": "this isn't a regular expression that NSRegularExpression takes: U_REGEX_MISMATCHED_PAREN", "phase": "parse", "values": {"error": "U_REGEX_MISMATCHED_PAREN"}})
    );
    let of = |op: &str, request: J| error(op, request)["code"].as_str().unwrap().to_string();
    for (op, request, code) in [
        ("regex_info", json!({"pattern": "a", "options": 128}), "options-unknown"),
        // the two that report progress to a block
        ("regex_count", json!({"pattern": "a", "string": "a", "matchingOptions": 1}), "options-unknown"),
        ("regex_count", json!({"pattern": "a", "string": "a", "range": [1, 1]}), "range-outside-string"),
        ("regex_count", json!({"pattern": "a", "string": "a", "range": [usize::MAX, 2]}), "range-outside-string"),
        ("regex_count", json!({"pattern": "a", "string": "a", "range": [-1, 0]}), "range-outside-string"),
        ("regex_count", json!({"pattern": "a", "string": "a", "range": [0]}), "request-invalid"),
        ("regex_count", json!({"pattern": "a"}), "request-invalid"),
        ("regex_count", json!({"pattern": 1, "string": "a"}), "request-invalid"),
        ("regex_replace", json!({"pattern": "a", "string": "a"}), "request-invalid"),
        ("regex_replacement", json!({"pattern": "a", "string": "a", "match": [], "template": ""}), "request-invalid"),
        ("regex_replacement", json!({"pattern": "a", "string": "a", "match": [0], "template": ""}), "request-invalid"),
        ("regex_replacement", json!({"pattern": "a", "string": "a", "match": [-2, 1], "template": "$0"}), "range-outside-string"),
        (
            "regex_replacement",
            json!({"pattern": "a", "string": "a", "match": [0, 1], "offset": -1, "template": "$0"}),
            "range-outside-string",
        ),
        (
            "regex_replacement",
            json!({"pattern": "a", "string": "a", "match": [i64::MAX, i64::MAX], "offset": i64::MAX, "template": "$0"}),
            "range-outside-string",
        ),
        ("string_compare", json!({"a": "a", "b": "a", "options": 16}), "options-unknown"),
        ("string_compare", json!({"a": "a", "b": "a", "range": [0, 2]}), "range-outside-string"),
        ("string_compare", json!({"a": "a", "b": "a", "range": [0, -1]}), "range-outside-string"),
        ("string_compare", json!({"a": "a"}), "request-invalid"),
    ] {
        assert_eq!(of(op, request.clone()), code, "{op} {request}");
    }
    // null is the same as leaving it out
    let request = json!({"pattern": "a", "string": "ba", "options": null, "matchingOptions": null, "range": null, "limit": null});
    assert_eq!(call_json("regex_matches", &request.to_string()), r#"{"matches":[[1,1]]}"#);
}

// ICU would go on for hours. A pattern with a backreference is one that remembering what has failed can't help.
#[test]
fn a_slow_search_ends_with_an_error() {
    let text = "a".repeat(40);
    let slow = |e: moof::foundation::FoundationError| assert_eq!(e.code, "regex-too-slow");
    slow(regex(r"(a+)+\1b").first_match_in_string(&text, M::default(), None).unwrap_err());
    assert_eq!(regex(r"(a+)+b").first_match_in_string(&text, M::default(), None).unwrap(), None);
}

// What a short request could turn into gigabytes ends with an error, and an answer as long as its string doesn't.
#[test]
fn an_answer_has_a_limit() {
    let many = "a".repeat(100_000);
    let template = "$0".repeat(1_000);
    let code = |e: moof::foundation::FoundationError| e.code;
    assert_eq!(
        regex("a").string_by_replacing_matches_in_string(&many, M::default(), None, &template).map_err(code),
        Err("regex-answer-too-large")
    );
    // nothing is put in, but it is looked at each time
    assert_eq!(
        regex("(b)?").string_by_replacing_matches_in_string(&many, M::default(), None, &"$1".repeat(1_000)).map_err(code),
        Err("regex-answer-too-large")
    );
    assert_eq!(
        regex(&("()".repeat(1_000) + "a")).matches_in_string(&many, M::default(), None).map(|_| ()).map_err(code),
        Err("regex-answer-too-large")
    );
    assert_eq!(regex("a").string_by_replacing_matches_in_string(&many, M::default(), None, "$0$0").unwrap().len(), 200_000);
}

// The limits grow with the string, so a long one that is no trouble has an answer.
#[test]
fn a_long_string_has_more_room() {
    // 100 steps at each place
    let long = "a".repeat(250_000);
    assert_eq!(regex(&("a".repeat(1_600) + "b")).number_of_matches_in_string(&long, M::default(), None), Ok(0));
    let long = "a".repeat(5_000_000);
    let all = regex("(?s)(.+)");
    assert_eq!(all.string_by_replacing_matches_in_string(&long, M::default(), None, "$1$1$1$1").unwrap().len(), 20_000_000);
}

#[test]
fn a_replacement_has_a_limit() {
    let string = "a".repeat(100_000);
    let all = regex("a+");
    let found = all.first_match_in_string(&string, M::default(), None).unwrap().unwrap();
    let replacement = |count: usize| all.replacement_string_for_result(&found, &string, 0, &"$0".repeat(count)).map(|s| s.len()).map_err(|e| e.code);
    assert_eq!((replacement(10), replacement(200)), (Ok(1_000_000), Err("regex-answer-too-large")));
}

// ICU's stack is full after a few thousand states that have this many groups.
#[test]
fn a_full_stack_has_a_code_of_its_own() {
    let many = regex(&format!("(?:a|b)*c{}", "()".repeat(500)));
    assert_eq!(many.first_match_in_string(&"b".repeat(5_000), M::default(), None).unwrap_err().code, "regex-stack-overflow");
}

#[test]
fn enumerating_is_the_same_as_all_matches() {
    let text = "aa b\r\n😀a aé";
    for pattern in ["a", r"\b", "(a)|(b)?", r"\G.", r"\R|(?=b)"] {
        let regex = regex(pattern);
        for options in [M::default(), M::ANCHORED] {
            for within in [None, Some(range(1, 9)), Some(range(7, 3))] {
                let found: Result<Vec<_>, _> = regex.enumerate_matches_in_string(text, options, within).unwrap().collect();
                assert_eq!(found, regex.matches_in_string(text, options, within), "{pattern} {within:?}");
            }
        }
    }
    assert_eq!(regex("a").enumerate_matches_in_string("a", M::default(), Some(range(1, 1))).unwrap_err().code, "range-outside-string");
    // an error is the last one
    let mut slow = regex(r"(a+)+\1b").enumerate_matches_in_string(&"a".repeat(40), M::default(), None).unwrap();
    assert_eq!(slow.next().unwrap().unwrap_err().code, "regex-too-slow");
    assert!(slow.next().is_none());
}

#[test]
fn a_limit_is_the_most_matches() {
    for (limit, count) in [(0, 0), (1, 1), (2, 2), (3, 3), (9, 3)] {
        let request = json!({"pattern": "a", "string": "banana", "limit": limit});
        let response: J = serde_json::from_str(&call_json("regex_matches", &request.to_string())).unwrap();
        assert_eq!(response["matches"].as_array().unwrap().len(), count, "{limit}");
    }
}

// A compiled pattern is shared by threads.
#[test]
fn can_be_shared() {
    fn shared<T: Send + Sync>() {}
    shared::<NSRegularExpression>();
    shared::<NSTextCheckingResult>();
}

#[test]
fn comparing_sorts() {
    let mut names = ["file10", "File9", "file9", "é", "e", "f"];
    let options = NSStringCompareOptions::NUMERIC | NSStringCompareOptions::CASE_INSENSITIVE | NSStringCompareOptions::FORCED_ORDERING;
    names.sort_by(|a, b| compare(a, b, options, None).unwrap().into());
    assert_eq!(names, ["e", "é", "f", "File9", "file9", "file10"]);
    assert_eq!(compare("a", "b", options, None), Ok(NSComparisonResult::OrderedAscending));
}
