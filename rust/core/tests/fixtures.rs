//! spec/foundation/nspredicate/fixtures/*.ndjson: each line's request, through the JSON entry point, gives exactly its response.

mod common;

use moof::call_json;
use moof::foundation::{evaluate_predicate_json, parse_predicate_json, releases_json};

const FILES: [(&str, usize); 7] = [
    ("parse", 100),
    ("eval", 400),
    ("recordings", 10000),
    ("examples", 1500),
    ("releases", 5),
    ("compiled", 1000),
    ("view", 1000),
];

// a debug build needs the room the other tests give the deepest inputs
#[test]
fn fixtures_match() {
    std::thread::Builder::new().stack_size(16 << 20).spawn(fixtures_match_inner).unwrap().join().unwrap();
}

fn fixtures_match_inner() {
    for (name, at_least) in FILES {
        let text = common::read(&format!("spec/foundation/nspredicate/fixtures/{name}.ndjson"));
        let mut ids = std::collections::HashSet::new();
        let mut bad = Vec::new();
        for line in text.lines() {
            let j: serde_json::Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{name}: {e}"));
            let id = j["id"].as_str().expect("id").to_string();
            assert!(ids.insert(id.clone()), "{name}: duplicate id {id}");
            let request = j["request"].as_str().expect("request is a string");
            let got = match j["call"].as_str().expect("call") {
                "parse" => parse_predicate_json(request),
                "evaluate" => evaluate_predicate_json(request),
                "releases" => releases_json(),
                // the request of this call names the op, and holds its request as text
                "call" => {
                    let call: serde_json::Value = serde_json::from_str(request).unwrap_or_else(|e| panic!("{id}: {e}"));
                    call_json(call["op"].as_str().expect("op"), call["request"].as_str().expect("the op's request"))
                }
                other => panic!("{id}: unknown call {other}"),
            };
            if got != j["response"].as_str().expect("response is a string") {
                bad.push(id);
            }
        }
        assert!(ids.len() >= at_least, "{name}: only {} cases", ids.len());
        assert!(bad.is_empty(), "{name}: {} fixtures differ, first {:?}", bad.len(), &bad[..bad.len().min(5)]);
    }
}
