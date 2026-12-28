//! The JSON entry point: requests and responses as spec/foundation/wire.md writes them.

mod common;

use serde_json::{json, Value as J};

use moof::foundation::{evaluate_predicate_json, parse_predicate_json, releases, releases_json, NSPredicate, ReleaseRequest};

fn response(s: &str) -> J {
    serde_json::from_str(s).unwrap_or_else(|e| panic!("invalid JSON response {e}: {s:.200}"))
}

#[test]
fn round_trip() {
    let spec = common::yaml("spec/foundation/nspredicate/eval.yml");
    let cases = spec["cases"].as_sequence().expect("cases");
    for case in cases.iter().step_by(cases.len() / 5).take(5) {
        let mut req = json!({"format": common::str_of(case, "format")});
        if let Some(o) = case.get("object") {
            req["object"] = serde_json::to_value(o).unwrap();
        }
        if let Some(v) = case.get("variables") {
            req["variables"] = serde_json::to_value(v).unwrap();
        }
        let Some(want) = case.get("result").and_then(|r| r.as_bool()) else { continue };
        let got = response(&evaluate_predicate_json(&req.to_string()));
        assert_eq!(got["result"], json!(want), "{}: {got}", common::str_of(case, "id"));
    }
}

#[test]
fn arguments_and_parse() {
    let req = json!({"format": "%K == %@", "arguments": [{"keypath": "a"}, {"value": 1}]}).to_string();
    assert_eq!(parse_predicate_json(&req), r#"{"ok":true,"warnings":[]}"#);
    let got = response(&evaluate_predicate_json(
        &json!({"format": "%K == %@", "arguments": [{"keypath": "a"}, {"value": 1}], "object": {"dictionary": {"a": 1}}}).to_string(),
    ));
    assert_eq!(got["result"], json!(true));
    let got = response(&parse_predicate_json(r#"{"format":"a =="}"#));
    assert!(got["error"]["code"].is_string() && got["error"]["position"].is_u64(), "{got}");
}

#[test]
fn malformed_requests() {
    for req in ["", "{", "{\"format\": 1}", "{\"format\":\"a==1\",\"object\":{\"real\":\"x\"}}"] {
        let got = response(&evaluate_predicate_json(req));
        assert_eq!(got["error"]["phase"], json!("request"), "{req:?}: {got}");
        // parse_predicate_json doesn't read the object
        if !req.contains("object") {
            assert!(response(&parse_predicate_json(req))["error"]["code"].is_string());
        }
    }
}

#[test]
fn phases() {
    let got = response(&evaluate_predicate_json(r#"{"format":"a ==","release":"27.2.1-26B131"}"#));
    assert_eq!(got["error"]["phase"], json!("parse"));
    assert!(got["error"]["position"].is_u64());
    let got = response(&evaluate_predicate_json(r#"{"format":"a == 1","release":"nonsense"}"#));
    assert_eq!(got["error"]["phase"], json!("release"));
    assert!(got["error"].get("position").is_none());
    let got = response(&evaluate_predicate_json(r#"{"format":"a == 1","now":"2026-01-01T00:00:00Z","object":{"dictionary":{"a":1}}}"#));
    assert_eq!(got["result"], json!(true));
}

// An unoptimized build needs more stack for the deepest predicates than a test thread has (see spec_parse.rs).
#[test]
fn now_is_checked() {
    for now in [
        "2026-01-01T00:00:00+1é:00",
        "9999-12-31T23:59:59-00:01",
        "2026-99-01T00:00:00Z",
        "2026-01-00T00:00:00Z",
        "+026-01-01T00:00:00Z",
    ] {
        let got = response(&evaluate_predicate_json(&json!({"format": "a == 1", "now": now}).to_string()));
        assert_eq!(got["error"]["phase"], json!("request"), "{now}: {got}");
    }
    let got = response(&evaluate_predicate_json(r#"{"format":"now() == now()","now":"2026-12-20T00:00:00Z"}"#));
    assert_eq!(got["result"], json!(true), "{got}");
}

// A date that is written as it should be and that the library can't hold is told from one that isn't a date, wherever a request has one.
#[test]
fn a_date_out_of_range_says_so() {
    let detail = |request: J| {
        let got = response(&evaluate_predicate_json(&request.to_string()));
        assert_eq!(got["error"]["code"], "request-invalid", "{request}: {got}");
        got["error"]["message"].as_str().unwrap().to_string()
    };
    let range = "outside the dates this library can hold, 0000-01-01T00:00:00Z to 9999-12-31T23:59:59.999999999Z";
    let (first, last) = ("0000-01-01T00:00:00Z", "9999-12-31T23:59:59.999999999Z");
    for (date, inside) in [
        (first, true),
        (last, true),
        ("0000-01-01T00:00:00+00:01", false),
        ("9999-12-31T23:59:59-00:01", false),
        ("0000-01-01T00:01:00+00:01", true),
        ("4001-01-01T00:00:00Z", true),
    ] {
        for request in [
            json!({"format": "TRUEPREDICATE", "now": date}),
            json!({"format": "TRUEPREDICATE", "object": {"date": date}}),
            json!({"format": "TRUEPREDICATE", "variables": {"v": [{"date": date}]}}),
            json!({"format": "a == %@", "arguments": [{"value": {"date": date}}]}),
        ] {
            if inside {
                assert!(response(&evaluate_predicate_json(&request.to_string())).get("error").is_none(), "{request}");
            } else {
                let got = detail(request);
                assert!(got.contains(range) && !got.contains("RFC 3339"), "{got}");
            }
        }
    }
    assert!(detail(json!({"format": "a", "now": "yesterday"})).ends_with("now is not an RFC 3339 time"));
    assert!(detail(json!({"format": "a", "object": {"date": "yesterday"}})).contains("not an RFC 3339 date"));
}

#[test]
fn huge_input() {
    std::thread::Builder::new().stack_size(16 << 20).spawn(huge_input_cases).unwrap().join().unwrap();
}

fn huge_input_cases() {
    let req = json!({"format": format!("a == 1{}", " ".repeat(10 << 20))}).to_string();
    response(&evaluate_predicate_json(&req));
    let req = json!({"format": "(".repeat(100_000)}).to_string();
    let got = response(&evaluate_predicate_json(&req));
    assert!(got.get("error").is_some());
}

#[test]
fn key_order() {
    assert_eq!(evaluate_predicate_json(r#"{"format":"a == 1"}"#), r#"{"result":false,"warnings":[],"release":"27.2.1-26B131"}"#);
}

#[test]
fn release_list() {
    let got = response(&releases_json());
    let list = got.as_array().unwrap();
    assert_eq!(list.len(), releases().len());
    assert_eq!(list.iter().filter(|r| r["default"] == json!(true)).count(), 1);
    assert!(releases_json().starts_with(r#"[{"name":""#));
}

// parse has the warnings that the predicate has when it is compiled for the default release.
#[test]
fn parse_warnings() {
    for format in [
        "size == 10",
        "a == 1",
        "a.nil == 1 AND b.nil == 2 AND first == last",
        "SUBQUERY(l, $x, $x.size == 1).@count == 0",
        "l[first] == 1",
    ] {
        let compiled = NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::LatestStable).unwrap();
        assert_eq!(moof::foundation::parse_predicate(format).unwrap().warnings(), compiled.warnings(), "{format}");
        let expected: Vec<_> = compiled.warnings().iter().map(|w| json!({"code": w.code, "message": w.message})).collect();
        let got = response(&parse_predicate_json(&json!({ "format": format }).to_string()));
        assert_eq!(got, json!({"ok": true, "warnings": expected}), "{format}");
    }
    assert_eq!(moof::foundation::parse_predicate("size == 10").unwrap().warnings()[0].code, "bare-word");
}
