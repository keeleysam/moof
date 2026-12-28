//! The expressions that Foundation has besides values, keys, functions and SUBQUERY.

use moof::call_json;
use moof::foundation::{view, NSPredicate, PredicateEvaluationError, PredicateHost, PredicateNode, PredicateObserver, ReleaseRequest, Value, Variables};

use serde_json::json;
use std::cell::RefCell;
use std::ops::Range;

fn on(release: &str) -> ReleaseRequest {
    ReleaseRequest::Named(release.to_string())
}

fn compile(format: &str, release: &str) -> NSPredicate {
    NSPredicate::predicate_with_format(format, &[], &on(release)).unwrap_or_else(|e| panic!("{format} on {release}: {e}"))
}

fn code(format: &str, release: &str) -> &'static str {
    NSPredicate::predicate_with_format(format, &[], &on(release)).map_or_else(|e| e.code, |_| "")
}

/// round_trips makes a predicate again from its canonical text, its view and its encoding, which all give the same one.
fn round_trips(format: &str, release: &str) -> NSPredicate {
    let p = compile(format, release);
    let canonical = p.canonical_format();
    let again = NSPredicate::from_canonical(&canonical.format, &canonical.arguments, &on(release)).unwrap_or_else(|e| panic!("{}: {e}", canonical.format));
    let decoded = NSPredicate::decode(&p.encode()).unwrap();
    let viewed = NSPredicate::from_view(&p.view(), &on("27.3")).unwrap_or_else(|e| {
        // a view has only the text of an assignment
        assert!(e.code == "view-not-modelled" && format.contains(":="), "{format}: {e}");
        p.clone()
    });
    for (made, how) in [(&again, "text"), (&decoded, "encoding"), (&viewed, "view")] {
        assert_eq!(made.view(), p.view(), "{format} from its {how}");
        assert_eq!(made.canonical_format().format, canonical.format, "{format} from its {how}");
    }
    p
}

/// changed is the code of the error for the encoding of a predicate with one part of it replaced.
fn changed(format: &str, part: &str, with: &str) -> &'static str {
    let mut encoded: serde_json::Value = serde_json::from_str(&compile(format, "27.3").encode()).unwrap();
    // it wouldn't be what the format gives
    encoded["source"] = serde_json::Value::Null;
    let encoded = encoded.to_string();
    assert!(encoded.contains(part), "{part} in {encoded}");
    NSPredicate::decode(&encoded.replacen(part, with, 1)).map_or_else(|e| e.code, |_| "")
}

/// Reads is a host that notes each key path it is asked for, and leaves the answer to the library.
#[derive(Default)]
struct Reads(RefCell<Vec<String>>);

impl PredicateHost for Reads {
    fn key_path_at(&self, _: &Value, path: &str, _: Range<usize>) -> Option<Result<Value, PredicateEvaluationError>> {
        self.0.borrow_mut().push(path.to_string());
        Some(Ok(Value::Null))
    }
}

struct Quiet;
impl<'t> PredicateObserver<'t> for Quiet {
    fn leave(&mut self, _: PredicateNode<'t>, _: bool, _: Option<&PredicateEvaluationError>, _: Option<(&Value, &Value)>) {}
}

/// reads is the key paths that evaluating a predicate asks a host for, each of which is nil.
fn reads(format: &str) -> Vec<String> {
    let host = Reads::default();
    let e = compile(format, "27.3").evaluate_observed(&Value::Null, &Variables::new(), None, Some(&host), &mut Quiet);
    e.outcome.unwrap_or_else(|e| panic!("{format}: {e}"));
    host.0.into_inner()
}

#[test]
fn a_ternary_evaluates_its_predicate_once_and_one_expression() {
    assert_eq!(reads("TERNARY(c == nil, a, b) == nil"), ["c", "a"]);
    assert_eq!(reads("TERNARY(c != nil, a, b) == nil"), ["c", "b"]);
    assert_eq!(reads("SUBQUERY({1, 2}, $x, TERNARY($x == 1, a, b) == nil) == nil OR YES == YES"), ["a", "b"]);
    // where the nil of a key and an NSNull are told apart too
    assert_eq!(reads("CAST(TERNARY(c == nil, a, b), 'NSString') == nil"), ["c", "a"]);
    let mut nested = "nil == nil".to_string();
    for _ in 0..30 {
        nested = format!("CAST(TERNARY({nested}, a, b), 'NSString') == nil");
    }
    assert_eq!(reads(&nested).len(), 30);
}

#[test]
fn a_ternary_is_the_same_from_its_text_its_view_and_its_encoding() {
    for (format, text) in [
        ("TERNARY(a == 1, 1, 2) == 1", "TERNARY(a == 1, 1, 2) == 1"),
        (
            "ternary((a == 1 or b == 2) and not c == 3, x + 1, {}).k == 1",
            "TERNARY((a == 1 OR b == 2) AND (NOT c == 3), x + 1, {}).k == 1",
        ),
        (
            "TERNARY(ANY l == 1, TERNARY(TRUEPREDICATE, 1, 2), $x)[0] == -TERNARY(a == 1, b, c)",
            "TERNARY(ANY l == 1, TERNARY(TRUEPREDICATE, 1, 2), $x)[0] == 0 - TERNARY(a == 1, b, c)",
        ),
    ] {
        let p = round_trips(format, "27.3");
        assert_eq!(p.predicate_format(), text);
        assert_ne!(p, compile(&format.replacen("1", "7", 1), "27.3"));
    }
    for bad in ["[]", "[0,1]", "[0,1,2,2]", "[1,1,2]", "{\"predicate\":0}"] {
        assert_ne!(changed("TERNARY(a == 1, 2, 3) == 1", "\"ternary\":[2,3,4]", &format!("\"ternary\":{bad}")), "", "{bad}");
    }
}

#[test]
fn a_ternary_came_with_10_6() {
    for release in ["10.4.11", "10.5.8"] {
        assert_ne!(code("TERNARY(a == 1, 1, 2) == 1", release), "");
        let key = compile("ternary == 1 AND a.TERNARY == 2", release);
        assert_eq!(key.view(), compile("#ternary == 1 AND a.#TERNARY == 2", release).view());
    }
    compile("TERNARY(a == 1, 1, 2) == 1", "10.6.8");
    assert_ne!(code("ternary == 1", "10.6.8"), "");
    // on a Mac it can only be made of its parts from 10.11, but a release that reads it makes the same one
    let view = compile("TERNARY(a == 1, 1, 2) == 1", "10.6.8").view();
    let error = NSPredicate::from_view(&view, &on("10.5.8")).unwrap_err();
    assert_eq!(error.code, "constructor-unavailable");
    assert!(
        error
            .message
            .starts_with("expressionForConditional:trueExpression:falseExpression: works from Mac OS X 10.6 on in this library"),
        "{}",
        error.message
    );
    assert_eq!(NSPredicate::from_view(&view, &on("10.6.8")).unwrap().view(), view);
    assert!(matches!(&view, view::NSPredicate::Comparison(c) if matches!(c.left_expression, view::NSExpression::Conditional { .. })));
}

#[test]
fn a_subscript_is_any_expression() {
    for (format, text) in [
        ("l[1 + 1] == 1", "l[1 + 1] == 1"),
        ("l[1.0] == 1 OR l[1.5] == 1", "l[1] == 1 OR l[1.5] == 1"),
        ("l[-1] == 1", "l[-1] == 1"),
        ("a.b.c[$x][a.b][SIZE] == 1", "a.b.c[$x][a.b][SIZE] == 1"),
        ("(s UNION r)[TERNARY(a == 1, first, l[a[0]])] == 1", "s UNION r[TERNARY(a == 1, FIRST, l[a[0]])] == 1"),
        ("(-a)[-(a)] == 1", "(0 - a)[0 - a] == 1"),
        ("l[@count] == $v.@count.k[b + 'x'][{1, 2}]", "l[@count] == $v.@count.k[b + \"x\"][{1, 2}]"),
    ] {
        assert_eq!(round_trips(format, "27.3").predicate_format(), text, "{format}");
        round_trips(format, "10.6.8");
    }
    // a simple one is the same however it is written, also in the encoding
    for (one, other) in [
        ("l[(1)]", "l[1]"),
        ("l[('k')]", "l['k']"),
        ("l[(b)]", "l[b]"),
        ("l[(FIRST)]", "l[first]"),
        ("l[(YES)]", "l[true]"),
        ("l[(self)]", "l[self]"),
        ("l[(#self)]", "l[#self]"),
    ] {
        let (one, other) = (compile(&format!("{one} == 1"), "27.3"), compile(&format!("{other} == 1"), "27.3"));
        assert_eq!((one.view(), one.canonical_format()), (other.view(), other.canonical_format()));
    }
    assert_eq!(changed("l[$x] == 1", "{\"variable\":\"x\"}", "{\"variable\":\"y\"}"), "");
    for simple in ["{\"literal\":1}", "{\"path\":\"b\"}", "{\"path\":\"first\"}", "{\"literal\":\"k\"}"] {
        assert_eq!(changed("l[$x] == 1", "{\"variable\":\"x\"}", simple), "compiled-invalid", "{simple}");
    }
    // and where a variable gets a value
    let variables = Variables::from([("x".to_string(), Value::Int(1)), ("k".to_string(), Value::String("b".into()))]);
    let filled = compile("l[$x] == d[$k] AND l[$x + 1] == 1", "27.3").predicate_with_substitution_variables(&variables).unwrap();
    assert_eq!(filled.view(), compile("l[1] == d['b'] AND l[1 + 1] == 1", "27.3").view());
    assert_eq!(NSPredicate::decode(&filled.encode()).unwrap().view(), filled.view());
}

#[test]
fn a_subscript_is_evaluated_once_after_what_it_is_of() {
    let host = Reads::default();
    let e = compile("a[b[c]].k == 1", "27.3").evaluate_observed(&Value::Null, &Variables::new(), None, Some(&host), &mut Quiet);
    // the first one that is of a nil raises
    assert_eq!(e.outcome.unwrap_err().code, "subscript-of-nil");
    assert_eq!(host.0.into_inner(), ["a", "b", "c"]);
}

// ANYKEY is read only as the left side of a comparison, and raises where it is evaluated. A predicate that is built can have it anywhere.
#[test]
fn any_key_is_not_evaluated() {
    let value = |format: &str| {
        let object = Value::Dictionary([("a".to_string(), Value::Int(1))].into());
        round_trips(format, "10.5.8");
        let host = Reads::default();
        let result = compile(format, "27.3")
            .evaluate_observed(&object, &Variables::new(), None, Some(&host), &mut Quiet)
            .outcome
            .map_err(|e| e.code);
        (result, host.0.into_inner().len())
    };
    for format in ["ANYKEY == 1", "ANY anykey == nil", "NOT (ANYKEY IN[cd] {1})", "ANYKEY CONTAINS 'a'"] {
        assert_eq!(value(format), (Err("any-key"), 0), "{format}");
    }
    assert_eq!(value("TRUEPREDICATE OR ANYKEY == 1").0, Ok(true));
    assert_eq!(value("FALSEPREDICATE AND ANYKEY == 1").0, Ok(false));

    let made = view::NSPredicate::Comparison(view::NSComparisonPredicate {
        left_expression: view::NSExpression::EvaluatedObject,
        right_expression: view::NSExpression::Function {
            function: "abs:".into(),
            operand: None,
            arguments: vec![view::NSExpression::AnyKey],
            class_name: None,
        },
        ..match compile("a == 1", "27.3").view() {
            view::NSPredicate::Comparison(c) => c,
            _ => unreachable!(),
        }
    });
    let p = NSPredicate::from_view(&made, &on("27.3")).unwrap();
    let text = p.canonical_format().format;
    assert_eq!((text.as_str(), p.predicate_format().as_str()), ("SELF == abs:(ANYKEY)", "SELF == abs:(ANYKEY)"));
    assert_eq!(code(&text, "27.3"), "keyword-not-value");
    assert_eq!(NSPredicate::from_canonical(&text, &[], &on("27.3")).unwrap().view(), p.view());
    assert_eq!(NSPredicate::decode(&p.encode()).unwrap().view(), p.view());
    assert_eq!(
        changed("ANYKEY == 1", r#"{"arguments":[],"name":"ANYKEY"}"#, r#"{"arguments":[1],"name":"ANYKEY"}"#),
        "compiled-invalid"
    );
}

// The operators between bits are the functions that NSPredicate has for them, and all of them bind as loose as each other.
#[test]
fn bitwise_operators_are_functions() {
    let same = [
        ("a & b == 2", "bitwiseAnd:with:(a, b) == 2"),
        ("2 == a|b", "2 == bitwiseOr:with:(a, b)"),
        ("a^b < 3", "bitwiseXor:with:(a, b) < 3"),
        ("a<<1 <= b>>1", "leftshift:by:(a, 1) <= rightshift:by:(b, 1)"),
        ("~a == ~~b", "onesComplement:(a) == onesComplement:(onesComplement:(b))"),
        ("a + 1 & b - 1 == 0", "bitwiseAnd:with:(a + 1, b - 1) == 0"),
        ("a | b & c ^ 1 == 0", "bitwiseXor:with:(bitwiseAnd:with:(bitwiseOr:with:(a, b), c), 1) == 0"),
        ("a | (b & c) == 0", "bitwiseOr:with:(a, bitwiseAnd:with:(b, c)) == 0"),
        ("~a.b[0] & -c == 0", "bitwiseAnd:with:((onesComplement:(a)).b[0], -c) == 0"),
        ("l[a & 1] IN {a | 1, 2}", "l[bitwiseAnd:with:(a, 1)] IN {bitwiseOr:with:(a, 1), 2}"),
        ("(a & 1 == 1) && NOT ~a == 1", "bitwiseAnd:with:(a, 1) == 1 AND NOT onesComplement:(a) == 1"),
    ];
    for (format, written) in same {
        let (p, functions) = (round_trips(format, "27.3"), compile(written, "27.3"));
        assert_eq!((p.view(), p.apple_key()), (functions.view(), functions.apple_key()), "{format}");
        assert_eq!(p.canonical_format().format, functions.canonical_format().format, "{format}");
        assert_eq!(code(format, "10.5.8"), code(written, "10.5.8"), "{format}");
        assert_ne!(code(format, "10.5.8"), "", "{format}");
    }
    assert_eq!(compile("a - 1 & b == 2", "27.3").predicate_format(), "(a - 1) & b == 2");
    assert_eq!(changed("a + b == 2", r#""op":"+""#, r#""op":"&""#), "compiled-invalid");
}

// answer is what a predicate answers for an object with a = 1 and l = {1, 2}, or the code of its error.
fn answer(format: &str, release: &str) -> Result<bool, &'static str> {
    let object = Value::Dictionary([("a".to_string(), Value::Int(1)), ("l".to_string(), Value::Array(vec![Value::Int(1), Value::Int(2)]))].into());
    let variables = Variables::from([("given".to_string(), Value::Int(7)), ("nothing".to_string(), Value::Null)]);
    compile(format, release).evaluate_with_object(&object, &variables).map_err(|e| e.code)
}

#[test]
fn an_assignment_gives_its_value_and_sets_the_variable() {
    let bound = "variable-not-bound";
    for (format, expected) in [
        ("$x := 3 == 3 AND $x == 3", Ok(true)),
        ("$x := a + 1 == 2 AND $x == 2", Ok(true)),
        ("($x := $y := 2) == $x AND $y == 2", Ok(true)),
        // what is evaluated before it doesn't see it
        ("$x == 3 AND $x := 3 == 3", Err(bound)),
        ("$given == 7 AND $given := 1 == 1 AND $given == 1", Ok(true)),
        ("$x := a == 1 AND $x := 5 == 5 AND $x == 5", Ok(true)),
        // nor does anything see one that isn't evaluated
        ("(TRUEPREDICATE OR $x := 3 == 3) AND $x == 3", Err(bound)),
        ("TERNARY(a == 1, 1, $x := 2) == 1 AND $x == 2", Err(bound)),
        ("TERNARY(a == 1, $x := 1, 2) == 1 AND $x == 1", Ok(true)),
        ("$x := nil == 1", Err("assigned-nil")),
        ("$x := missing == 1", Err("assigned-nil")),
        ("$x := $nothing == 1", Err("assigned-nil")),
        ("$x := FIRST == 1", answer("FIRST == 1", "27.3")),
    ] {
        round_trips(format, "27.3");
        assert_eq!(answer(format, "27.3"), expected, "{format}");
    }
    // 10.4 has put the variables' values in before it evaluates, so there it sets none, and a null given for one isn't a nil
    for (format, expected) in [
        ("$x := 3 == 3", Ok(true)),
        ("$given := 1 == 1 AND $given == 7", Ok(true)),
        ("$x := nil == 1", Err("assigned-nil")),
        ("$x := $nothing == 1", Ok(false)),
    ] {
        round_trips(format, "10.4.11");
        assert_eq!(answer(format, "10.4.11"), expected, "{format}");
    }
    assert!(answer("$x := 3 == 3 AND $x == 3", "10.4.11").is_err());
    assert_eq!(answer("$given := 1 == 1 AND $given == 7", "10.5.8"), Ok(false));
}

#[test]
fn an_assignment_stays_in_its_evaluation() {
    let p = compile("($given == 7 AND $given := 1 == 1) OR $given := 2 == 1", "27.3");
    let variables = Variables::from([("given".to_string(), Value::Int(7))]);
    for _ in 0..3 {
        assert_eq!(p.evaluate_with_object(&Value::Null, &variables), Ok(true));
    }
    assert_eq!(variables["given"], Value::Int(7));

    // nor does the next object of a batch see it, or the next predicate, also with variables that are kept
    let call = |op: &str, request: serde_json::Value| -> serde_json::Value { serde_json::from_str(&call_json(op, &request.to_string())).unwrap() };
    let kept = call("keep_variables", json!({"variables": {"given": 7}}))["kept"].clone();
    for with in [json!({"kept": kept}), json!({"variables": {"given": 7}})] {
        let request = |more: serde_json::Value| {
            let mut all = with.clone();
            all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            all
        };
        let many = call("evaluate_many", request(json!({"compiled": p.encode(), "objects": [1, 2, 3]})));
        let all = call("evaluate_all", request(json!({"compiled": [p.encode(), compile("$given == 7", "27.3").encode()], "object": 1})));
        for results in [many, all] {
            assert!(results["results"].as_array().unwrap().iter().all(|r| r["result"] == true), "{results}");
        }
    }
    call("forget_variables", json!({"kept": kept}));
}

#[test]
fn an_assignment_is_only_text_in_a_view() {
    let p = compile("$x := (a + 1) * 2 == 4", "27.3");
    let view = p.view();
    let view::NSPredicate::Comparison(c) = &view else { panic!("{view:?}") };
    let view::NSExpression::Unnamed { class_name, expression_type, text } = &c.left_expression else {
        panic!("{view:?}")
    };
    assert_eq!((class_name.as_str(), expression_type.0, text.as_str()), ("NSVariableAssignmentExpression", 12, "$x := ((a + 1) * 2)"));
    let error = NSPredicate::from_view(&view, &on("27.3")).unwrap_err();
    let message = "$x := ((a + 1) * 2): an expression with := in it has no value on its own here, and can't be built from parts or joined with others; write the whole predicate as one format string";
    assert_eq!((error.code, error.message.as_str()), ("view-not-modelled", message));
    assert_eq!(p.canonical_format().format, "$x := (a + 1) * 2 == 4");
    for bad in [r#"{"path":"x"}"#, r#"{"literal":1}"#] {
        assert_eq!(changed("$x := a == 4", r#"{"variable":"x"}"#, bad), "compiled-invalid", "{bad}");
    }
    assert_eq!(changed("$x + a == 4", r#""op":"+""#, r#""op":":=""#), "");
    assert_eq!(changed("$x := a == 4", r#""op":":=""#, r#""op":"=:""#), "compiled-invalid");
}

#[test]
fn a_value_goes_where_an_assigned_variable_is_read() {
    let given = |name: &str| Variables::from([(name.to_string(), Value::Int(7))]);
    let filled = |format: &str, release: &str, name: &str| {
        compile(format, release)
            .predicate_with_substitution_variables(&given(name))
            .map(|p| p.canonical_format().format)
            .map_err(|e| e.code)
    };
    assert_eq!(filled("$x := $y == 1 AND $y == $x", "27.3", "y"), Ok("$x := 7 == 1 AND 7 == $x".to_string()));
    assert_eq!(filled("$x := 1 == 1 AND $x == 1", "10.7.5", "x"), Err("assigned-variable-has-value"));
    // up to 10.6 the assigned one stays
    assert_eq!(filled("$x := 1 == 1 AND $x == 1", "10.6.8", "x"), Ok("$x := 1 == 1 AND 7 == 1".to_string()));
}

// isEqual: looks at what is assigned, also where the texts are the same.
#[test]
fn assignments_are_equal_by_what_they_assign() {
    for (one, other, equal) in [
        ("$x := (a UNION b) INTERSECT c == 1", "$x := a UNION (b INTERSECT c) == 1", false),
        ("$x := a == 1", "$y := a == 1", false),
        ("$x := a == 1", "{$x, a} == 1", false),
        ("$x := 1 == 1", "$x := '1' == 1", false),
        ("$x := 1 == 1", "$x := 1.0 == 1", true),
        ("$x := 1 == 1", "$x := YES == 1", true),
        ("$x := l[(1)] == 1", "$x := l[1] == 1", true),
    ] {
        let (p, q) = (compile(one, "27.3"), compile(other, "27.3"));
        assert_eq!(p.is_equal(&q), equal, "{one} and {other}");
        assert_eq!(p.apple_key() == q.apple_key(), equal);
    }
}

// An NSNull isn't a nil, also where := or a function passes it on. A variable that has one reads as nil. All of it is as on macOS 27.3.
#[test]
fn an_assigned_null_is_no_nil() {
    let null = || Value::Null;
    let object = Value::Dictionary(
        [
            ("a".to_string(), Value::Int(1)),
            ("nu".to_string(), null()),
            ("l".to_string(), Value::Array(vec![Value::Int(1), null()])),
        ]
        .into(),
    );
    let nil = Err("assigned-nil");
    for (format, expected) in [
        ("($v := nu) == nil AND $v == nil", Ok(true)),
        ("($v := ($x := nu)) == nil", Ok(true)),
        ("($v := noindex:($x := nu)) == nil", Ok(true)),
        ("($v := CAST(nu, nil)) == nil", Ok(true)),
        ("($v := TERNARY(a == 1, $x := nu, 1)) == nil", Ok(true)),
        ("($v := median:({nu})) == nil", Ok(true)),
        ("CAST($x := nu, 'NSString') == '<null>'", Ok(true)),
        ("(l MINUS ($x := nu)) == nil", Err("set-operator-needs-collection")),
        ("($v := nu) == nil AND ($w := $v) == nil", nil),
        ("($v := nu) == nil AND CAST($v, 'NSString') == '<null>'", Ok(false)),
        ("SUBQUERY(l, $i, $i == nil AND ($w := $i) == nil).@count == 1", nil),
        ("($v := ($x := missing)) == nil", nil),
    ] {
        let answer = compile(format, "27.3").evaluate_with_object(&object, &Variables::new()).map_err(|e| e.code);
        assert_eq!(answer, expected, "{format}");
    }
}
