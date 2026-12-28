//! Compiled predicates that call_json remembers by their id (spec/foundation/wire.md, "Ids").

mod common;

use serde_json::{json, Value as J};
use sha2::{Digest, Sha256};
use std::sync::{Barrier, Mutex, MutexGuard};

use moof::call_json;
use moof::foundation::evaluate_predicate_json;

const NOW: &str = "2026-12-20T00:00:00Z";
const UNKNOWN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

// The bounds that spec/foundation/wire.md states.
const MAX_PREDICATES: usize = 1024;
const MAX_TEXT: usize = 4 << 20;
const MAX_ONE: usize = 1 << 20;

// alone keeps the tests of this file apart: they share the process's one cache, and some of them fill it.
fn alone() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

fn call(op: &str, request: J) -> J {
    serde_json::from_str(&call_json(op, &request.to_string())).unwrap()
}

/// Made is a predicate as compile gives it to a caller.
struct Made {
    encoding: String,
    id: String,
}

fn made(response: &J) -> Made {
    Made {
        encoding: response["compiled"].as_str().unwrap_or_else(|| panic!("{response}")).to_string(),
        id: response["derived"]["id"].as_str().unwrap_or_else(|| panic!("no id in {}", response["derived"])).to_string(),
    }
}

fn compile(format: &str) -> Made {
    made(&call("compile", json!({"format": format})))
}

// literal is a predicate that compares with a string of a length.
fn literal(name: &str, length: usize) -> Made {
    compile(&format!("{name} == '{}'", "s".repeat(length)))
}

// bare is an encoding without its derived member.
fn bare(encoding: &str) -> String {
    format!("{}}}", encoding.split_once(r#","derived":"#).unwrap().0)
}

fn sha(text: &str) -> String {
    Sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect()
}

fn by_id(id: &str) -> J {
    call("evaluate", json!({"compiled": {"id": id}, "object": {"dictionary": {"a": 1}}, "now": NOW}))
}

fn code(response: &J) -> &str {
    response["error"]["code"].as_str().unwrap_or("none")
}

fn is_kept(id: &str) -> bool {
    let response = by_id(id);
    let kept = code(&response) != "compiled-not-cached";
    assert!(!kept || response.get("release").is_some(), "{response}");
    kept
}

// forget fills the cache with other predicates.
fn forget() {
    for i in 0..MAX_PREDICATES {
        compile(&format!("filler == {i}"));
    }
}

#[test]
fn the_id_is_the_hash_of_the_encoding_without_derived() {
    let _alone = alone();
    let p = compile("a == 1");
    assert_eq!(p.id, sha(&bare(&p.encoding)));
    let inside: J = serde_json::from_str(&p.encoding).unwrap();
    assert_eq!(inside["derived"]["id"], p.id);
}

// Every evaluate request of the fixtures, whole, by the predicate's encoding and by its id.
#[test]
fn an_id_answers_as_the_encoding_does() {
    let _alone = alone();
    // a debug build needs the room for the deepest predicates
    std::thread::Builder::new().stack_size(16 << 20).spawn(every_fixture_by_id).unwrap().join().unwrap();
}

fn every_fixture_by_id() {
    let (mut compared, mut refused) = (0, 0);
    for file in ["eval", "recordings", "examples", "releases"] {
        for line in common::read(&format!("spec/foundation/nspredicate/fixtures/{file}.ndjson")).lines() {
            let line: J = serde_json::from_str(line).unwrap();
            let text = line["request"].as_str().unwrap();
            if line["call"] != "evaluate" {
                continue;
            }
            let mut request: J = serde_json::from_str(text).unwrap();
            let response = call_json("compile", text);
            let response: J = serde_json::from_str(&response).unwrap();
            if response.get("error").is_some() {
                refused += 1;
                continue;
            }
            let p = made(&response);
            let whole = evaluate_predicate_json(text);
            request["compiled"] = json!(p.encoding);
            assert_eq!(call_json("evaluate", &request.to_string()), whole, "{}", line["id"]);
            request["compiled"] = json!({"id": p.id});
            assert_eq!(call_json("evaluate", &request.to_string()), whole, "{}", line["id"]);
            compared += 1;
        }
    }
    assert!(compared > 15_000 && refused < 5_000, "{compared} compared, {refused} refused");
}

#[test]
fn every_call_takes_an_id() {
    let _alone = alone();
    let (p, q) = (compile("a == $v"), compile("a == 2"));
    let (id, encoding) = (json!({"id": p.id}), json!(p.encoding));
    for (op, request) in [
        ("decode", json!({})),
        ("with_release", json!({"release": "10.9"})),
        ("with_substitution_variables", json!({"variables": {"v": 1}})),
        ("evaluate", json!({"object": {"dictionary": {"a": 1}}, "variables": {"v": 1}, "now": NOW})),
        ("evaluate_many", json!({"objects": [{"dictionary": {"a": 1}}, 1], "variables": {"v": 1}, "now": NOW})),
    ] {
        let [by_encoding, by_id] = [&encoding, &id].map(|p| {
            let mut request = request.clone();
            request["compiled"] = p.clone();
            call(op, request)
        });
        assert_eq!(by_encoding, by_id, "{op}");
        assert_eq!(code(&by_id), "none", "{op}: {by_id}");
    }
    let r = call(
        "evaluate_all",
        json!({"compiled": [id, {"id": q.id}], "object": {"dictionary": {"a": 2}}, "variables": {"v": 2}, "now": NOW}),
    );
    assert_eq!((&r["results"][0]["result"], &r["results"][1]["result"]), (&json!(true), &json!(true)));
    for (a, b, equal) in [(&id, &encoding, true), (&encoding, &id, true), (&id, &json!({"id": q.id}), false)] {
        assert_eq!(call("is_equal", json!({"a": a, "b": b})), json!({ "result": equal }));
    }
}

// What makes a predicate gives back an id that answers.
#[test]
fn what_a_call_makes_is_kept() {
    let _alone = alone();
    let text = compile("a == $v").encoding;
    forget();
    for (op, request) in [
        ("compile", json!({"format": "a == 1"})),
        ("compile_canonical", json!({"format": "a == 1", "release": "99"})),
        ("decode", json!({ "compiled": text })),
        ("with_release", json!({"compiled": text, "release": "10.9"})),
        ("with_substitution_variables", json!({"compiled": text, "variables": {"v": 1}})),
    ] {
        assert!(is_kept(&made(&call(op, request)).id), "{op}");
    }
}

#[test]
fn an_unknown_id_is_not_cached() {
    let _alone = alone();
    let p = compile("a == 1");
    let unknown = json!({ "id": UNKNOWN });
    for (op, request) in [
        ("decode", json!({ "compiled": unknown })),
        ("with_release", json!({ "compiled": unknown })),
        ("with_substitution_variables", json!({ "compiled": unknown })),
        ("evaluate", json!({ "compiled": unknown })),
        ("evaluate_many", json!({"compiled": unknown, "objects": [1, 2]})),
        ("is_equal", json!({"a": unknown, "b": p.encoding})),
        ("is_equal", json!({"a": {"id": p.id}, "b": unknown})),
    ] {
        let r = call(op, request);
        assert_eq!((code(&r), &r["error"]["phase"]), ("compiled-not-cached", &json!("request")), "{op}");
        assert!(r["error"]["message"].as_str().unwrap().contains(UNKNOWN), "{r}");
        assert_eq!(r.get("warnings"), (op != "is_equal").then_some(&json!([])), "{op}");
        assert_eq!((r.get("results"), r.get("release")), (None, None), "{op}");
    }
    let r = call("evaluate_all", json!({"compiled": [{"id": p.id}, unknown, p.encoding], "object": {"dictionary": {"a": 1}}}));
    let results = r["results"].as_array().unwrap();
    assert_eq!(results.len(), 3);
    assert_eq!((&results[0]["result"], &results[2]["result"]), (&json!(true), &json!(true)));
    assert_eq!(results[1], call("evaluate", json!({ "compiled": unknown })));
}

#[test]
fn remember_keeps_what_was_read() {
    let _alone = alone();
    let (p, q) = (compile("a == 1"), compile("a == 2"));
    let spaced = p.encoding.replacen(r#"{"version":1,"#, r#"{ "version" : 1 , "#, 1);
    let object: J = serde_json::from_str(&p.encoding).unwrap();
    for (op, request) in [
        ("evaluate", json!({ "compiled": p.encoding })),
        ("evaluate", json!({ "compiled": object })),
        // the id is that of what the text says, however it is written
        ("evaluate", json!({ "compiled": spaced })),
        ("evaluate", json!({ "compiled": bare(&p.encoding) })),
        ("evaluate_many", json!({"compiled": p.encoding, "objects": []})),
        ("evaluate_all", json!({"compiled": [p.encoding, q.encoding, {"id": UNKNOWN}]})),
    ] {
        forget();
        assert!(!is_kept(&p.id));
        let mut remembering = request.clone();
        remembering["remember"] = json!(true);
        assert_eq!(call(op, remembering), call(op, request), "{op}");
        assert!(is_kept(&p.id), "{op}");
        assert_eq!(is_kept(&q.id), op == "evaluate_all", "{op}");
    }
    for bad in [json!(1), json!("true"), json!([])] {
        for op in ["evaluate", "evaluate_many", "evaluate_all"] {
            assert_eq!(code(&call(op, json!({"compiled": p.encoding, "remember": bad}))), "request-invalid", "{op} {bad}");
        }
    }
}

#[test]
fn nothing_is_kept_by_default() {
    let _alone = alone();
    let p = compile("a == 1");
    forget();
    for extra in [json!({}), json!({"remember": false}), json!({ "remember": null })] {
        for (op, mut request) in [
            ("evaluate", json!({ "compiled": p.encoding })),
            ("evaluate_many", json!({"compiled": p.encoding, "objects": [1]})),
            ("evaluate_all", json!({ "compiled": [p.encoding] })),
        ] {
            request.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            assert_eq!(code(&call(op, request)), "none");
            assert!(!is_kept(&p.id), "{op}");
        }
    }
    // is_equal has no remember
    call("is_equal", json!({"a": p.encoding, "b": p.encoding, "remember": true}));
    assert!(!is_kept(&p.id));
}

// The release asked for isn't in key, and it decides the creation warnings.
#[test]
fn requested_changes_the_id() {
    let _alone = alone();
    let latest = call("compile", json!({"format": "a == 1"}));
    let later = call("compile", json!({"format": "a == 1", "release": "99"}));
    assert_eq!(latest["derived"]["key"], later["derived"]["key"]);
    let (latest, later) = (made(&latest), made(&later));
    assert_ne!(latest.id, later.id);
    assert_eq!(by_id(&latest.id)["warnings"], json!([]));
    assert_eq!(by_id(&later.id)["warnings"][0]["code"], "release-not-recorded");
}

#[test]
fn a_forged_id_is_not_trusted() {
    let _alone = alone();
    let (one, two) = (compile("a == 1"), compile("a == 2"));
    // two, saying that it is one
    let forged = two.encoding.replace(&two.id, &one.id);
    assert_ne!(forged, two.encoding);
    let remember = |encoding: &str| call("evaluate", json!({"compiled": encoding, "object": {"dictionary": {"a": 1}}, "remember": true, "now": NOW}));
    for known in [true, false] {
        forget();
        if known {
            remember(&one.encoding);
        }
        assert_eq!(remember(&forged)["result"], false);
        assert_eq!(by_id(&two.id)["result"], false);
        if known {
            assert_eq!(by_id(&one.id)["result"], true);
        } else {
            assert!(!is_kept(&one.id));
        }
    }
}

// Evaluating doesn't compare the nodes with the source, so a form where they disagree can be kept. Its id covers both, so it is only ever its own.
#[test]
fn a_mismatched_source_has_its_own_id() {
    let _alone = alone();
    let (one, two) = (compile("a == 1"), compile("a == 2"));
    let forged = one
        .encoding
        .replace(r#""format":"a == 1","arguments":[],"variables""#, r#""format":"a == 2","arguments":[],"variables""#);
    let id = sha(&bare(&forged));
    assert!(id != one.id && id != two.id);
    forget();
    call("evaluate", json!({"compiled": forged, "remember": true}));
    assert!(is_kept(&id) && !is_kept(&one.id) && !is_kept(&two.id));
    // what checks the source of an encoding checks that of an id
    for op in ["decode", "with_release", "with_substitution_variables"] {
        for compiled in [json!(forged), json!({ "id": id })] {
            assert_eq!(code(&call(op, json!({ "compiled": compiled }))), "compiled-source-mismatch", "{op}");
        }
    }
}

// Where nothing records that a substitution wrote a null, its warning is on the substitution's response alone: an id answers as the encoding does.
#[test]
fn an_id_has_only_the_warnings_of_its_encoding() {
    let _alone = alone();
    let mut sourceless: J = serde_json::from_str(&made(&call("compile", json!({"format": "a == $v AND b == 1", "release": "10.4.11"}))).encoding).unwrap();
    sourceless["source"] = J::Null;
    let r = call("with_substitution_variables", json!({"compiled": sourceless, "variables": {"v": null}}));
    assert_eq!(r["warnings"][0]["code"], "substitution-unconfirmed");
    let p = made(&r);
    let evaluate = |compiled: J| call("evaluate", json!({"compiled": compiled, "now": NOW}));
    let by_encoding = evaluate(json!(p.encoding));
    assert_eq!(by_encoding["warnings"], json!([]));
    assert_eq!(evaluate(json!({ "id": p.id })), by_encoding);
}

#[test]
fn the_least_recently_used_goes() {
    let _alone = alone();
    let ids: Vec<String> = (0..MAX_PREDICATES).map(|i| compile(&format!("a == {i}")).id).collect();
    // the first is used again, so the second is the oldest
    assert!(is_kept(&ids[0]));
    compile("one == 'more'");
    assert!(!is_kept(&ids[1]));
    assert!(ids.iter().enumerate().all(|(i, id)| i == 1 || is_kept(id)));
}

#[test]
fn the_text_bound_holds() {
    let _alone = alone();
    let some: Vec<Made> = (0..2 * MAX_TEXT / (MAX_ONE / 4)).map(|i| literal(&format!("k{i}"), MAX_ONE / 10)).collect();
    let length = bare(&some.last().unwrap().encoding).len();
    let kept: Vec<bool> = some.iter().map(|p| is_kept(&p.id)).collect();
    let count = kept.iter().filter(|k| **k).count();
    assert!(count * length <= MAX_TEXT && (count + 2) * length > MAX_TEXT, "{count} of {length} bytes");
    assert!(kept[some.len() - count..].iter().all(|k| *k), "the latest are kept");
}

#[test]
fn a_large_one_is_not_kept() {
    let _alone = alone();
    let small = compile("a == 1");
    let under = literal("a", MAX_ONE / 2 - 200);
    assert!(bare(&under.encoding).len() <= MAX_ONE && is_kept(&under.id));
    let over = literal("a", MAX_ONE / 2);
    assert!(bare(&over.encoding).len() > MAX_ONE && !is_kept(&over.id));
    let r = call("evaluate", json!({"compiled": over.encoding, "object": {"dictionary": {"a": 1}}, "remember": true}));
    assert_eq!(r["result"], false);
    assert!(!is_kept(&over.id) && is_kept(&small.id));
}

#[test]
fn malformed_ids() {
    let _alone = alone();
    let p = compile("a == 1");
    for bad in [
        json!({"id": 1}),
        json!({ "id": null }),
        json!({"id": ""}),
        json!({"id": [p.id]}),
        json!({"id": {"id": p.id}}),
        json!({"id": p.id[1..]}),
        json!({"id": format!("{}0", p.id)}),
        json!({"id": p.id.to_uppercase()}),
        json!({"id": format!("{}é", &p.id[2..])}),
        json!({"id": format!(" {}", &p.id[1..])}),
        json!({"id": p.id, "version": 1}),
        json!({"a": 1, "id": p.id}),
    ] {
        for (op, request) in [
            ("evaluate", json!({ "compiled": bad })),
            ("evaluate_many", json!({"compiled": bad, "objects": [1]})),
            ("decode", json!({ "compiled": bad })),
            ("is_equal", json!({"a": p.encoding, "b": bad})),
        ] {
            let r = call(op, request);
            assert_eq!((code(&r), &r["error"]["phase"]), ("request-invalid", &json!("request")), "{op} {bad}: {r}");
        }
        let r = call("evaluate_all", json!({"compiled": [p.encoding, bad], "object": {"dictionary": {"a": 1}}}));
        assert_eq!((&r["results"][0]["result"], code(&r["results"][1])), (&json!(true), "request-invalid"), "{bad}");
    }
    for twice in [format!(r#"{{"id":"{0}","id":"{0}"}}"#, p.id), format!(r#"{{"id":{}}}"#, "[".repeat(500) + &"]".repeat(500))] {
        let r: J = serde_json::from_str(&call_json("evaluate", &format!(r#"{{"compiled":{twice}}}"#))).unwrap();
        assert_eq!(code(&r), "request-invalid");
    }
    // a newer encoding is one, whatever its members
    assert_eq!(code(&call("evaluate", json!({"compiled": {"version": 2, "id": p.id}}))), "compiled-too-new");
}

// Threads that compile, evaluate by id and send the encoding again where the id is forgotten get the answers a lone caller does. There are more predicates than are kept, so some are forgotten all along.
#[test]
fn threads_share_it() {
    let _alone = alone();
    let missed = std::sync::atomic::AtomicUsize::new(0);
    const THREADS: usize = 8;
    // no thread evaluates until all have compiled, so that the first of them are forgotten whatever the threads' timing
    let compiled = Barrier::new(THREADS);
    let run = |thread: usize| {
        let mine: Vec<(Made, String)> = (0..300)
            .map(|i| {
                // half of them are every thread's
                let format = if i % 2 == 0 { format!("a == {i}") } else { format!("a == {i} OR b == {thread}") };
                let whole = evaluate_predicate_json(&json!({"format": format, "object": {"dictionary": {"a": i}}, "now": NOW}).to_string());
                (compile(&format), whole)
            })
            .collect();
        compiled.wait();
        for _ in 0..5 {
            for (i, (p, whole)) in mine.iter().enumerate() {
                let object = json!({"dictionary": {"a": i}});
                let mut response = call_json("evaluate", &json!({"compiled": {"id": p.id}, "object": object, "now": NOW}).to_string());
                if response.contains("compiled-not-cached") {
                    missed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let again = json!({"compiled": p.encoding, "object": object, "now": NOW, "remember": true});
                    response = call_json("evaluate", &again.to_string());
                }
                assert_eq!(&response, whole);
            }
        }
    };
    std::thread::scope(|s| {
        for thread in 0..THREADS {
            let run = &run;
            s.spawn(move || run(thread));
        }
    });
    assert!(missed.into_inner() > 0);
}
