//! The encoding of a compiled predicate: it round-trips, and decoding refuses whatever this library couldn't have made.

mod common;

use common::{deepest, deepest_trees, inputs, now};
use serde_json::{json, Value as J};

use moof::foundation::{
    parse_predicate, parse_predicate_json, parse_predicate_with_arguments, Date, NSPredicate, PredicateArgument, PredicateCompileError, ReleaseRequest, Set, Value, Variables, Warning,
    MAX_PREDICATE_NESTING,
};

// The deepest predicates need more than a test thread's stack in an unoptimized build.
fn with_large_stack(f: fn()) {
    std::thread::Builder::new().stack_size(16 << 20).spawn(f).unwrap().join().unwrap();
}

fn named(release: &str) -> ReleaseRequest {
    ReleaseRequest::Named(release.to_string())
}

fn compile(format: &str, arguments: &[PredicateArgument], release: &ReleaseRequest) -> NSPredicate {
    NSPredicate::predicate_with_format(format, arguments, release).unwrap_or_else(|e| panic!("{}...: {e}", format.chars().take(60).collect::<String>()))
}

fn code(r: Result<NSPredicate, PredicateCompileError>) -> &'static str {
    r.map_or_else(|e| e.code, |_| "ok")
}

// forged decodes a predicate's encoding after changing its JSON.
fn forged(p: &NSPredicate, change: impl FnOnce(&mut J)) -> Result<NSPredicate, PredicateCompileError> {
    let mut j: J = serde_json::from_str(&p.encode()).unwrap();
    change(&mut j);
    NSPredicate::decode(&j.to_string())
}

// tree_of is what a predicate's encoding says of its tree.
fn tree_of(p: &NSPredicate) -> J {
    serde_json::from_str::<J>(&p.encode()).unwrap()["nodes"].take()
}

// tree decodes nodes without a source, for a release; the last node is the root.
fn tree(nodes: J, release: &str) -> Result<NSPredicate, PredicateCompileError> {
    let root = nodes.as_array().unwrap().len() as i64 - 1;
    forged(&compile("TRUEPREDICATE", &[], &named(release)), |j| {
        j["source"] = J::Null;
        j["nodes"] = nodes;
        j["root"] = root.into();
    })
}

// levels is how many JSON levels a value has: 1 for an array or object of scalars.
fn levels(j: &J) -> usize {
    match j {
        J::Array(a) => 1 + a.iter().map(levels).max().unwrap_or(0),
        J::Object(o) => 1 + o.values().map(levels).max().unwrap_or(0),
        _ => 0,
    }
}

fn nested_array(levels: usize) -> Value {
    (0..levels).fold(Value::Int(1), |v, _| Value::Array(vec![v]))
}

#[test]
fn round_trips_every_fixture() {
    with_large_stack(|| {
        let inputs = inputs();
        // 10.4 to 10.9 read some literals otherwise, and 10.5 is the only one of those with FUNCTION and string escapes
        for release in [ReleaseRequest::LatestStable, named("10.4.11"), named("10.5.8")] {
            let mut compiled = 0;
            for i in &inputs {
                let Ok(p) = NSPredicate::predicate_with_format(&i.format, &i.arguments, &release) else { continue };
                compiled += 1;
                let text = p.encode();
                let q = NSPredicate::decode(&text).unwrap_or_else(|e| panic!("{:?}: {e}\n{text}", i.format));
                assert_eq!(q.encode(), text);
                assert_eq!((q.release(), q.warnings()), (p.release(), p.warnings()), "{:?}", i.format);
                assert_eq!(
                    q.evaluate_detailed(&i.object, &i.variables, Some(now())),
                    p.evaluate_detailed(&i.object, &i.variables, Some(now())),
                    "{:?}",
                    i.format
                );
            }
            assert!(compiled > 1000, "only {compiled} compiled for {release:?}");
        }
    });
}

// spec/foundation/wire.md shows an encoding, broken into lines.
#[test]
fn the_layout_is_the_documented_one() {
    let doc = common::read("spec/foundation/wire.md");
    let example = doc.split("## Compiled predicates").nth(1).unwrap().split("```").nth(1).unwrap();
    let want: String = example.lines().skip(1).map(str::trim).collect();
    let format = "a.b == -1.0 AND NOT x[0] IN[c] {'a', $v}";
    assert_eq!(compile(format, &[], &named("27.3")).encode(), want);
}

#[test]
fn encoding_is_flat() {
    with_large_stack(|| {
        for format in deepest().iter().chain(&deepest_trees()) {
            let j: J = serde_json::from_str(&compile(format, &[], &ReleaseRequest::LatestStable).encode()).unwrap();
            assert!(levels(&j) <= 6, "{} levels: {}...", levels(&j), &format[..40]);
        }
    });
}

#[test]
fn deep_constants_survive() {
    let request = |levels: usize| parse_predicate_json(&json!({"format": "a == %@", "arguments": [{"value": nested_array(levels).to_wire()}]}).to_string());
    let deepest = (1..200).take_while(|n| request(*n) == r#"{"ok":true,"warnings":[]}"#).last().unwrap();
    assert!(deepest > 100 && request(deepest + 1).contains("request-invalid"), "{deepest}");
    let encoded = |levels: usize| compile("a == %@", &[PredicateArgument::Value(nested_array(levels))], &ReleaseRequest::LatestStable).encode();
    let text = encoded(deepest);
    let p = NSPredicate::decode(&text).unwrap();
    assert_eq!(p.encode(), text);
    let object = Value::Dictionary([("a".to_string(), nested_array(deepest))].into());
    assert_eq!(p.evaluate_with_object(&object, &Variables::new()), Ok(true));
    // the canonical format's arguments hold a constant five levels down
    assert_eq!(levels(&serde_json::from_str(&encoded(100)).unwrap()), 105);
    NSPredicate::decode(&encoded(155)).expect("160 levels");
    assert_eq!(code(NSPredicate::decode(&encoded(156))), "compiled-invalid");
    // brackets in a string aren't levels
    NSPredicate::decode(&compile(&format!(r#"a == '\"{}'"#, "[{".repeat(200)), &[], &ReleaseRequest::LatestStable).encode()).unwrap();
    assert_eq!(code(NSPredicate::decode(&"[".repeat(1_000_000))), "compiled-invalid");
}

// A set takes two levels, as a dictionary does.
#[test]
fn sets_survive() {
    let nested = |levels: usize| (0..levels).fold(Value::Int(1), |v, _| Value::Set(Set::new([v])));
    let with = |v: Value| compile("a == %@", &[PredicateArgument::Value(v)], &ReleaseRequest::LatestStable);
    for v in [
        nested(0),
        nested(1),
        nested(60),
        Value::Set(Set::new([])),
        Value::Set(Set::new([Value::Int(1), Value::Bool(true), Value::Real(1.0), Value::Null])),
    ] {
        let p = with(v.clone());
        let read = NSPredicate::decode(&p.encode()).unwrap();
        assert!(read == p && read.encode() == p.encode());
        let object = Value::Dictionary([("a".to_string(), v)].into());
        assert_eq!(read.evaluate_with_object(&object, &Variables::new()), Ok(true));
    }
    assert_eq!(levels(&nested(10).to_wire()), 20);
    let encoded = with(nested(1)).encode();
    assert!(encoded.contains(r#"{"literal":{"set":[1]}}"#), "{encoded}");
    for wrong in [
        json!({"set": 1}),
        json!({"set": {"a": 1}}),
        json!({"set": null}),
        json!({"set": [1.5]}),
        json!({"set": [1], "real": "1"}),
        json!({"Set": [1]}),
    ] {
        let changed = encoded.replace(r#"{"literal":{"set":[1]}}"#, &format!(r#"{{"literal":{wrong}}}"#));
        assert_eq!(code(NSPredicate::decode(&changed)), "compiled-invalid", "{wrong}");
    }
}

#[test]
fn reals_survive() {
    for (real, text) in [
        (-0.0, "-0"),
        (0.0, "0"),
        (f64::NAN, "NaN"),
        (-f64::NAN, "NaN"),
        (f64::NEG_INFINITY, "-Inf"),
        (5e-324, "5e-324"),
        (0.1 + 0.2, "0.30000000000000004"),
    ] {
        let encoded = compile("a == %@", &[PredicateArgument::Value(Value::Real(real))], &ReleaseRequest::LatestStable).encode();
        assert!(encoded.contains(&format!(r#"{{"literal":{{"real":"{text}"}}}}"#)), "{encoded}");
        assert_eq!(NSPredicate::decode(&encoded).unwrap().encode(), encoded);
    }
}

#[test]
fn extreme_dates_survive() {
    for text in ["0000-01-01T00:00:00Z", "0001-01-01T00:00:00Z", "4001-01-01T00:00:00Z", "9999-12-31T23:59:59.999999999Z"] {
        let date = Date::from_rfc3339(text).unwrap();
        assert_eq!(date.to_string(), text);
        let encoded = compile("a == %@", &[PredicateArgument::Value(Value::Date(date))], &ReleaseRequest::LatestStable).encode();
        let p = NSPredicate::decode(&encoded).unwrap_or_else(|e| panic!("{date}: {e}"));
        assert_eq!(p.encode(), encoded);
        let object = Value::Dictionary([("a".to_string(), Value::Date(date))].into());
        assert_eq!(p.evaluate_with_object(&object, &Variables::new()), Ok(true), "{date}");
    }
}

// serde's derived structs also read an array of their fields in order, which would be a second layout.
#[test]
fn an_object_is_not_an_array() {
    let p = compile("a == 1", &[], &named("27"));
    let release = p.release().name();
    let text = format!(r#"[1,1,"{release}",null,null,[{{"truth":true}}],0]"#);
    assert_eq!(code(NSPredicate::decode(&text)), "compiled-invalid");
    // nor is an array the layout of a newer version
    assert_eq!(code(NSPredicate::decode("[2,1]")), "compiled-invalid");
    assert_eq!(code(forged(&p, |j| j["source"] = json!(["a == 1", [], null]))), "compiled-invalid");

    let (a, one) = (json!({"path": "a"}), json!({"literal": 1}));
    let eq = |left: u32, right: u32| json!({"comparison": ["", left, "==", "", right]});
    let compare = json!({"comparison": {"qualifier": "", "left": 0, "op": "==", "modifier": "", "right": 1}});
    let of = |kind: &str, fields: J| json!({ kind: fields });
    let second = |n: J| json!([a, n, one, {"comparison": {"qualifier": "", "left": 1, "op": "==", "modifier": "", "right": 2}}]);
    let third = |n: J| json!([a, one, n, one, {"comparison": {"qualifier": "", "left": 2, "op": "==", "modifier": "", "right": 3}}]);
    for nodes in [
        json!([a, one, eq(0, 1)]),
        json!([a, one, compare, a, one, compare, of("compound", json!(["AND", [2, 5]]))]),
        second(of("key", json!([0, "b", false]))),
        second(of("index", json!([0, {"integer": 0}, 0]))),
        second(of("call", json!(["uppercase:", [0]]))),
        third(of("arithmetic", json!([0, "+", 1]))),
        json!([a, a, one, compare, of("subquery", json!([0, "x", 3])), one,
            {"comparison": {"qualifier": "", "left": 4, "op": "==", "modifier": "", "right": 5}}]),
    ] {
        assert_eq!(code(tree(nodes.clone(), "27")), "compiled-invalid", "{nodes}");
    }
}

// A JSON reader keeps the last of two equal keys, which nothing this library writes has.
#[test]
fn a_key_is_written_once() {
    let constant = Value::Dictionary([("k".to_string(), Value::Real(1.5))].into());
    let text = compile("a == %@", &[PredicateArgument::Value(constant)], &ReleaseRequest::LatestStable).encode();
    NSPredicate::decode(&text).unwrap();
    for (from, to) in [
        (r#""k":{"real":"1.5"}"#, r#""k":{"real":"1.5"},"k":{"real":"1.5"}"#),
        (r#""real":"1.5""#, r#""real":"2","real":"1.5""#),
        (r#""variables":null"#, r#""variables":{"v":1,"v":2}"#),
    ] {
        let twice = text.replace(from, to);
        assert_ne!(twice, text);
        let e = NSPredicate::decode(&twice).unwrap_err();
        assert_eq!(e.code, "compiled-invalid", "{to}");
        assert!(e.message.contains("twice"), "{e}");
    }
    // a request's values are read as they always were
    assert_eq!(
        parse_predicate_json(r#"{"format":"a == %@","arguments":[{"value":{"dictionary":{"k":1,"k":2}}}]}"#),
        r#"{"ok":true,"warnings":[]}"#
    );
}

#[test]
fn any_higher_version_is_too_new() {
    let p = compile("a == 1", &[], &ReleaseRequest::LatestStable);
    for field in ["version", "rules"] {
        for higher in [2, u64::from(u32::MAX) + 1, u64::MAX] {
            assert_eq!(code(forged(&p, |j| j[field] = higher.into())), "compiled-too-new", "{field} {higher}");
        }
    }
    assert_eq!(code(forged(&p, |j| j["root"] = u32::MAX.into())), "compiled-invalid");
}

// Which release a predicate is for is all that a library with more recordings writes otherwise.
#[test]
fn an_unknown_release_is_too_new() {
    let p = compile("a == 1", &[], &ReleaseRequest::LatestStable);
    let of = |release: &str| forged(&p, |j| j["release"] = release.into()).unwrap_err();
    for release in ["99.1-45A123", "10.4.5-8H14", "28.0-27A5279m", "16.4.1-22E772610a"] {
        let e = of(release);
        assert_eq!((e.code, e.phase), ("compiled-too-new", "request"), "{release}");
        assert!(e.message.contains(release), "{e}");
    }
    let newest = p.release().name();
    let (macos, build) = newest.split_once('-').unwrap();
    let long = format!("27-27A{}", "1".repeat(100));
    for release in [
        "",
        "-",
        "27",
        macos,
        build,
        &format!("{macos}-"),
        &format!("-{build}"),
        &format!("{newest}-"),
        &format!("{newest} "),
        &format!("macOS {newest}"),
        "27..1-27A1",
        "27.x-27A1",
        "27.1-27",
        "27.1-A1",
        "27.1-27a1",
        "27.1-27A",
        "27.1-27A1mm",
        "27.1-27AB1",
        "27.1-2\u{661}A1",
        &long,
    ] {
        assert_eq!(of(release).code, "compiled-invalid", "{release:?}");
    }
}

#[test]
fn requested_warning_survives() {
    let p = compile("a == 1", &[], &named("15.5"));
    let codes = |ws: &[Warning]| ws.iter().map(|w| w.code).collect::<Vec<_>>();
    assert_eq!(codes(p.warnings()), ["release-not-recorded"]);
    let q = NSPredicate::decode(&p.encode()).unwrap();
    assert_eq!(q.warnings(), p.warnings());
    assert_eq!(q.evaluate_detailed(&Value::Null, &Variables::new(), None).warnings, p.warnings());
    // a request that names another release than the encoding's, as one does once a nearer release is recorded, says nothing about it
    assert_eq!(forged(&p, |j| j["requested"] = "27.3".into()).unwrap().warnings(), []);
    assert_eq!(code(forged(&p, |j| j["requested"] = "no".into())), "compiled-invalid");
}

#[test]
fn an_empty_key_is_stored_in_one_way() {
    let of = |path: &str| {
        tree(
            json!([{"path": path}, {"literal": 1}, {"comparison": {"qualifier": "", "left": 0, "op": "==", "modifier": "", "right": 1}}]),
            "27",
        )
    };
    assert_eq!(code(of("")), "ok");
    assert_eq!(code(of("##")), "ok");
    assert_eq!(code(of("#")), "compiled-invalid");
}

// Mac OS X 10.5 can read a selector the parser refuses as written, but never one with a NUL, which ends the string it is in. So no format gives that call.
#[test]
fn a_selector_it_refuses_has_no_nul() {
    let call = |selector: &str| {
        code(tree(
            json!([{"path": "a"}, {"literal": selector}, {"literal": 1}, {"call": {"name": "FUNCTION", "arguments": [0, 1, 2]}}, {"literal": 1},
                {"comparison": {"qualifier": "", "left": 3, "op": "==", "modifier": "", "right": 4}}]),
            "10.5.8",
        ))
    };
    assert_eq!((call("x:\0"), call("x")), ("ok", "ok"));
    assert_eq!(call("x\0"), "compiled-invalid");
}

// x['SIZE'] is the key and x[SIZE] the position. An encoding had both as the string SIZE at first, which was the position then and still is.
#[test]
fn a_quoted_position_is_a_key() {
    let of = |key: J, release: &str| {
        tree(
            json!([{"path": "x"}, {"index": {"base": 0, "key": key, "keys": 0}}, {"literal": 9}, {"comparison": {"qualifier": "", "left": 1, "op": "==", "modifier": "", "right": 2}}]),
            release,
        )
    };
    for word in ["SIZE", "FIRST", "LAST"] {
        for (format, key) in [(format!("x[{word}] == 9"), json!({"string": word})), (format!("x['{word}'] == 9"), json!({"quoted": word}))] {
            let (p, decoded) = (compile(&format, &[], &named("27")), of(key, "27").unwrap());
            assert!(p.same_tree(&decoded), "{format}");
            assert_eq!(p.canonical_format().format, format.replace('\'', "\""));
            assert_eq!(p.predicate_format(), format.replace('\'', "\""));
            assert!(p.same_tree(&NSPredicate::from_view(&p.view(), &named("27")).unwrap()), "{format} from its view");
        }
    }
    for word in ["size", "k", ""] {
        assert_eq!(code(of(json!({"quoted": word}), "27")), "compiled-invalid", "{word}");
    }
}

// A key path that was made with its selector is a FUNCTION, so as many fit in one another in a view as in a format.
#[test]
fn a_view_of_calls_is_as_deep_as_its_format() {
    for (selector, argument) in [("valueForKeyPath:", "'b'"), ("valueForKeyPath:", "b"), ("valueForKeyPath:", "b[0]"), ("valueForKey:", "'b'")] {
        let mut deepest = 0;
        for calls in 60..90 {
            let format = format!("{}a{} == 1", "FUNCTION(".repeat(calls), format!(", '{selector}', {argument})").repeat(calls));
            let Ok(p) = NSPredicate::predicate_with_format(&format, &[], &named("27")) else { break };
            let back = NSPredicate::from_view(&p.view(), &named("27")).unwrap_or_else(|e| panic!("{calls} of {selector} {argument}: {}", e.message));
            assert!(back.same_tree(&p) && NSPredicate::decode(&back.encode()).unwrap() == back);
            deepest = calls;
        }
        assert!((80..90).contains(&deepest), "{deepest} of {selector} {argument}");
    }
}

// What an old release reads otherwise is in the tree.
#[test]
fn old_readings_survive() {
    let p = compile(r"'\u0061' == 'a' OR a == 0x1ffffffffffffffff", &[], &named("10.5.9"));
    let q = NSPredicate::decode(&p.encode()).unwrap();
    assert_eq!(q.warnings(), p.warnings());
    // the selector 10.5 reads takes no argument, or is refused, which the format's own doesn't
    for format in [r"FUNCTION(a, 'x\u0061:', 1) == 1", r"FUNCTION(a, 'len\u6774h') == 1"] {
        let text = compile(format, &[], &named("10.5.8")).encode();
        assert_eq!(NSPredicate::decode(&text).unwrap().encode(), text);
    }
}

#[test]
fn a_clone_is_the_same_predicate() {
    let p = compile("a == $v", &[], &named("15.5"));
    let q = p.clone();
    assert_eq!((&q, q.encode(), q.warnings()), (&p, p.encode(), p.warnings()));
}

#[test]
fn rejects_forged() {
    let latest = &ReleaseRequest::LatestStable;
    let p = compile("a == 1 AND NOT CAST(b, 'NSNumber') == 2", &[], latest);
    let of = |change: fn(&mut J)| code(forged(&p, change));
    assert_eq!(of(|_| ()), "ok");

    // a later version's layout can't be read, so its version is looked at before anything else
    assert_eq!(of(|j| j["version"] = 2.into()), "compiled-too-new");
    assert_eq!(of(|j| *j = json!({"version": 2, "tree": []})), "compiled-too-new");
    assert_eq!(of(|j| j["rules"] = 2.into()), "compiled-too-new");
    assert_eq!(of(|j| j["version"] = 0.into()), "compiled-invalid");
    assert_eq!(of(|j| j["rules"] = 0.into()), "compiled-invalid");

    assert_eq!(of(|j| j["source"]["format"] = "a == 1".into()), "compiled-source-mismatch");
    assert_eq!(of(|j| j["nodes"][1]["literal"] = 3.into()), "compiled-source-mismatch");
    // a source that doesn't compile gives its own error
    let e = forged(&p, |j| j["source"]["format"] = "a ==".into()).unwrap_err();
    assert_eq!((e.code, e.phase, e.position), ("expected-value", "parse", Some(4)));
    assert_eq!(of(|j| j["source"]["variables"] = json!({"x": 1})), "compiled-source-mismatch");

    // the nodes are in post-order, each a child of one other
    assert_eq!(p.encode().matches("\"left\":0").count(), 1);
    for (left, right) in [(0, 99), (0, 2), (0, 3), (0, 0), (1, 0), (1, 1)] {
        let e = forged(&p, |j| {
            j["source"] = J::Null;
            j["nodes"][2]["comparison"]["left"] = left.into();
            j["nodes"][2]["comparison"]["right"] = right.into();
        });
        assert_eq!(code(e), "compiled-invalid", "left {left}, right {right}");
    }
    assert_eq!(of(|j| j["root"] = 0.into()), "compiled-invalid");
    assert_eq!(of(|j| j["root"] = 99.into()), "compiled-invalid");
    assert_eq!(of(|j| j["nodes"] = json!([])), "compiled-invalid");
    assert_eq!(of(|j| j["nodes"].as_array_mut().unwrap().insert(0, json!({"path": "x"}))), "compiled-invalid");
    assert_eq!(of(|j| j["release"] = "27".into()), "compiled-invalid");
    assert_eq!(of(|j| j["more"] = 1.into()), "compiled-invalid");
    for field in ["version", "rules", "release", "requested", "source", "nodes", "root"] {
        assert_eq!(code(forged(&p, |j| drop(j.as_object_mut().unwrap().remove(field)))), "compiled-invalid", "without {field}");
    }
    for text in ["", "null", "[]", "{}", "{\"version\":1}", "{", "\"", "\u{0}"] {
        assert_eq!(code(NSPredicate::decode(text)), "compiled-invalid", "{text:?}");
    }
    assert_eq!(code(NSPredicate::decode(&format!("{} ", p.encode()))), "ok");
    assert_eq!(code(NSPredicate::decode(&format!("{}1", p.encode()))), "compiled-invalid");

    // what the release refuses to parse, without a source to parse again
    let uppercase = json!([{"path": "a"}, {"call": {"name": "uppercase:", "arguments": [0]}}, {"literal": "A"},
        {"comparison": {"qualifier": "", "left": 1, "op": "==", "modifier": "", "right": 2}}]);
    assert_eq!(code(tree(uppercase.clone(), "10.6.8")), "ok");
    let e = tree(uppercase, "10.4.11").unwrap_err();
    assert_eq!((e.code, e.phase, e.position), ("release-doesnt-parse", "parse", None));

    let long = compile("a == %@", &[PredicateArgument::Value(Value::String("x".repeat(16 << 20)))], latest);
    let e = NSPredicate::decode(&long.encode()).unwrap_err();
    assert_eq!((e.code, e.phase), ("compiled-too-large", "request"));
    let fits = |bytes: usize| code(NSPredicate::decode(&format!("{}{}", p.encode(), " ".repeat(bytes - p.encode().len()))));
    assert_eq!((fits(16 << 20), fits((16 << 20) + 1)), ("ok", "compiled-too-large"));
}

// Whatever the evaluator takes for granted because the parser sees to it is checked, and so is everything else the parser never makes.
#[test]
fn rejects_what_the_parser_never_makes() {
    let (yes, a, one) = (json!({"truth": true}), json!({"path": "a"}), json!({"literal": 1}));
    let compound = |op: &str, n: usize| {
        let mut nodes = vec![yes.clone(); n];
        nodes.push(json!({"compound": {"op": op, "subs": (0..n).collect::<Vec<_>>()}}));
        code(tree(J::Array(nodes), "27.3"))
    };
    for (op, n, want) in [
        ("NOT", 1, "ok"),
        ("NOT", 0, "compiled-invalid"),
        ("AND", 2, "ok"),
        ("OR", 3, "ok"),
        // no format makes these, but NSCompoundPredicate does
        ("AND", 1, "ok"),
        ("OR", 0, "ok"),
        ("NOT", 2, "ok"),
        ("XOR", 2, "compiled-invalid"),
        ("and", 2, "compiled-invalid"),
    ] {
        assert_eq!(compound(op, n), want, "{op} of {n}");
    }

    for (op, subs) in [("AND", json!([0])), ("NOT", json!([0, 1]))] {
        let sourced = forged(&compile("TRUEPREDICATE", &[], &named("27.3")), |j| {
            j["nodes"] = json!([yes, yes, {"compound": {"op": op, "subs": subs}}]);
            j["root"] = json!(2);
        });
        assert_eq!(code(sourced), "compiled-invalid", "{op} with a source");
    }

    let comparison = |qualifier: &str, op: &str, modifier: &str| {
        let nodes = json!([a, one, {"comparison": {"qualifier": qualifier, "left": 0, "op": op, "modifier": modifier, "right": 1}}]);
        code(tree(nodes, "27.3"))
    };
    for (qualifier, op, modifier) in [("", "==", ""), ("ANY", "LIKE", "cd"), ("ALL", "BETWEEN", ""), ("NONE", "IN", "x_1")] {
        assert_eq!(comparison(qualifier, op, modifier), "ok", "{qualifier} {op} {modifier}");
    }
    for (qualifier, op, modifier) in [
        ("SOME", "==", ""),
        ("any", "==", ""),
        ("", "=", ""),
        ("", "", ""),
        ("", "like", ""),
        ("", "==", "C"),
        ("", "==", "c d"),
        ("", "==", "é"),
        ("", "==", "like"),
        ("", "BETWEEN", "c"),
    ] {
        assert_eq!(comparison(qualifier, op, modifier), "compiled-invalid", "{qualifier} {op} {modifier}");
    }

    // an expression and the nodes before it, compared to 1
    let expression = |before: &[J], node: J| {
        let n = before.len();
        let mut nodes = before.to_vec();
        nodes.extend([node, one.clone(), json!({"comparison": {"qualifier": "", "left": n, "op": "==", "modifier": "", "right": n + 1}})]);
        code(tree(J::Array(nodes), "27.3"))
    };
    let base = std::slice::from_ref(&a);
    let key = |base: u32, key: &str, quoted: bool| json!({"key": {"base": base, "key": key, "quoted": quoted}});
    let index = |base: u32, keys: u32| json!({"index": {"base": base, "key": {"integer": 0}, "keys": keys}});
    for (before, node) in [
        (&[][..], json!({"path": "#like"})),
        (&[], json!({"path": ""})),
        (&[], json!({"path": "@count"})),
        (&[], json!({"variable": "x_1"})),
        (base, json!({"key": {"base": 0, "key": "", "quoted": false}})),
        (base, json!({"key": {"base": 0, "key": "b.c", "quoted": true}})),
        (base, json!({"index": {"base": 0, "key": {"integer": 0}, "keys": 0}})),
        (base, json!({"index": {"base": 0, "key": {"string": "a.b"}, "keys": 0}})),
        (base, json!({"index": {"base": 0, "key": {"path": "like"}, "keys": 0}})),
        (&[a.clone(), key(0, "b", true)], index(1, 0)),
        (&[a.clone(), key(0, "b", true)], index(1, 1)),
        (&[a.clone(), key(0, "SELF", false)], index(1, 1)),
        (&[a.clone(), key(0, "b", false), key(1, "c", false)], index(2, 2)),
        (&[a.clone(), key(0, "b", false), index(1, 1)], index(2, 0)),
        (&[a.clone(), key(0, "b", false), index(1, 1)], index(2, 1)),
        (base, json!({"negation": 0})),
        (&[json!({"literal": true})], json!({"negation": 0})),
        (&[a.clone(), one.clone()], json!({"arithmetic": {"left": 0, "op": "**", "right": 1}})),
        (&[a.clone(), yes.clone()], json!({"subquery": {"collection": 0, "variable": "x", "predicate": 1}})),
        (&[], json!({"array": []})),
        (&[a.clone(), json!({"variable": "x"})], json!({"read": {"base": 0, "path": 1}})),
        (&[a.clone(), one.clone()], json!({"read": {"base": 0, "path": 1}})),
        (&[a.clone(), json!({"array": []}), index(1, 0)], json!({"read": {"base": 0, "path": 2}})),
    ] {
        assert_eq!(expression(before, node.clone()), "ok", "{node}");
    }
    for (before, node) in [
        (&[][..], json!({"path": "a.b"})),
        (&[], json!({"variable": ""})),
        (&[], json!({"variable": "1"})),
        (&[], json!({"variable": "a b"})),
        (base, json!({"key": {"base": 0, "key": "b.c", "quoted": false}})),
        (base, json!({"key": {"base": 0, "key": "a\u{0}b", "quoted": true}})),
        (base, json!({"index": {"base": 0, "key": {"integer": -1}, "keys": 0}})),
        (base, json!({"index": {"base": 0, "key": {"string": "a\u{0}b"}}})),
        (base, json!({"index": {"base": 0, "key": {"path": "@count"}, "keys": 0}})),
        // a subscript is of keys that its base ends with, and of the same ones as the subscript before it
        (base, index(0, 1)),
        (&[a.clone(), key(0, "b", false)], index(1, 2)),
        (&[a.clone(), key(0, "b", false)], index(1, 4_294_967_295)),
        (&[a.clone(), key(0, "b", true), key(1, "c", false)], index(2, 2)),
        (&[a.clone(), key(0, "SELF", false), key(1, "c", false)], index(2, 2)),
        (&[a.clone(), key(0, "b", false), index(1, 0)], index(2, 1)),
        (&[a.clone(), key(0, "b", false), key(1, "c", false), index(2, 1)], index(3, 2)),
        (base, json!({"index": {"base": 0, "key": {"integer": 0}}})),
        // a path that is read ends with keys, which are keys of the base instead
        (&[a.clone(), a.clone()], json!({"read": {"base": 0, "path": 1}})),
        (&[a.clone(), json!({"variable": "x"}), key(1, "b", false)], json!({"read": {"base": 0, "path": 2}})),
        (base, json!({"read": {"base": 0}})),
        (&[a.clone(), yes.clone()], json!({"read": {"base": 0, "path": 1}})),
        // the parser negates a number itself
        (std::slice::from_ref(&one), json!({"negation": 0})),
        (&[json!({"literal": {"real": "1.5"}})], json!({"negation": 0})),
        (&[a.clone(), one.clone()], json!({"arithmetic": {"left": 0, "op": "%", "right": 1}})),
        (&[a.clone(), yes.clone()], json!({"subquery": {"collection": 0, "variable": "$x", "predicate": 1}})),
        // a predicate where an expression belongs, and the other way round
        (&[a.clone(), one.clone()], json!({"subquery": {"collection": 0, "variable": "x", "predicate": 1}})),
        (&[yes.clone(), yes.clone()], json!({"subquery": {"collection": 0, "variable": "x", "predicate": 1}})),
        (std::slice::from_ref(&yes), json!({"negation": 0})),
        (&[], yes.clone()),
        (&[], json!({"literal": 1.5})),
        (&[], json!({"literal": {"other": 1}})),
        (&[], json!({"block": 1})),
    ] {
        assert_eq!(expression(before, node.clone()), "compiled-invalid", "{node}");
    }
    assert_eq!(code(tree(json!([one]), "27.3")), "compiled-invalid");

    let call = |name: &str, arguments: &[J]| {
        let indexes: Vec<usize> = (0..arguments.len()).collect();
        expression(arguments, json!({"call": {"name": name, "arguments": indexes}}))
    };
    let s = |s: &str| json!({"literal": s});
    for (name, arguments) in [
        ("now", &[][..]),
        ("sum:", &[]),
        ("sum:", base),
        ("distinct:", base),
        ("add:to:", &[a.clone(), one.clone()]),
        ("CAST", &[a.clone(), s("NSNumber")]),
        ("CAST", &[one.clone(), s("NSNumber"), one.clone()]),
        ("FUNCTION", &[a.clone(), s("self")]),
        ("FUNCTION", &[a.clone(), s("x:y:"), one.clone()]),
    ] {
        assert_eq!(call(name, arguments), "ok", "{name} of {arguments:?}");
    }
    for (name, arguments) in [
        ("now", base),
        ("nope:", base),
        ("sum", base),
        ("objectFrom:withIndex:", &[a.clone(), one.clone()]),
        ("cast", &[a.clone(), s("NSNumber")]),
        ("sum:", &[a.clone(), one.clone()]),
        ("add:to:", base),
        ("add:to:", &[]),
        ("CAST", &[]),
        ("CAST", base),
        ("CAST", &[a.clone(), s("NSNumber"), one.clone()]),
        ("FUNCTION", &[]),
        ("FUNCTION", base),
        ("FUNCTION", &[a.clone(), a.clone()]),
        ("FUNCTION", &[a.clone(), one.clone()]),
        ("FUNCTION", &[a.clone(), s("self"), one.clone()]),
        ("FUNCTION", &[a.clone(), s("length")]),
    ] {
        assert_eq!(call(name, arguments), "compiled-invalid", "{name} of {arguments:?}");
    }
}

// A subscript of several keys is one of a %K, which has only keys. So a tree with another word there is refused, and every tree that isn't can be printed and is the same when its canonical format is parsed.
#[test]
fn a_subscript_is_of_keys() {
    let words = [
        "nil",
        "NULL",
        "yes",
        "No",
        "TRUE",
        "false",
        "first",
        "Last",
        "SIZE",
        "self",
        "SELF",
        "#nil",
        "#true",
        "#first",
        "#self",
        "##nil",
        "#a",
        "and",
        "any",
        "anykey",
        "cast",
        "truepredicate",
        "between",
        "matches",
        "a",
        "@count",
        "",
        "a b",
        "#",
        "1",
    ];
    let mut read = 0;
    for word in words {
        for quoted in [false, true] {
            for (at, keys) in [(1, 1), (1, 2), (2, 2), (0, 2), (1, 3), (0, 3)] {
                let mut nodes = vec![json!({"variable": "x"})];
                for i in 0..3 {
                    let key = if i == at { word } else { "k" };
                    nodes.push(json!({"key": {"base": i, "key": key, "quoted": quoted && i == at}}));
                }
                nodes.push(json!({"index": {"base": 3, "key": {"integer": 1}, "keys": keys}}));
                nodes.push(json!({"index": {"base": 4, "key": {"integer": 0}, "keys": keys}}));
                nodes.push(json!({"literal": 1}));
                nodes.push(json!({"comparison": {"qualifier": "", "left": 5, "op": "==", "modifier": "", "right": 6}}));
                // the parser reads these as something other than a key, unless there is a # before them
                let is_value = ["nil", "null", "yes", "no", "true", "false", "first", "last", "size", "self"].contains(&word.to_lowercase().as_str());
                let is_one_of_them = at + keys > 2 && keys > 1;
                let p = match tree(J::Array(nodes), "27.3") {
                    Ok(p) => p,
                    Err(e) => {
                        assert_eq!(e.code, "compiled-invalid");
                        assert!(is_one_of_them && (is_value || quoted), "{word:?} at {at} of {keys} keys: {e}");
                        continue;
                    }
                };
                assert!(!(is_one_of_them && (is_value || quoted)), "{word:?} at {at} of {keys} keys");
                read += 1;
                let canonical = p.canonical_format();
                let same = compile(&canonical.format, &canonical.arguments, &named("27.3"));
                assert_eq!(tree_of(&same), tree_of(&p), "{canonical:?}");
                p.predicate_format();
                NSPredicate::from_view(&p.view(), &named("27.3")).unwrap();
                p.evaluate_with_object(&Value::Null, &Variables::new()).unwrap_err();
            }
        }
    }
    assert!(read > 150, "{read}");
}

// The validator counts the levels of the tree the way the parser counts those of the format: with the same number of NOTs on it, a predicate is refused by both or by neither.
#[test]
fn depth_is_the_parsers() {
    with_large_stack(|| {
        // groups are ANDs and ORs, which a NOT needs parentheses around; no predicate here has more parentheses than it needs
        let groups = [
            "a == 1 AND b == 1",
            "a == 1 OR b == 1 AND c == 1",
            "(a == 1 OR b == 1) AND c == 1",
            "a == 1 AND (b == 1 AND c == 1)",
            "a == 1 OR (b == 1 OR c == 1)",
            "a == 1 AND NOT (b == 1 OR NOT c == 1)",
        ]
        .map(|p| (format!("({p})"), p.to_string()));
        let expressions = [
            "a",
            "a.b.'c'.@count",
            "a[0][FIRST]['k'][c]",
            "$x",
            "1 + 2",
            "1 + 2 - 3",
            "1 + (2 + 3)",
            "1 + 2 * 3",
            "(1 + 2) * 3",
            "1 / (2 * 3)",
            "1 * 2 ** 3",
            "(1 * 2) ** 3",
            "2 ** (3 ** 4)",
            "-a",
            "--a",
            "-a.b",
            "-(a[0])",
            "-(a + b)",
            "-(a.nil)",
            "-(first.a)",
            "-($x := a)",
            "1 + ($x := a)",
            "d.$k",
            "d.(-$k)",
            "d.($k[0]).b",
            "d.(1 + 1).(0.5)",
            "-'x'",
            "(a + b).c",
            "(a ** b)[0]",
            "{}",
            "{1, {2, a.b}}",
            "{1 + 2}",
            "now()",
            "abs:(a)",
            "add:to:(1, abs:(1 + 2))",
            "CAST(a, 'NSNumber') + 1",
            "SUBQUERY(a, $x, $x == 1).@count",
            "SUBQUERY(a.b.c.d.e.f, $x, $x == 1)",
            "SUBQUERY(a, $x, $x == 1 OR $x == 2 AND $x == 3)",
            "SUBQUERY({{a}}, $x, NOT ($x == 1 AND TRUEPREDICATE))",
            "$x := a",
            "$x := $y := {a + 1}",
            "($x := a) + 1",
        ]
        .into_iter()
        .flat_map(|e| [format!("{e} == 1"), format!("1 == {e}")])
        .map(|p| (p.clone(), p));
        let negated = |format: &str, nots: usize| {
            code(forged(&compile(format, &[], &ReleaseRequest::LatestStable), |j| {
                j["source"] = J::Null;
                let nodes = j["nodes"].as_array_mut().unwrap();
                for _ in 0..nots {
                    nodes.push(json!({"compound": {"op": "NOT", "subs": [nodes.len() - 1]}}));
                }
                j["root"] = (nodes.len() - 1).into();
            }))
        };
        for (operand, format) in groups.into_iter().chain(expressions) {
            let most = (1..=MAX_PREDICATE_NESTING).rev().find(|n| parse_predicate(&format!("{}{operand}", "NOT ".repeat(*n))).is_ok()).unwrap();
            assert_eq!((negated(&format, most), negated(&format, most + 1)), ("ok", "nesting-too-deep"), "{most} NOTs on {format}");
        }
        // -%K negates a key path without parentheses, so it is the shortest format for -(a.b)
        let path = [PredicateArgument::KeyPath("a.b".to_string())];
        let most = (1..=MAX_PREDICATE_NESTING)
            .rev()
            .find(|n| parse_predicate_with_arguments(&format!("{}-%K == 1", "NOT ".repeat(*n)), &path).is_ok())
            .unwrap();
        assert_eq!((negated("-(a.b) == 1", most), negated("-(a.b) == 1", most + 1)), ("ok", "nesting-too-deep"));
        // every deepest predicate is accepted, and one NOT more is too much for those whose tree keeps every level of the format (parentheses and minus signs on a number go)
        let full = deepest().into_iter().chain(deepest_trees()).filter(|p| {
            assert_eq!(negated(p, 0), "ok", "{}...", &p[..40]);
            negated(p, 1) == "nesting-too-deep"
        });
        assert_eq!(full.count(), 16);
        let e = tree(json!([{"truth": true}]), "27.3").unwrap();
        let e = forged(&e, |j| {
            let nots = (0..100_000).map(|i| json!({"compound": {"op": "NOT", "subs": [i]}}));
            j["nodes"].as_array_mut().unwrap().extend(nots);
            j["root"] = 100_000.into();
        });
        let e = e.unwrap_err();
        assert_eq!((e.code, e.phase, e.position), ("nesting-too-deep", "parse", None));
    });
}

// The kinds of nesting that a format can have, with X where an expression goes and P where a predicate does: first those that are an expression, and then those that are a predicate.
const NESTED_EXPRESSIONS: &[&str] = &[
    "(X)",
    "{X}",
    "{1, X}",
    "-X",
    "-(X)",
    "~X",
    "X.b",
    "X.'b'",
    "X.b.@count",
    "X.nil",
    "X.SELF",
    "X[0]",
    "(X)[0]",
    "X[SIZE]",
    "X[a]",
    "a[X]",
    "a.b[X]",
    "$k[X]",
    "X + 1",
    "1 + X",
    "X * 2",
    "2 * (X)",
    "(X) ** 2",
    "2 ** X",
    "X & 1",
    "1 & (X)",
    "X UNION {1}",
    "{1} MINUS (X)",
    "$v := X",
    "($v := X)",
    "abs:(X)",
    "add:to:(1, X)",
    "CAST(X, 'NSString')",
    "FUNCTION(X, 'valueForKeyPath:', 'b')",
    "FUNCTION(a, 'valueForKeyPath:', X)",
    "objectFrom:withIndex:(X, 0)",
    "objectFrom:withIndex:(a, X)",
    "SUBQUERY(X, $x, $x == 1)",
    "TERNARY(TRUEPREDICATE, X, 1)",
    "TERNARY(TRUEPREDICATE, 1, X)",
    "X.$k",
    "X.5",
    "X..5",
    "X.(1 + 1)",
    "X.{1}",
    "X.-$k",
    "X.$k[0]",
    "X.(b)[0]",
    "d.X",
    "d.(X)",
    "d.-X",
    "d.-(X)",
    "d.~X",
    "X.%K",
    "X.%K[0]",
    "X[%K]",
    "d.X[0]",
    "d.(X)[0]",
    "d.$k[X]",
    "d.(X).b",
    "d.{X}",
    "d.abs:(X)",
    "d.(X + 1)",
    "(X).b[0]",
    "SUBQUERY(a, $x, P)",
    "TERNARY(P, 1, 2)",
];
const NESTED_PREDICATES: &[&str] = &[
    "X == 1",
    "1 IN X",
    "ANY X > 2",
    "NOT P",
    "NOT (P)",
    "(P)",
    "P AND a == 1",
    "a == 1 AND (P)",
    "(P) AND a == 1",
    "a == 1 OR P",
    "(P) OR a == 1",
];

/*
What compiles has to load again, however it is nested: the parser counts the same levels as decoding does, and those of the canonical format. Each mix of nests goes on up to the limit, and then has as many NOTs on it as fit, so that every level counts.
*/
#[test]
fn what_compiles_loads() {
    with_large_stack(|| {
        let all: Vec<&str> = NESTED_EXPRESSIONS.iter().chain(NESTED_PREDICATES).copied().collect();
        let latest = ReleaseRequest::LatestStable;
        // lists of one item, so that a SUBQUERY in another doesn't take twice as long
        let list = || Value::Array(vec![Value::Int(0)]);
        let object = Value::Dictionary([("a".to_string(), list()), ("d".to_string(), Value::Dictionary([("b".to_string(), list())].into()))].into());
        let variables = Variables::from([("k".to_string(), Value::String("b".to_string()))]);
        let leaves = ["a", "$k", "5", "-a.b", "a.nil", "1.5", "a.b[0]", "1 + 2", "-(a.b.c)", "-(a.nil)", "-(first.a)", "%K", "-%K", "-(%K)[0]"];
        let mut r = Random(1);
        let count = std::env::var("NSP_NESTS").map_or(400, |n| n.parse().unwrap());
        let mut tested = 0;
        for i in 0..all.len() + count {
            let nests: Vec<&str> = match all.get(i) {
                Some(nest) => vec![nest],
                None => (0..2 + r.below(4)).map(|_| all[r.below(all.len())]).collect(),
            };
            let leaf = leaves[r.below(leaves.len())];
            // each nest around what is there, as a predicate in the end
            let nested = |times: usize| {
                let (mut text, mut predicate) = (leaf.to_string(), false);
                for nest in nests.iter().cycle().take(times) {
                    let place = if nest.contains('X') { 'X' } else { 'P' };
                    match (predicate, place) {
                        (true, 'X') => text = format!("TERNARY({text}, 1, 2)"),
                        (false, 'P') => text += " == 1",
                        _ => {}
                    }
                    let (before, after) = nest.rsplit_once(place).unwrap();
                    text = format!("{before}{text}{after}");
                    predicate = NESTED_PREDICATES.contains(nest);
                }
                if predicate {
                    text
                } else {
                    text + " == 1"
                }
            };
            let compiled = |format: &str| {
                let paths = vec![PredicateArgument::KeyPath("b.c.nil".to_string()); format.matches("%K").count()];
                NSPredicate::predicate_with_format(format, &paths, &latest)
            };
            let fits = |n: usize| compiled(&nested(n)).is_ok();
            // some don't go together
            let refused = (1..=nests.len() * 2).find_map(|n| compiled(&nested(n)).err());
            if refused.is_some_and(|e| e.code != "nesting-too-deep") {
                continue;
            }
            tested += 1;
            let (mut most, mut past) = (1, MAX_PREDICATE_NESTING + 2);
            while past - most > 1 {
                let middle = (most + past) / 2;
                *(if fits(middle) { &mut most } else { &mut past }) = middle;
            }
            let format = format!("({})", nested(most));
            let format = (0..8)
                .rev()
                .map(|nots| "NOT ".repeat(nots) + &format)
                .chain([nested(most)])
                .find(|format| compiled(format).is_ok())
                .unwrap();
            let what = format!("{nests:?} around {leaf}, {most} times");
            let p = compiled(&format).unwrap();
            let encoded = p.encode();
            let again = NSPredicate::decode(&encoded).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!(again.encode(), encoded, "{what}");
            let canonical = p.canonical_format();
            let same = NSPredicate::predicate_with_format(&canonical.format, &canonical.arguments, &latest).unwrap_or_else(|e| panic!("{what}: {e} in its canonical format"));
            assert_eq!(tree_of(&same), tree_of(&p), "{what}: another tree");
            assert_eq!(again.predicate_format(), p.predicate_format(), "{what}");
            assert_eq!(again.evaluate_with_object(&object, &variables), p.evaluate_with_object(&object, &variables), "{what}");
        }
        assert!(tested > (all.len() + count) / 2, "only {tested} of them parse");
    });
}

// Random is a small generator (splitmix64), so that the mutations are the same in every run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

// tokens splits JSON into its strings, its punctuation and the runs between them.
fn tokens(json: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![String::new()];
    let (mut string, mut escaped) = (false, false);
    for c in json.chars() {
        if string {
            out.last_mut().unwrap().push(c);
            string = escaped || c != '"';
            escaped = !escaped && c == '\\';
            if !string {
                out.push(String::new());
            }
        } else if "{}[]:,\"".contains(c) {
            out.push(c.to_string());
            string = c == '"';
            if !string {
                out.push(String::new());
            }
        } else {
            out.last_mut().unwrap().push(c);
        }
    }
    out.retain(|t| !t.is_empty());
    out
}

fn mutate(r: &mut Random, text: &str, others: &[String]) -> String {
    if r.below(3) == 0 {
        let mut bytes = text.as_bytes().to_vec();
        for _ in 0..=r.below(3) {
            let i = r.below(bytes.len());
            match r.below(3) {
                0 => bytes[i] ^= 1 << r.below(8),
                1 => drop(bytes.remove(i)),
                _ => bytes.insert(i, bytes[i]),
            }
        }
        return String::from_utf8_lossy(&bytes).into_owned();
    }
    let mut ts = tokens(text);
    for _ in 0..=r.below(2) {
        let i = r.below(ts.len());
        match r.below(8) {
            0 => drop(ts.remove(i)),
            1 => ts.insert(i, ts[i].clone()),
            2 => {
                let j = r.below(ts.len());
                ts.swap(i, j);
            }
            // a token of the same shape from another encoding, which most often still reads
            _ => {
                let from = tokens(&others[r.below(others.len())]);
                let like: Vec<&String> = from
                    .iter()
                    .filter(|t| t.as_bytes()[0].is_ascii_digit() == ts[i].as_bytes()[0].is_ascii_digit() && t.starts_with('"') == ts[i].starts_with('"'))
                    .collect();
                if !like.is_empty() {
                    ts[i] = like[r.below(like.len())].clone();
                }
            }
        }
    }
    ts.concat()
}

#[test]
fn mutation_never_panics() {
    with_large_stack(|| {
        let mut encodings = Vec::new();
        for i in inputs().iter().filter(|i| i.format.len() < 400) {
            for release in [ReleaseRequest::LatestStable, named("10.4.11"), named("10.5.8")] {
                if let Ok(p) = NSPredicate::predicate_with_format(&i.format, &i.arguments, &release) {
                    encodings.push(p.encode());
                    // without its source only the rules about the tree stand between a mutation and the evaluator
                    let mut j: J = serde_json::from_str(&p.encode()).unwrap();
                    j["source"] = J::Null;
                    encodings.push(j.to_string());
                }
            }
        }
        let mut r = Random(1);
        let (mut accepted, mut refused) = (0, 0);
        for _ in 0..20_000 {
            let from = r.below(encodings.len());
            let text = mutate(&mut r, &encodings[from], &encodings);
            let done = std::panic::catch_unwind(|| match NSPredicate::decode(&text) {
                Err(_) => false,
                Ok(p) => {
                    let again = NSPredicate::decode(&p.encode()).expect("what decodes encodes to what decodes");
                    assert_eq!(again.encode(), p.encode());
                    // and its canonical format gives the tree back
                    let c = p.canonical_format();
                    let release = named(&p.release().name());
                    let q = NSPredicate::from_canonical(&c.format, &c.arguments, &release).unwrap_or_else(|e| panic!("{e}: {:?} {:?}\n{text}", c.format, c.arguments));
                    assert!(q.same_tree(&p), "{:?} {:?}\n{text}", c.format, c.arguments);
                    // an operator or function the evaluator doesn't know is this error
                    let e = p.evaluate_detailed(&Value::Null, &Variables::new(), Some(now()));
                    assert!(!matches!(&e.outcome, Err(e) if e.code == "internal-error"), "{e:?}");
                    true
                }
            });
            match done {
                Ok(true) => accepted += 1,
                Ok(false) => refused += 1,
                Err(_) => panic!("panicked on {text}"),
            }
        }
        println!("{accepted} mutations accepted, {refused} refused");
        assert!(accepted > 500 && refused > 500, "{accepted} accepted, {refused} refused");
    });
}
