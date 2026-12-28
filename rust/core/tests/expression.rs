//! Expressions on their own: the cases of spec/foundation/nspredicate/expressions.yml, and the two sides of every recorded comparison for equality, whose values are as equal as the answer says.

use serde_json::{json, Value as J};
use std::collections::BTreeSet;

use moof::call_json;
use moof::foundation::{view, CompiledExpression, NSPredicate, PredicateArgument, ReleaseRequest, Value, Variables};

mod common;

use common::{answers, json_of, now, recorded, recordings, str_of, yaml};

fn call(op: &str, request: &J) -> J {
    serde_json::from_str(&call_json(op, &request.to_string())).unwrap()
}

#[test]
fn every_case() {
    for c in yaml("spec/foundation/nspredicate/expressions.yml")["cases"].as_sequence().unwrap() {
        let id = str_of(c, "id");
        let json = |k: &str| c.get(k).map_or(J::Null, |v| serde_json::to_value(v).unwrap());
        let made = call("expression", &json!({"format": json("format"), "arguments": json("arguments"), "release": json("release")}));
        let (error, warnings) = (json("error"), if c.get("warnings").is_some() { json("warnings") } else { json!([]) });
        let codes = |of: &J| json!(of["warnings"].as_array().unwrap().iter().map(|w| w["code"].clone()).collect::<Vec<_>>());
        if made.get("view").is_none() {
            assert_eq!((&made["error"]["code"], &made["error"]["position"]), (&error, &json("position")), "{id}: {made}");
            // what is added to the text to parse it isn't the caller's
            let message = made["error"]["message"].as_str().unwrap();
            assert!(!message.contains("found \"==\"") && !message.contains("% =") || id == "two-comparisons", "{id}: {made}");
            continue;
        }
        assert_eq!(codes(&made), warnings, "{id}");
        let request = json!({"view": made["view"], "object": json("object"), "variables": json("variables"), "now": "2026-12-20T00:00:00Z", "release": json("release")});
        let value = call("expression_value", &request);
        assert_eq!((value.get("value"), &value["error"]["code"]), (c.get("value").map(|_| json("value")).as_ref(), &error), "{id}: {value}");
        assert_eq!(value.get("null").is_some(), json("nsnull") == true, "{id}: {value}");
        assert_eq!(value["release"], made["release"], "{id}");
        // a view is no text, so it has no warning about reading one on that release
        let of_view: Vec<J> = warnings.as_array().unwrap().iter().filter(|w| **w != "extension-on-release").cloned().collect();
        assert_eq!(codes(&value), json!(of_view), "{id}");
    }
}

#[test]
fn a_view_makes_the_same_expression() {
    let latest = ReleaseRequest::LatestStable;
    for format in ["a.b + 1", "-1", "SUBQUERY(l, $x, NONE $x.a == $v)[0]", "{a, 'b', $c}", "SELF"] {
        let e = CompiledExpression::compile(format, &[], &latest).unwrap();
        assert_eq!(CompiledExpression::from_view(&e.view(), &latest).unwrap().view(), e.view(), "{format}");
        // it is the left side of a comparison
        let view::NSPredicate::Comparison(c) = NSPredicate::predicate_with_format(&format!("{format} == 1"), &[], &latest).unwrap().view() else {
            panic!("{format}")
        };
        assert_eq!(c.left_expression, e.view());
    }
}

#[test]
fn a_view_has_an_expression_for_its_root() {
    let code = |view: &str| call("expression_value", &json!({"view": serde_json::from_str::<J>(view).unwrap()}))["error"]["code"].clone();
    assert_eq!(code(r#"{"nodes":[{"constant":{"value":true}}],"root":0}"#), "view-invalid");
    assert_eq!(code(r#"{"nodes":[{"evaluated_object":{}},{"evaluated_object":{}}],"root":1}"#), "view-invalid");
    assert_eq!(code(r#"{"nodes":[{"function":{"function":"no:","operand":null,"arguments":[]}}],"root":0}"#), "view-invalid");
    assert_eq!(
        call("compile_view", &json!({"view": {"nodes": [{"evaluated_object": {}}], "root": 0}}))["error"]["code"],
        "view-invalid"
    );
}

/*
A comparison `L == R` that a release answered true has values on that release, and by this library's == they are equal there. Those of one that is false, or of `L != R`, aren't.

What a predicate answered says that much of the comparisons in it too, where all of an AND was true or all of an OR false. Comparisons with an option or a word such as ANY are left out.
*/
#[test]
fn sides_of_recorded_comparisons_are_equal() {
    let recordings = recordings();
    let releases: Vec<_> = recordings.iter().map(|r| ReleaseRequest::Named(r.release.clone())).collect();
    let same: Vec<NSPredicate> = releases.iter().map(|r| NSPredicate::predicate_with_format("$l == $r", &[], r).unwrap()).collect();
    // how many different comparisons were equal and weren't, and on how many releases
    let mut found = [(BTreeSet::new(), 0), (BTreeSet::new(), 0)];
    let mut symbols = 0;
    for q in recorded().map(|line| json_of(&line)) {
        let Some(input) = common::input_of(&q["request"]) else { continue };
        for (answer, places) in answers(&q, "result", &recordings) {
            for at in places {
                let Ok(p) = NSPredicate::predicate_with_format(&input.format, &input.arguments, &releases[at]) else {
                    continue;
                };
                // the few that answer something else here are in spec/foundation/nspredicate/recorded-differences.yml
                if p.evaluate_detailed(&input.object, &input.variables, Some(now())).outcome != Ok(answer == true) {
                    continue;
                }
                // a view has only the text of an assignment, and the other sides can read what it assigns
                if input.format.contains(":=") && format!("{:?}", p.view()).contains("NSVariableAssignmentExpression") {
                    continue;
                }
                // and it has a nil for a null argument
                if input.arguments.contains(&PredicateArgument::Value(Value::Null)) {
                    continue;
                }
                let mut comparisons = Vec::new();
                known(&p.view(), answer == true, &mut comparisons);
                for (c, equal) in comparisons {
                    let value = |side: &view::NSExpression| {
                        let e = CompiledExpression::from_view(side, &releases[at]).unwrap_or_else(|e| panic!("{}: {side:?}: {e}", q["id"]));
                        match e.value(&input.object, &input.variables, Some(now())) {
                            // no variable can be FIRST, LAST or SIZE, or a date that no text has
                            Err(e) if e.code == "value-is-symbol" || e.code == "date-out-of-range" => None,
                            value => Some(value.unwrap_or_else(|e| panic!("{}: {side:?}: {e}", q["id"]))),
                        }
                    };
                    let (Some(l), Some(r)) = (value(&c.left_expression), value(&c.right_expression)) else {
                        symbols += 1;
                        continue;
                    };
                    let sides = Variables::from([("l".to_string(), l), ("r".to_string(), r)]);
                    assert_eq!(same[at].evaluate_with_object(&Value::Null, &sides), Ok(equal), "{} on {:?}: {c:?}: {sides:?}", q["id"], releases[at]);
                    let (different, all) = &mut found[usize::from(!equal)];
                    different.insert(format!("{c:?} {sides:?}"));
                    *all += 1;
                }
            }
        }
    }
    println!(
        "equal: {} comparisons, {} on their releases; not equal: {}, {}",
        found[0].0.len(),
        found[0].1,
        found[1].0.len(),
        found[1].1
    );
    assert!(found.iter().all(|(different, all)| different.len() > 700 && *all > 10_000));
    assert_eq!(symbols, 1240, "comparisons with a symbol or such a date, which aren't compared again");
}

// known adds the comparisons for equality whose answer follows from that of the predicate they are in, with whether the sides are equal.
fn known(p: &view::NSPredicate, answer: bool, to: &mut Vec<(view::NSComparisonPredicate, bool)>) {
    use view::{NSComparisonPredicateModifier as Modifier, NSCompoundPredicateType as Type, NSPredicateOperatorType as Operator};
    match p {
        view::NSPredicate::Compound(c) => match (c.compound_predicate_type, answer) {
            (Type::Not, _) => known(&c.subpredicates[0], !answer, to),
            (Type::And, true) | (Type::Or, false) => c.subpredicates.iter().for_each(|s| known(s, answer, to)),
            _ => {}
        },
        view::NSPredicate::Comparison(c) if c.comparison_predicate_modifier == Modifier::Direct && c.options.0 == 0 => match c.predicate_operator_type {
            Operator::EqualTo => to.push((c.clone(), answer)),
            Operator::NotEqualTo => to.push((c.clone(), !answer)),
            _ => {}
        },
        _ => {}
    }
}

// The deepest expressions get a value on a 1 MB stack in an optimized build (tools/stack-probe.sh measures how little is enough).
#[cfg(not(debug_assertions))]
#[test]
fn deepest_expressions_1_mb() {
    let kb: usize = std::env::var("NSP_STACK_KB").ok().and_then(|s| s.parse().ok()).unwrap_or(1024);
    let run = || {
        let mut expressions = 0;
        for format in [common::deepest(), common::deepest_trees()].concat() {
            // the side that is deep
            let Some(text) = format.strip_prefix("a == ").or_else(|| format.strip_suffix(" == 1")) else {
                continue;
            };
            // 10.5.8 has no TERNARY and no operators between bits
            let new = text.contains("TERNARY") || text.contains(['&', '^', '~']);
            for release in ["27.3", "10.9", if new { "10.6.8" } else { "10.5.8" }] {
                let release = ReleaseRequest::Named(release.to_string());
                let e = match CompiledExpression::compile(text, &[], &release) {
                    Ok(e) => e,
                    // an AND or a NOT whose last comparison is with 1
                    Err(e) if e.code == "not-an-expression" => continue,
                    Err(e) => panic!("{text:.80}: {e}"),
                };
                // some have no value for this object, and an error is as good
                _ = e.value(&Value::Null, &Variables::new(), Some(now()));
                let back = CompiledExpression::from_view(&e.view(), &release);
                // a view has only the text of an assignment
                if text.contains(":=") {
                    assert_eq!(back.unwrap_err().code, "view-not-modelled");
                    continue;
                }
                assert_eq!(back.unwrap().view(), e.view());
                let made = call_json("expression", &format!(r#"{{"format":{},"release":"{}"}}"#, json!(text), e.release().macos));
                let view = &made[..made.find(r#","warnings""#).unwrap()];
                let value = call_json("expression_value", &format!(r#"{view},"object":null}}"#));
                assert!(value.starts_with(r#"{"value""#) || value.contains(r#""phase":"evaluate""#), "{text:.80}: {value:.200}");
                expressions += 1;
            }
        }
        assert!(expressions > 20, "{expressions}");
    };
    std::thread::Builder::new().stack_size(kb << 10).spawn(run).unwrap().join().unwrap();
}
