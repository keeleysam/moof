//! call_json, the JSON entry point of compiled predicates (spec/foundation/wire.md, "Calls on compiled predicates").

#[cfg(not(debug_assertions))]
mod common;

#[cfg(not(debug_assertions))]
use common::{deepest, deepest_trees};
use serde_json::{json, Value as J};

use moof::call_json;
use moof::foundation::{evaluate_predicate_json, NSPredicate, ReleaseRequest};

const NOW: &str = "2026-12-20T00:00:00Z";

fn call(op: &str, request: J) -> J {
    raw(op, &request.to_string())
}

fn raw(op: &str, request: &str) -> J {
    let response = call_json(op, request);
    serde_json::from_str(&response).unwrap_or_else(|e| panic!("{op}: {e}: {response}"))
}

// compiled is the encoding of a format for the default release.
fn compiled(format: &str) -> String {
    call("compile", json!({"format": format}))["compiled"].as_str().unwrap_or_else(|| panic!("{format}")).to_string()
}

fn codes(warnings: &J) -> Vec<&str> {
    warnings.as_array().unwrap().iter().map(|w| w["code"].as_str().unwrap()).collect()
}

fn error(response: &J) -> (&str, &str) {
    let e = &response["error"];
    (e["code"].as_str().unwrap_or_else(|| panic!("no error in {response}")), e["phase"].as_str().unwrap())
}

// assert_before_the_first_release checks for the refusal of a release older than any with predicates, whose code has the project's name.
fn assert_before_the_first_release(response: &J) {
    let (code, phase) = error(response);
    assert!(code.starts_with("release-before-") && phase == "release", "{response}");
}

// keys are a response's in the order written.
fn keys(response: &str) -> Vec<String> {
    let mut found: Vec<(usize, String)> = serde_json::from_str::<J>(response)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .map(|k| (response.find(&format!("\"{k}\":")).unwrap(), k.clone()))
        .collect();
    found.sort();
    found.into_iter().map(|(_, k)| k).collect()
}

#[test]
fn compile_returns_the_encoding_and_what_it_derives() {
    let request = json!({"format": "%K == %@", "arguments": [{"keypath": "a"}, {"value": 1}], "release": "99"}).to_string();
    let response = call_json("compile", &request);
    assert_eq!(keys(&response), ["compiled", "release", "warnings", "derived"]);
    let r = raw("compile", &request);
    let text = r["compiled"].as_str().unwrap();
    let p = NSPredicate::decode(text).unwrap();
    assert_eq!(p.encode(), text);
    assert_eq!(r["release"], p.release().name());
    assert_eq!(codes(&r["warnings"]), ["release-not-recorded"]);
    assert_eq!(r["derived"], serde_json::from_str::<J>(text).unwrap()["derived"]);
    assert_eq!(r["derived"]["key"], p.strict_key());
    // the canonical format compiles to the same predicate
    let canonical = &r["derived"]["canonical"];
    let again = call("compile_canonical", json!({"format": canonical["format"], "arguments": canonical["arguments"], "release": "99"}));
    for same in ["canonical", "tree_key", "apple_key"] {
        assert_eq!(again["derived"][same], r["derived"][same]);
    }
}

#[test]
fn compile_errors() {
    let r = call("compile", json!({"format": "a =="}));
    assert_eq!(error(&r).1, "parse");
    assert_eq!(r["error"]["position"], 4);
    assert_eq!(r["warnings"], json!([]));
    assert_before_the_first_release(&call("compile", json!({"format": "a == 1", "release": "9"})));
    let r = call("compile_canonical", json!({"format": "uppercase:(a) == 'A'", "release": "10.4.11"}));
    assert_eq!(error(&r), ("release-doesnt-parse", "parse"));
    assert_eq!(r["error"].get("position"), None);
    for bad in [json!({}), json!([]), json!({"format": "a == 1", "release": 5})] {
        assert_eq!(error(&call("compile", bad)), ("request-invalid", "request"));
    }
}

#[test]
fn decode_takes_the_text_or_the_object() {
    let made = call_json("compile", r#"{"format":"a == 1"}"#);
    let text = compiled("a == 1");
    assert_eq!(call_json("decode", &json!({"compiled": text}).to_string()), made);
    assert_eq!(call_json("decode", &format!(r#"{{ "compiled" : {text} }}"#)), made);
    let forged = text.replace(r#""format":"a == 1""#, r#""format":"a == 2""#);
    assert_eq!(error(&call("decode", json!({"compiled": forged}))), ("compiled-source-mismatch", "request"));
    for bad in [json!({}), json!({"compiled": 1}), json!({"compiled": null}), json!({"compiled": [text]})] {
        assert_eq!(error(&call("decode", bad)), ("request-invalid", "request"));
    }
    assert_eq!(error(&call("decode", json!({"compiled": "{}"}))), ("compiled-invalid", "request"));
    // a key written twice is refused in the object form too
    let twice = text.replacen('{', r#"{"version":1,"#, 1);
    assert_eq!(error(&raw("decode", &format!(r#"{{"compiled":{twice}}}"#))), ("compiled-invalid", "request"));
}

// An evaluation of a compiled predicate answers as evaluate_predicate_json does, to the byte, errors and warnings too.
#[test]
fn evaluate_answers_as_evaluate_json_does() {
    let spec: serde_yaml::Value = serde_yaml::from_str(include_str!("../../../spec/foundation/nspredicate/eval.yml")).unwrap();
    let mut compared = 0;
    for c in spec["cases"].as_sequence().unwrap() {
        for release in ["27.3", "10.4.11", "99"] {
            let mut request = json!({"format": c["format"].as_str().unwrap(), "release": release, "now": NOW});
            for field in ["arguments", "object", "variables"] {
                if let Some(v) = c.get(field) {
                    request[field] = serde_json::to_value(v).unwrap();
                }
            }
            let made = call("compile", request.clone());
            let Some(text) = made["compiled"].as_str() else {
                continue;
            };
            request["compiled"] = json!(text);
            assert_eq!(call_json("evaluate", &request.to_string()), evaluate_predicate_json(&request.to_string()), "{request}");
            compared += 1;
        }
    }
    assert!(compared > 1000, "{compared}");
}

#[test]
fn evaluate_reads_its_request() {
    let p = compiled("a == $v");
    let request = json!({"compiled": p, "object": {"dictionary": {"a": 1}}, "variables": {"v": 1}});
    assert_eq!(call("evaluate", request)["result"], true);
    assert_eq!(call("evaluate", json!({"compiled": compiled("SELF == nil")}))["result"], true);
    for bad in [
        json!({"object": 1}),
        json!({"compiled": p, "object": {"real": 1.5}}),
        json!({"compiled": p, "variables": []}),
        json!({"compiled": p, "now": "yesterday"}),
        json!({"compiled": p, "now": 1}),
    ] {
        let r = call("evaluate", bad);
        assert_eq!(error(&r), ("request-invalid", "request"));
        assert_eq!(r["warnings"], json!([]));
    }
    let r = call("evaluate", json!({"compiled": "x"}));
    assert_eq!(error(&r), ("compiled-invalid", "request"));
    assert_eq!(r.get("release"), None);
}

#[test]
fn evaluate_many_keeps_each_error_in_its_place() {
    let p = compiled("a == 1");
    let objects = json!([{"dictionary": {"a": 1}}, {"real": 1.5}, {"dictionary": {"a": 2}}, "text"]);
    let r = call("evaluate_many", json!({"compiled": p, "objects": objects, "now": NOW}));
    let alone: Vec<J> = objects.as_array().unwrap().iter().map(|o| call("evaluate", json!({"compiled": p, "object": o, "now": NOW}))).collect();
    assert_eq!(r, json!({ "results": alone }));
    let results = &r["results"];
    assert_eq!(results[0]["result"], true);
    assert_eq!(error(&results[1]), ("request-invalid", "request"));
    assert_eq!(results[2]["result"], false);
    assert_eq!(error(&results[3]), ("key-of-value", "evaluate"));
    assert_eq!(call_json("evaluate_many", &json!({"compiled": p, "objects": []}).to_string()), r#"{"results":[]}"#);
    // what every object shares has no place of its own
    for (bad, code) in [
        (json!({"compiled": p}), "request-invalid"),
        (json!({"compiled": p, "objects": {}}), "request-invalid"),
        (json!({"compiled": p, "objects": [1], "variables": 1}), "request-invalid"),
        (json!({"compiled": "x", "objects": [1]}), "compiled-invalid"),
    ] {
        let r = call("evaluate_many", bad);
        assert_eq!(error(&r).0, code);
        assert_eq!(r.get("results"), None);
    }
}

#[test]
fn evaluate_all_keeps_each_error_in_its_place() {
    let yes = compiled("a == 1");
    let object = json!({"dictionary": {"a": 1}});
    // one as text, one as an object, and two that aren't predicates
    let request = format!(r#"{{"compiled":[{},{},"x",1],"object":{object}}}"#, J::String(yes.clone()), compiled("a == 2"));
    let r = raw("evaluate_all", &request);
    assert_eq!(r["results"][0], call("evaluate", json!({"compiled": yes, "object": object})));
    assert_eq!(r["results"][1]["result"], false);
    assert_eq!(error(&r["results"][2]), ("compiled-invalid", "request"));
    assert_eq!(error(&r["results"][3]), ("request-invalid", "request"));
    for bad in [json!({"object": 1}), json!({"compiled": yes, "object": 1}), json!({"compiled": [yes], "object": {"real": 1}})] {
        assert_eq!(error(&call("evaluate_all", bad)), ("request-invalid", "request"));
    }
}

#[test]
fn with_release_moves_a_predicate() {
    let text = compiled("a == 1");
    for release in ["10.4.11", "99"] {
        let moved = call("with_release", json!({"compiled": text, "release": release}));
        assert_eq!(moved, call("compile", json!({"format": "a == 1", "release": release})));
    }
    assert_eq!(call("with_release", json!({"compiled": text})), call("compile", json!({"format": "a == 1"})));
    assert_before_the_first_release(&call("with_release", json!({"compiled": text, "release": "9"})));
    assert_eq!(error(&call("with_release", json!({"compiled": text, "release": 27}))), ("request-invalid", "request"));
    let forged = text.replace(r#""format":"a == 1""#, r#""format":"a == 2""#);
    assert_eq!(error(&call("with_release", json!({"compiled": forged}))), ("compiled-source-mismatch", "request"));
}

#[test]
fn with_substitution_variables_fills_them_in() {
    let text = compiled("a == $v AND b == $w");
    let r = call("with_substitution_variables", json!({"compiled": text, "variables": {"v": 1}}));
    assert_eq!(r["derived"]["canonical"]["format"], "a == 1 AND b == $w");
    assert_eq!(codes(&r["warnings"]), [""; 0]);
    let old = |format: &str| call("compile", json!({"format": format, "release": "10.4.11"}))["compiled"].as_str().unwrap().to_string();
    let r = call("with_substitution_variables", json!({"compiled": old("a == $v"), "variables": {"v": null}}));
    assert_eq!(codes(&r["warnings"]), ["substitution-unconfirmed"]);
    // a predicate without a source has that warning on this response alone
    let mut sourceless: J = serde_json::from_str(&old("a == $v")).unwrap();
    sourceless["source"] = J::Null;
    let r = call("with_substitution_variables", json!({"compiled": sourceless, "variables": {"v": null}}));
    assert_eq!(codes(&r["warnings"]), ["substitution-unconfirmed"]);
    assert_eq!(codes(&call("decode", json!({"compiled": r["compiled"]}))["warnings"]), [""; 0]);
    let refused = call("with_substitution_variables", json!({"compiled": old("-$v == 1"), "variables": {"v": null}}));
    assert_eq!(error(&refused), ("substitution-changes-answer", "request"));
    for request in [
        format!(r#"{{"compiled":{text},"variables":{{"v":1,"v":2}}}}"#),
        format!(r#"{{"compiled":{text},"variables":{{"v":{{"dictionary":{{"k":1,"k":2}}}}}}}}"#),
        format!(r#"{{"compiled":{text},"variables":[]}}"#),
        format!(r#"{{"compiled":{text},"variables":{{"v":{{"real":1}}}}}}"#),
    ] {
        assert_eq!(error(&raw("with_substitution_variables", &request)), ("request-invalid", "request"), "{request}");
    }
}

#[test]
fn is_equal_compares_as_apple_does() {
    let (one, real, two) = (compiled("a == 1"), compiled("a == 1.0"), compiled("a == 2"));
    assert_eq!(call_json("is_equal", &json!({"a": one, "b": real}).to_string()), r#"{"result":true}"#);
    assert_eq!(call_json("is_equal", &format!(r#"{{"a":{one},"b":{two}}}"#)), r#"{"result":false}"#);
    let nan = call("compile", json!({"format": "a == %@", "arguments": [{"value": {"real": "NaN"}}]}))["compiled"].clone();
    for (other, equal) in [(json!(one), false), (nan.clone(), true)] {
        assert_eq!(call("is_equal", json!({"a": nan, "b": other})), json!({"result": equal}));
    }
    assert_eq!(error(&call("is_equal", json!({"a": one}))), ("request-invalid", "request"));
    assert_eq!(error(&call("is_equal", json!({"a": one, "b": "x"}))), ("compiled-invalid", "request"));
}

#[test]
fn an_unknown_op_is_an_invalid_request() {
    for op in ["", "parse", "Evaluate", &"x".repeat(10_000)] {
        let response = call_json(op, r#"{"format":"a == 1"}"#);
        assert!(response.len() < 200, "{response}");
        assert_eq!(error(&raw(op, "{}")), ("request-invalid", "request"));
    }
}

#[test]
fn an_unreadable_request_is_refused_by_every_op() {
    let ops = [
        "compile",
        "compile_canonical",
        "decode",
        "evaluate",
        "evaluate_many",
        "evaluate_all",
        "with_release",
        "with_substitution_variables",
        "is_equal",
    ];
    let deep = "[".repeat(1_000_000);
    let closed = format!("{}{}", "[".repeat(1_000_000), "]".repeat(1_000_000));
    for op in ops {
        for request in ["", "{", "[]", "1", "{\"a\":1}x", &deep, &closed] {
            assert_eq!(error(&raw(op, request)), ("request-invalid", "request"), "{op}");
        }
        // hostile nesting in each field an op reads, on a small stack
        for field in ["compiled", "a", "object", "objects", "variables", "release", "now", "format", "unknown"] {
            let request = format!(r#"{{"{field}":{closed}}}"#);
            std::thread::scope(|s| {
                let run = || call_json(op, &request);
                std::thread::Builder::new().stack_size(1 << 20).spawn_scoped(s, run).unwrap().join().unwrap();
            });
        }
    }
    let p = compiled("a == 1");
    for request in [
        format!(r#"{{"compiled":{closed}}}"#),
        format!(r#"{{"compiled":{{"nodes":{closed}}}}}"#),
        format!(r#"{{"compiled":{p},"object":{closed}}}"#),
    ] {
        let code = raw("evaluate", &request)["error"]["code"].clone();
        assert!(code == "request-invalid" || code == "compiled-invalid", "{code}");
    }
    let r = raw("evaluate_many", &format!(r#"{{"compiled":{p},"objects":[{closed},null]}}"#));
    assert_eq!(error(&r["results"][0]), ("request-invalid", "request"));
    assert_eq!(r["results"][1]["result"], false);
}

// A value can nest as deeply here as in a request of evaluate_predicate_json: arrays 126 deep as the object, or as one of the objects, and 125 as a variable. Sets and dictionaries take two levels each, so they nest 63 and 62 deep.
#[test]
fn values_nest_as_deeply_as_in_evaluate_json() {
    let p = J::String(compiled("TRUEPREDICATE"));
    let nested = |(open, close): (&str, &str), n: usize| format!("{}{}", open.repeat(n), close.repeat(n));
    let (lists, sets, dictionaries) = (("[", "]"), (r#"{"set":["#, "]}"), (r#"{"dictionary":{"k":"#, "}}"));
    let depths = [(lists, 125, true), (lists, 126, true), (lists, 127, false), (sets, 62, true), (sets, 63, true), (sets, 64, false)];
    for (of, depth, fits) in depths.into_iter().chain([(dictionaries, 62, true), (dictionaries, 63, true), (dictionaries, 64, false)]) {
        // the innermost dictionary has a value
        let nested = |n: usize| {
            if of == dictionaries {
                nested(of, n - 1).replace(r#""k":}"#, r#""k":{"dictionary":{}}}"#)
            } else {
                nested(of, n)
            }
        };
        let object = nested(depth);
        let variables = format!(r#"{{"v":{}}}"#, nested(depth - 1));
        for (field, value) in [("object", &object), ("variables", &variables)] {
            let one_shot = evaluate_predicate_json(&format!(r#"{{"format":"TRUEPREDICATE","{field}":{value}}}"#));
            assert_eq!(one_shot.contains(r#""result":true"#), fits, "{field} {depth}: {one_shot}");
            for (op, request) in [
                ("evaluate", format!(r#"{{"compiled":{p},"{field}":{value}}}"#)),
                ("evaluate_many", format!(r#"{{"compiled":{p},"objects":[null],"{field}":{value}}}"#)),
                ("evaluate_all", format!(r#"{{"compiled":[{p}],"{field}":{value}}}"#)),
            ] {
                if op == "evaluate_many" && field == "object" {
                    continue;
                }
                let response = call_json(op, &request);
                assert_eq!(response.contains(r#""result":true"#), fits, "{op} {field} {depth}: {response}");
            }
        }
        let response = call_json("evaluate_many", &format!(r#"{{"compiled":{p},"objects":[{object}]}}"#));
        assert_eq!(response.contains(r#""result":true"#), fits, "an element {depth}: {response}");
    }
}

// No op returns an encoding that decode would refuse for its length.
#[test]
fn a_result_too_long_is_refused() {
    let value = json!({"value": "s".repeat(6 << 20)});
    let made = call("compile", json!({"format": "a == %@", "arguments": [value], "release": "99"}));
    assert_eq!(error(&made), ("compiled-too-large", "request"));
    assert_eq!(codes(&made["warnings"]), ["release-not-recorded"]);
    // a text within the limit, without what encoding adds to it
    let mut short: J = serde_json::from_str(&compiled("a == 1")).unwrap();
    short["source"] = J::Null;
    short.as_object_mut().unwrap().remove("derived");
    short["nodes"][1] = json!({"literal": "s".repeat(9 << 20)});
    for (op, extra) in [("decode", json!({})), ("with_release", json!({})), ("with_substitution_variables", json!({}))] {
        let mut request = extra;
        request["compiled"] = short.clone();
        assert_eq!(error(&call(op, request)), ("compiled-too-large", "request"), "{op}");
    }
}

#[test]
fn compiling_for_the_default_release_is_the_latest_stable() {
    let p = NSPredicate::predicate_with_format("a == 1", &[], &ReleaseRequest::LatestStable).unwrap();
    assert_eq!(compiled("a == 1"), p.encode());
}

// The deepest predicates go through every call on a 1 MB stack in an optimized build (tools/stack-probe.sh measures how little is enough).
#[cfg(not(debug_assertions))]
#[test]
fn deepest_calls_1_mb() {
    let kb: usize = std::env::var("NSP_STACK_KB").ok().and_then(|s| s.parse().ok()).unwrap_or(1024);
    let run = || {
        for format in [deepest(), deepest_trees()].concat() {
            let p = compiled(&format);
            for (op, request) in [
                ("evaluate", json!({"compiled": p, "object": 1})),
                ("evaluate_many", json!({"compiled": p, "objects": [1]})),
                ("evaluate_all", json!({"compiled": [p], "object": 1})),
                ("decode", json!({"compiled": p})),
                ("with_release", json!({"compiled": p, "release": "10.9"})),
                ("with_substitution_variables", json!({"compiled": p})),
                ("is_equal", json!({"a": p, "b": p})),
            ] {
                call_json(op, &request.to_string());
            }
        }
    };
    std::thread::Builder::new().stack_size(kb << 10).spawn(run).unwrap().join().unwrap();
}
