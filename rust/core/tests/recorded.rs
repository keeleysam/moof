//! Every question of spec/foundation/nspredicate/apple-recordings/, answered as each release that was asked it. What the library answers otherwise is in spec/foundation/nspredicate/recorded-differences.yml, with the reason.

use moof::call_json;
use moof::foundation::{CompiledExpression, NSPredicate, ReleaseRequest, Value};

use serde_json::{json, Value as J};
use serde_yaml::Value as Y;
use std::collections::BTreeMap;

mod common;
#[path = "common/nested.rs"]
#[allow(dead_code)]
mod nested;

use common::{answers as answers_of, constant, has_other_values, input_of, json_of, place_of, recorded, recordings, Recording};

const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../spec/foundation/nspredicate/");

struct Question {
    id: String,
    request: J,
    // what each release answered: true, false, value, raises, parse, refused (one of its constructors doesn't make it, or isn't there), or crash; nothing where it wasn't asked
    answers: Vec<&'static str>,
    // the values of an expression, each with the releases that have it
    values: Vec<(J, Vec<usize>)>,
    // the releases without a constructor for something that their own parser makes. Here that is made on every release.
    only_parsed: Vec<usize>,
}

// What 10.4 has no constructor for, though its parser makes it.
const ONLY_PARSED: [&str; 2] = ["expressionForAggregate:", "expressionForSubquery:usingIteratorVariable:predicate:"];

// read gives the releases, the questions, and how many more there are with a value that a request can't have.
fn read() -> (Vec<Recording>, Vec<Question>, usize) {
    let releases = recordings();
    let questions = recorded().map(|line| {
        let q = json_of(&line);
        let request = q["request"].clone();
        let expression = request["expression"].is_string();
        let mut answers = vec![""; releases.len()];
        let (mut values, mut only_parsed) = (Vec::new(), Vec::new());
        // a release before 10.6 can be missing the constructor of an expression, and still have a value for it
        for kind in ["missing", "result", "value", "raises", "parse", "refused", "crash"].into_iter().skip(usize::from(expression)) {
            for (of, at) in answers_of(&q, kind, &releases) {
                let answer = match (kind, &of) {
                    ("result", J::Bool(true)) => "true",
                    ("result", J::Bool(false)) => "false",
                    ("result", other) => panic!("a result that is {other}"),
                    ("missing", _) => "refused",
                    _ => kind,
                };
                if kind == "missing" && ONLY_PARSED.contains(&of.as_str().unwrap()) {
                    only_parsed.extend(&at);
                }
                at.iter().for_each(|&at| answers[at] = answer);
                if kind == "value" {
                    values.push((of, at));
                }
            }
        }
        Question {
            id: q["id"].as_str().unwrap().to_string(),
            request,
            answers,
            values,
            only_parsed,
        }
    });
    let (left_out, questions): (Vec<_>, Vec<_>) = questions.partition(|q| has_other_values(&q.request));
    (releases, questions, left_out.len())
}

// errors that say the library doesn't do something, which aren't an answer of NSPredicate's
const UNSUPPORTED: [&str; 8] = [
    "cast-not-evaluated",
    "function-call-method-refused",
    "function-not-evaluated",
    "function-not-run",
    "nesting-too-deep",
    "options-not-modelled",
    "value-is-symbol",
    "view-not-modelled",
];

// assigned is what expression_value would answer for an expression with an assignment, of which a view has only the text.
fn assigned(mut request: J, release: &str) -> J {
    request["format"] = request["expression"].take();
    let given = input_of(&request).unwrap();
    let now = request["now"].is_string().then(|| match Value::from_wire(&json!({"date": request["now"]})) {
        Ok(Value::Date(now)) => now,
        other => panic!("{other:?}"),
    });
    let e = CompiledExpression::compile(&given.format, &given.arguments, &ReleaseRequest::Named(release.to_string())).unwrap();
    match e.value(&given.object, &given.variables, now) {
        Ok(value) => json!({"value": value.to_wire()}),
        Err(e) => json!({"error": {"phase": "evaluate", "code": e.code}}),
    }
}

// ours is what the library answers as a release, in the same words, or unsupported, or another value.
fn ours(q: &Question, at: usize, release: &str) -> &'static str {
    let mut request = q.request.clone();
    request["release"] = json!(release);
    let call = |op: &str, request: &J| json_of(&call_json(op, &request.to_string()));
    let response = if request["view"].is_object() {
        let made = call("compile_view", &json!({"view": nested::by_selectors(request["view"].clone()), "release": release}));
        if made["compiled"].is_null() {
            return match made["error"]["code"].as_str().unwrap() {
                code if UNSUPPORTED.contains(&code) => "unsupported",
                _ => "refused",
            };
        }
        let mut asked = json!({"compiled": made["compiled"], "object": request["object"], "now": request["now"]});
        if request["variables"].is_object() {
            asked["variables"] = request["variables"].clone();
        }
        call("evaluate", &asked)
    } else if request["expression"].is_string() {
        let mut asked = json!({"format": request["expression"], "release": release});
        if request["arguments"].is_array() {
            asked["arguments"] = request["arguments"].clone();
        }
        let made = call("expression", &asked);
        if made["view"].is_null() {
            made
        } else {
            asked = json!({"view": made["view"], "object": request["object"], "now": request["now"], "release": release});
            if request["variables"].is_object() {
                asked["variables"] = request["variables"].clone();
            }
            let value = call("expression_value", &asked);
            if value["error"]["code"] == "view-not-modelled" && made["view"].to_string().contains("NSVariableAssignmentExpression") {
                assigned(request.clone(), release)
            } else {
                value
            }
        }
    } else {
        json_of(&moof::foundation::evaluate_predicate_json(&request.to_string()))
    };
    let error = &response["error"];
    if let Some(result) = response["result"].as_bool() {
        return if result { "true" } else { "false" };
    }
    if let Some(value) = response.get("value") {
        let value = Value::from_wire(value).unwrap();
        let same = q.values.iter().any(|(of, places)| places.contains(&at) && constant(of, &value));
        return if same || q.answers[at] != "value" { "value" } else { "another value" };
    }
    match (error["phase"].as_str().unwrap(), error["code"].as_str().unwrap()) {
        (_, code) if UNSUPPORTED.contains(&code) => "unsupported",
        ("request", _) => "unsupported",
        ("parse", _) | ("evaluate", "release-doesnt-parse") => "parse",
        ("evaluate", "release-crashes") => "crash",
        ("evaluate", code) if code != "internal-error" => "raises",
        (phase, code) => panic!("{code} ({phase}) for {request}"),
    }
}

#[test]
fn every_release_answers_as_recorded() {
    let (releases, questions, left_out) = read();
    assert_eq!(
        (releases.len(), questions.len(), left_out),
        (18, 44_338, 634),
        "releases, questions, and the ones that only record Apple"
    );
    let differences: Y = serde_yaml::from_str(&std::fs::read_to_string(format!("{SPEC}recorded-differences.yml")).unwrap()).unwrap();
    // the answers here that differ, by question and release
    let mut listed: BTreeMap<(&str, usize), &str> = BTreeMap::new();
    let asked: BTreeMap<&str, &Question> = questions.iter().map(|q| (q.id.as_str(), q)).collect();
    for difference in differences["differences"].as_sequence().unwrap() {
        let at = |name: &str| place_of(&releases, name);
        let (first, last) = (difference["from"].as_str().map_or(0, at), difference["to"].as_str().map_or(releases.len() - 1, at));
        let here = difference["here"].as_str().unwrap();
        for id in difference["questions"].as_sequence().unwrap() {
            let id = id.as_str().unwrap();
            let q = asked.get(id).unwrap_or_else(|| panic!("no question {id}"));
            for at in (first..=last).filter(|&at| !q.answers[at].is_empty()) {
                assert!(listed.insert((id, at), here).is_none(), "{id} is listed twice for {}", releases[at].name);
            }
        }
    }

    let mut found: Vec<(&Question, usize, &str)> = std::thread::scope(|s| {
        let (questions, releases) = (&questions, &releases);
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        let one = move |worker: usize| {
            let of = questions.iter().skip(worker).step_by(workers);
            let each = of.flat_map(|q| (0..releases.len()).filter(|&at| !q.answers[at].is_empty()).map(move |at| (q, at, ours(q, at, &releases[at].release))));
            each.filter(|&(q, at, ours)| ours != q.answers[at]).collect::<Vec<_>>()
        };
        // a nested predicate takes more than a thread's usual stack in an unoptimized build
        let threads: Vec<_> = (0..workers)
            .map(|worker| std::thread::Builder::new().stack_size(16 << 20).spawn_scoped(s, move || one(worker)).unwrap())
            .collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });

    // what 10.4 has no constructor for isn't a difference, as its parser makes it, and there is no answer to compare with
    let differ = found.len();
    found.retain(|(q, at, _)| !(q.only_parsed.contains(at) && q.answers[*at] == "refused"));
    assert_eq!(differ - found.len(), 363, "answers that aren't compared, as 10.4 can't make the parts");
    // a value here is nil for both, and what else a NSNull does is in the results of predicates
    let nulls = |q: &Question| q.values.iter().filter(|(of, _)| of["family"] == "null").map(|(_, places)| places.len()).sum::<usize>();
    let nulls: Vec<_> = questions.iter().map(nulls).filter(|&n| n > 0).collect();
    assert_eq!((nulls.len(), nulls.iter().sum()), (97, 1467), "expressions with the value NSNull, and their answers");

    let mut new = Vec::new();
    for (q, at, ours) in found {
        if listed.remove(&(q.id.as_str(), at)) != Some(ours) {
            new.push(format!("{} on {}: {} there, {ours} here: {}", q.id, releases[at].name, q.answers[at], q.request));
        }
    }
    let of = new.len();
    if let Ok(path) = std::env::var("NSP_NEW_DIFFERENCES") {
        std::fs::write(path, new.join("\n")).unwrap();
    }
    new.truncate(20);
    assert!(new.is_empty(), "{of} answers differ, and aren't listed so:\n{}", new.join("\n"));
    let gone: Vec<_> = listed.keys().map(|(id, at)| format!("{id} on {}", releases[*at].name)).collect();
    assert!(gone.is_empty(), "listed, but no longer different: {gone:?}");
}

#[test]
fn predicates_are_equal_as_recorded() {
    let releases = recordings();
    let (mut asked, mut unread, mut left_out, mut differ) = (0, 0, 0, Vec::new());
    for q in recorded().map(|line| json_of(&line)).filter(|q| q["equal"].is_object()) {
        let request = &q["request"];
        if has_other_values(request) {
            left_out += 1;
            continue;
        }
        // the two, each as a format or as a view
        let other = [&request["other_format"], &q["equal_to"]].into_iter().find(|f| f.is_string());
        let pair = [&request["format"], &request["view"]]
            .into_iter()
            .find(|p| !p.is_null())
            .zip(other.or(Some(&request["other"])))
            .unwrap();
        for (theirs, places) in answers_of(&q, "equal", &releases) {
            for at in places {
                let release = releases[at].release.as_str();
                let one = |p: &J| {
                    let made = if p.is_string() {
                        call_json("compile", &json!({"format": p, "release": release}).to_string())
                    } else {
                        call_json("compile_view", &json!({"view": nested::by_selectors(p.clone()), "release": release}).to_string())
                    };
                    NSPredicate::decode(json_of(&made)["compiled"].as_str()?).ok()
                };
                // what this library doesn't make is in recorded-differences.yml
                let (Some(one), Some(other)) = (one(pair.0), one(pair.1)) else {
                    unread += 1;
                    continue;
                };
                let ours = json!([one.is_equal(&other), other.is_equal(&one)]);
                // 10.6 has these as not equal, and others with the same constants as equal: it depends on how a list and a dictionary were made
                let id = q["id"].as_str().unwrap();
                let is_known = release.starts_with("10.6") && ["3", "4", "5", "17", "18", "19"].iter().any(|n| id.strip_prefix("probe:equal-number:held:") == Some(n));
                if ours != theirs && !is_known {
                    differ.push(format!("{} on {release}: {} there, {ours} here: {} and {}", q["id"], theirs, pair.0, pair.1));
                }
                asked += 1;
            }
        }
    }
    assert!(differ.is_empty(), "{} differ:\n{}", differ.len(), differ.join("\n"));
    assert_eq!(
        (asked, unread, left_out),
        (43_297, 0, 75),
        "answers, the ones with a predicate that isn't made here, and questions with a value that a request can't have"
    );
}
