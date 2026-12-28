//! Predicates made from their parts: the cases of spec/foundation/nspredicate/built.yml, what moving them to another release checks, and that random and damaged views never do worse than fail.

use std::time::{Duration, Instant};

use serde_json::{json, Value as J};

use moof::call_json;
use moof::foundation::view::{NSCompoundPredicate, NSCompoundPredicateType, NSPredicate as View};
use moof::foundation::{NSPredicate, ReleaseRequest, Value};

mod common;
#[path = "common/nested.rs"]
mod nested;

use common::{str_of, yaml};

fn call(op: &str, request: &J) -> J {
    serde_json::from_str(&call_json(op, &request.to_string())).unwrap()
}

fn named(release: &str) -> ReleaseRequest {
    if release.is_empty() {
        ReleaseRequest::LatestStable
    } else {
        ReleaseRequest::Named(release.to_string())
    }
}

fn codes(warnings: &J) -> Vec<&str> {
    warnings.as_array().unwrap().iter().map(|w| w["code"].as_str().unwrap()).collect()
}

fn made(response: &J) -> NSPredicate {
    NSPredicate::decode(response["compiled"].as_str().unwrap_or_else(|| panic!("{response}"))).unwrap()
}

#[test]
fn every_case() {
    for c in yaml("spec/foundation/nspredicate/built.yml")["cases"].as_sequence().unwrap() {
        let id = str_of(c, "id");
        let json = |k: &str| c.get(k).map_or(J::Null, |v| serde_json::to_value(v).unwrap());
        let release = str_of(c, "release");
        let mut request = json!({"view": nested::flat(&json("view"))});
        if !release.is_empty() {
            request["release"] = json!(release);
        }
        let answer = call("compile_view", &request);
        let want = json("error");
        if answer.get("compiled").is_none() {
            assert_eq!(answer["error"]["code"], want, "{id}");
            continue;
        }
        let p = made(&answer);
        assert_eq!(p.source(), None);
        // the view is what it was made of, but for options that are dropped
        let mut view = request["view"].clone();
        for node in view["nodes"].as_array_mut().unwrap() {
            if node["comparison"].is_object() && c.get("keeps").is_some() {
                node["comparison"]["options"] = json("keeps");
            }
        }
        assert_eq!(call("view", &json!({"compiled": answer["compiled"]}))["view"], view, "{id}");

        let variables = if c.get("variables").is_some() { json("variables") } else { json!({}) };
        let evaluated = call("evaluate", &json!({"compiled": answer["compiled"], "object": json("object"), "variables": variables}));
        assert_eq!((&evaluated["result"], &evaluated["error"]["code"]), (&json("result"), &want), "{id}");
        let warnings = if c.get("warnings").is_some() { json("warnings") } else { json!([]) };
        assert_eq!(json!(codes(&answer["warnings"])), warnings, "{id}");
        assert_eq!(evaluated["warnings"], answer["warnings"], "{id}");
        // reading it gives the same warnings
        assert_eq!(p.warnings().iter().map(|w| w.code).collect::<Vec<_>>(), codes(&answer["warnings"]), "{id}");

        let canonical = p.canonical_format();
        let written = &answer["derived"]["canonical"];
        if c.get("canonical").is_some() {
            assert_eq!(written["format"], json("canonical"), "{id}");
            assert_eq!(written["arguments"], if c.get("arguments").is_some() { json("arguments") } else { json!([]) }, "{id}");
        }
        let again = NSPredicate::from_canonical(&canonical.format, &canonical.arguments, &named(&release)).unwrap();
        let approximate = p.canonical_format().warnings;
        assert_eq!(again.same_tree(&p), approximate.is_empty(), "{id}: {}", canonical.format);
        if json("approximate") == true {
            assert_eq!((approximate[0].code, codes(&written["warnings"])), ("canonical-approximate", vec!["canonical-approximate"]), "{id}");
        } else {
            assert_eq!(written.get("warnings"), None, "{id}");
        }
        for (field, equal) in [("equal_to", true), ("isnt_equal_to", false)] {
            if c.get(field).is_some() {
                let other = NSPredicate::predicate_with_format(&str_of(c, field), &[], &named(&release)).unwrap();
                assert_eq!(p.is_equal(&other), equal, "{id}: {field}");
            }
        }
    }
}

// A predicate without a source is checked again for the release it goes to.
#[test]
fn moving_checks_the_constructors_again() {
    let comparison = |operator: u64| json!({"comparison": {"left_expression": {"key_path": {"key_path": "a"}}, "right_expression": {"constant_value": {"constant_value": "b"}}, "predicate_operator_type": operator}});
    let of = |view: J| made(&call("compile_view", &json!({"view": nested::flat(&view)})));
    let code = |p: &NSPredicate, release: &str| p.with_release(&named(release)).map_or_else(|e| e.code, |p| p.warnings().first().map_or("", |w| w.code));
    let contains = of(comparison(99));
    assert_eq!([code(&contains, "10.5.8"), code(&contains, "10.4.11")], ["", "constructor-unavailable"]);
    let empty = of(json!({"compound": {"compound_predicate_type": 2, "subpredicates": []}}));
    assert_eq!([code(&empty, "27.0.1"), code(&empty, "12.7.6"), code(&empty, "10.4.11")], ["", "", "constructor-unavailable"]);
    // one in a stored predicate is checked too
    let mut stored: J = serde_json::from_str(&contains.with_release(&named("10.5.8")).unwrap().encode()).unwrap();
    stored["release"] = json!("10.4.11-8S2167");
    stored["requested"] = J::Null;
    assert_eq!(NSPredicate::decode(&stored.to_string()).unwrap_err().code, "constructor-unavailable");
    // a format for 10.4 can have CONTAINS, which 10.4 reads as IN
    let format = NSPredicate::predicate_with_format("a CONTAINS 'b' AND a BETWEEN {1, 2}", &[], &named("10.4.11")).unwrap();
    assert!(NSPredicate::from_view(&format.view(), &named("10.4.11")).is_ok());
}

// A NOT of several answers for the first one alone, and keeps the others.
#[test]
fn a_not_of_several() {
    let part = |format: &str| NSPredicate::predicate_with_format(format, &[], &named("")).unwrap().view();
    let not = |parts: &[&str]| {
        View::Compound(NSCompoundPredicate {
            compound_predicate_type: NSCompoundPredicateType::Not,
            subpredicates: parts.iter().map(|p| part(p)).collect(),
        })
    };
    let of = |view: &View| NSPredicate::from_view(view, &named("")).unwrap();
    let p = of(&not(&["a == 1", "b == $x"]));
    assert_eq!(p.predicate_format(), "a == 1 NOT b == $x");
    assert_eq!(p.predicate_format_warnings(), []);
    let [warning] = p.warnings() else { panic!("{:?}", p.warnings()) };
    assert_eq!(
        (warning.code, warning.message.as_str()),
        (
            "not-ignores-predicates",
            "a NOT looks only at its first predicate, as on a Mac, and this one has 2. Put them in an AND or OR if all of them should count"
        )
    );
    let object = Value::from_wire(&json!({"dictionary": {"a": 1, "b": 1}})).unwrap();
    let detailed = p.evaluate_detailed(&object, &Default::default(), None);
    assert_eq!((detailed.outcome, detailed.warnings.as_slice()), (Ok(false), p.warnings()));

    let one = of(&not(&["a == 1"]));
    assert!(one.warnings().is_empty() && !p.is_equal(&one) && !p.same_tree(&one));
    assert!(p.is_equal(&of(&not(&["a == 1", "b == $x"]))) && !p.is_equal(&of(&not(&["a == 1", "b == $y"]))));
    // no format has the others
    let canonical = p.canonical_format();
    assert_eq!((canonical.format.as_str(), canonical.warnings[0].code), ("NOT a == 1", "canonical-approximate"));

    // a variable in one of the others is filled in too
    let filled = p.predicate_with_substitution_variables(&[("x".to_string(), Value::Int(1))].into()).unwrap();
    assert_eq!((filled.predicate_format().as_str(), filled.warnings()), ("a == 1 NOT b == 1", p.warnings()));

    // stored, and moved to another release
    let stored = NSPredicate::decode(&p.encode()).unwrap();
    assert!(stored.same_tree(&p) && stored.view() == p.view() && stored.warnings() == p.warnings());
    let old = p.with_release(&named("10.4.11")).unwrap();
    assert_eq!((old.predicate_format().as_str(), old.warnings()), ("a == 1 NOT b == $x", p.warnings()));

    // one warning for each number of predicates, wherever the NOT is
    let nested = View::Compound(NSCompoundPredicate {
        compound_predicate_type: NSCompoundPredicateType::Or,
        subpredicates: vec![not(&["a == 1", "b == 1"]), not(&["b == 1", "a == 1"]), not(&["a == 1", "a == 2", "a == 3"])],
    });
    let counts: Vec<String> = of(&nested).warnings().iter().map(|w| w.args[0].1.clone()).collect();
    assert_eq!(counts, ["2", "3"]);

    let none = NSPredicate::from_view(&not(&[]), &named("")).unwrap_err();
    assert_eq!((none.code, none.message.as_str()), ("not-without-predicate", "a NOT needs a predicate, and this one has none"));
}

// What a %K has is only keys, on every release: a SELF or a # in it is part of one.
#[test]
fn an_argument_is_only_keys() {
    for (path, object) in [
        ("self", json!({"dictionary": {"self": 1}})),
        ("SELF.a", json!({"dictionary": {"SELF": {"dictionary": {"a": 1}}, "a": 2}})),
        ("a.self", json!({"dictionary": {"a": {"dictionary": {"self": 1}}}})),
        ("#a", json!({"dictionary": {"#a": 1, "a": 2}})),
        ("a.#self", json!({"dictionary": {"a": {"dictionary": {"#self": 1, "self": 2}}}})),
        ("##self.##self", json!({"dictionary": {"##self": {"dictionary": {"##self": 1}}}})),
    ] {
        for (format, argument) in [("%K == 1", path.to_string()), ("$object.%K == 1", path.to_string())] {
            let compiled = call("compile", &json!({"format": format, "arguments": [{"keypath": argument}]}));
            let p = made(&compiled);
            let result = call("evaluate", &json!({"compiled": compiled["compiled"], "object": object, "variables": {"object": object}}));
            assert_eq!(result["result"], true, "{format} with {path}: {result}");
            let canonical = p.canonical_format();
            assert!(
                NSPredicate::from_canonical(&canonical.format, &canonical.arguments, &named("")).unwrap().same_tree(&p),
                "{path}: {canonical:?}"
            );
        }
    }
    let evaluated = |format: &str| {
        let p = NSPredicate::predicate_with_format(format, &[], &named("")).unwrap();
        let object = Value::from_wire(&json!({"dictionary": {"a": {"dictionary": {"self": 1, "SELF": 2}}}})).unwrap();
        p.evaluate_with_object(&object, &Default::default()).unwrap()
    };
    assert_eq!([evaluated("a.#self == 1"), evaluated("a.#SELF == 2")], [true, true]);
}

/*
Views with changed bytes. Each is refused with a code or makes a predicate that can be written, read, evaluated and written as a format. It runs for a second, or for as many as BUILT_FUZZ_SECONDS says.
*/
#[test]
fn damaged_views() {
    let until = fuzz_until();
    let mut views: Vec<String> = yaml("spec/foundation/nspredicate/built.yml")["cases"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(|c| nested::flat(&serde_json::to_value(&c["view"]).unwrap()).to_string())
        .collect();
    for format in [
        "ANY a.b[FIRST].c IN[cd] {1, $x, 'é'} OR NOT SUBQUERY(l, $y, $y.k BETWEEN {0, 2}).@count == 1.5",
        "FUNCTION(a, 'uppercaseString') MATCHES CAST(b, 'NSString') AND -c + 2 ** now() > {}",
    ] {
        let compiled = call("compile", &json!({ "format": format }));
        views.push(call("view", &json!({"compiled": compiled["compiled"]}))["view"].to_string());
    }
    let mut below = random();
    let (mut asked, mut good) = (0, 0);
    while Instant::now() < until {
        let Some(view) = damaged(&views, &mut below) else { continue };
        let release = ["27.3", "10.4.11", "10.5.8", "12.7.6"][below(4)];
        let answer: J = serde_json::from_str(&call_json("compile_view", &format!(r#"{{"view":{view},"release":"{release}"}}"#))).unwrap();
        asked += 1;
        let code = answer["error"]["code"].as_str().unwrap_or_default();
        assert_ne!(code, "internal-error", "{view}");
        if answer.get("compiled").is_some() {
            good += 1;
            let p = made(&answer);
            let canonical = p.canonical_format();
            let again = NSPredicate::from_canonical(&canonical.format, &canonical.arguments, &named(release));
            assert!(again.is_ok_and(|q| q.same_tree(&p) || !canonical.warnings.is_empty()), "{view} on {release}: {canonical:?}");
            _ = p.evaluate_detailed(&Value::Null, &Default::default(), None);
            assert!(NSPredicate::from_view(&p.view(), &named(release)).is_ok_and(|q| q.same_tree(&p)), "{view} on {release}");
        }
    }
    println!("{asked} views, {good} of them good");
    assert!(good * 50 > asked, "{good} of {asked}");
}

/*
Views of expressions with changed bytes. Each is refused with a code or makes an expression, which has a value or an error.
*/
#[test]
fn damaged_expressions() {
    let until = fuzz_until();
    let object = json!({"dictionary": {"a": {"dictionary": {"b": "text"}}, "l": [1, {"real": "2.5"}, "3", {"dictionary": {"k": true}}], "c": 7}});
    let views: Vec<String> = [
        "a.b",
        "-c + 2 ** 3 / l.@count",
        "{a, 'b', $x, {1.5, nil}}[c]",
        "SUBQUERY(l, $y, $y BETWEEN {0, 2} OR NOT $y.k == $x).@count",
        "FUNCTION(a.b, 'uppercaseString')",
        "CAST(c, 'NSString')",
        "sum:(l) + max:({1, 2}) + now()",
        "l[FIRST].k",
    ]
    .iter()
    .map(|format| call("expression", &json!({ "format": format }))["view"].to_string())
    .collect();
    let mut below = random();
    let (mut asked, mut good) = (0, 0);
    while Instant::now() < until {
        let Some(view) = damaged(&views, &mut below) else { continue };
        let release = ["27.3", "10.4.11", "10.5.8", "12.7.6"][below(4)];
        let text = call_json("expression_value", &format!(r#"{{"view":{view},"release":"{release}","object":{object},"variables":{{"x":1}}}}"#));
        let answer: J = serde_json::from_str(&text).unwrap();
        asked += 1;
        assert_ne!(answer["error"]["code"], "internal-error", "{view}");
        if answer.get("value").is_some() {
            good += 1;
            assert!(Value::from_wire(&answer["value"]).is_ok(), "{view} on {release}: {text}");
        }
    }
    println!("{asked} views, {good} with a value");
    assert!(good * 250 > asked, "{good} of {asked}");
}

fn fuzz_until() -> Instant {
    let seconds = std::env::var("BUILT_FUZZ_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    Instant::now() + Duration::from_secs(seconds)
}

// random gives numbers below the one it is asked with, the same ones in every run.
fn random() -> impl FnMut(usize) -> usize {
    let mut state = 1u64;
    move |n| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % n
    }
}

// damaged is one of the views with one or two changes, or None where it isn't UTF-8 any more.
fn damaged(views: &[String], below: &mut impl FnMut(usize) -> usize) -> Option<String> {
    // what a change puts in, so that many of them leave JSON
    const PIECES: [&str; 26] = [
        "0",
        "1",
        "2",
        "3",
        "7",
        "14",
        "99",
        "100",
        "null",
        "[]",
        "[0]",
        "[0,1]",
        "\"\"",
        "\"self\"",
        "\"#\"",
        "\"a.b\"",
        "\"valueForKeyPath:\"",
        "\"objectFrom:withIndex:\"",
        "\"\\ud800\"",
        "true",
        "-1",
        "{\"real\":\"nan\"}",
        "18446744073709551616",
        "{",
        "}",
        ",",
    ];
    let mut view = views[below(views.len())].clone().into_bytes();
    for _ in 0..1 + below(2) {
        let at = below(view.len());
        match below(4) {
            0 => view[at] = b' ' + below(95) as u8,
            1 => drop(view.remove(at)),
            // a value from one place in another
            _ => {
                let starts: Vec<usize> = (0..view.len()).filter(|&i| view[i] == b':').collect();
                let from = starts[below(starts.len())] + 1;
                let end = (from..view.len()).find(|&i| matches!(view[i], b',' | b'}')).unwrap_or(view.len());
                view.splice(from..end, PIECES[below(PIECES.len())].bytes());
            }
        }
    }
    String::from_utf8(view).ok()
}
