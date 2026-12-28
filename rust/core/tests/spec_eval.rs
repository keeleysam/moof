//! spec/foundation/nspredicate/eval.yml, objects, variables, now, the observer and the host hook.

mod common;

use serde_yaml::Value as Y;

use moof::foundation::{
    evaluate_predicate_json, parse_predicate, parse_predicate_with_arguments, CompiledExpression, Date, EvaluationInputs, PredicateArgument, PredicateEvaluationError, PredicateHost, PredicateNode,
    PredicateObserver, PredicateOptions, PredicateResult, ReleaseRequest, SubqueryNode, Value, Variables,
};

// wire reads a YAML value written in the encoding of spec/foundation/wire.md.
fn wire(y: &Y) -> Value {
    let j: serde_json::Value = serde_json::to_value(y).expect("YAML as JSON");
    Value::from_wire(&j).unwrap_or_else(|e| panic!("{e}"))
}

fn wire_text(s: &str) -> Value {
    Value::from_wire(&serde_json::from_str(s).unwrap()).unwrap()
}

fn eval(format: &str, object: &Value, variables: &Variables, options: &PredicateOptions) -> PredicateResult {
    parse_predicate(format).unwrap_or_else(|e| panic!("{format:?}: {e}")).evaluate(object, variables, options)
}

fn outcome(format: &str, object: &Value) -> Result<bool, &'static str> {
    eval(format, object, &Variables::new(), &PredicateOptions::default()).outcome.map_err(|e| e.code)
}

#[test]
fn eval_spec() {
    let spec = common::yaml("spec/foundation/nspredicate/eval.yml");
    let cases = spec["cases"].as_sequence().expect("cases");
    assert!(cases.len() > 400, "only {} cases", cases.len());
    let mut bad = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for c in cases {
        let id = common::str_of(c, "id");
        assert!(ids.insert(id.to_string()), "two cases are called {id}");
        let format = common::str_of(c, "format");
        let want = match (c.get("result").and_then(Y::as_bool), c.get("error").and_then(Y::as_str)) {
            (Some(r), None) => Ok(r),
            (None, Some(code)) => Err(code.to_string()),
            _ => panic!("{id}: needs a result or an error"),
        };
        // an object that only the caller can read is in a request alone
        let request = serde_json::json!({"format": format, "object": c["object"], "variables": c["variables"]}).to_string();
        if request.contains(r#"{"opaque":"#) {
            let answer: serde_json::Value = serde_json::from_str(&evaluate_predicate_json(&request)).unwrap();
            let got = answer["result"].as_bool().ok_or_else(|| answer["error"]["code"].as_str().unwrap().to_string());
            if got != want {
                bad.push(format!("{id} {format:?}: want {want:?}, got {answer}"));
            }
            continue;
        }
        let arguments: Vec<PredicateArgument> = c
            .get("arguments")
            .and_then(Y::as_sequence)
            .into_iter()
            .flatten()
            .map(|a| PredicateArgument::Value(wire(&a["value"])))
            .collect();
        let object = wire(&c["object"]);
        let variables: Variables = c["variables"]
            .as_mapping()
            .expect("variables")
            .iter()
            .map(|(k, v)| (k.as_str().unwrap().to_string(), wire(v)))
            .collect();
        // A known_difference case is still this library's answer, so it is checked the same way.
        let got = match parse_predicate_with_arguments(&format, &arguments) {
            Ok(p) => p.evaluate(&object, &variables, &PredicateOptions::default()).outcome.map_err(|e| e.code.to_string()),
            Err(e) => Err(format!("parse: {}", e.code)),
        };
        if got != want {
            bad.push(format!("{id} {format:?}: want {want:?}, got {got:?}"));
        }
    }
    assert!(bad.is_empty(), "{} eval cases differ:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn object_key_paths() {
    let object = wire_text(r#"{"dictionary": {"a": {"dictionary": {"b": 2}}}}"#);
    assert_eq!(outcome("a.b == 2", &object), Ok(true));
    assert_eq!(outcome("a.c == nil", &object), Ok(true));
    // a number has no keys
    assert_eq!(outcome("a.b.c == 1", &object), Err("key-of-value"));
    assert_eq!(outcome("SELF.a.b == 2", &object), Ok(true));
    assert_eq!(outcome("a.@count == 1", &object), Ok(true));
    assert_eq!(outcome("x.y == nil", &Value::Null), Ok(true));
    assert_eq!(outcome("SELF == 'x'", &Value::String("x".into())), Ok(true));
    assert_eq!(outcome("#like.#self == 'x'", &wire_text(r#"{"dictionary": {"like": {"dictionary": {"self": "x"}}}}"#)), Ok(true));
    // inside a SUBQUERY's predicate a bare key path and SELF read the outer object, at any depth, as macOS 27.3 answers for these; only the variable reads the item
    let items = wire_text(r#"{"dictionary": {"n": 5, "xs": [{"dictionary": {"n": 1}}, {"dictionary": {"n": 2}}]}}"#);
    assert_eq!(outcome("SUBQUERY(xs, $x, n == 5).@count == 2", &items), Ok(true));
    assert_eq!(outcome("SUBQUERY(xs, $x, $x.n < n).@count == 2", &items), Ok(true));
    assert_eq!(outcome("SUBQUERY(xs, $x, SELF.n == 5).@count == 2", &items), Ok(true));
    assert_eq!(outcome("SUBQUERY(xs, $x, SELF == $x).@count == 0", &items), Ok(true));
    assert_eq!(outcome("SUBQUERY(xs, $x, SUBQUERY(xs, $y, $y.n == 2 AND n == 5).@count == 1).@count == 2", &items), Ok(true));
    // the object is nil inside too
    let e = parse_predicate("SUBQUERY($l, $x, n == nil AND SELF == nil).@count == 2").unwrap();
    let list = Variables::from([("l".to_string(), Value::Array(vec![Value::Int(1), Value::Int(2)]))]);
    assert_eq!(e.evaluate(&Value::Null, &list, &PredicateOptions::default()).outcome, Ok(true));
}

#[test]
fn variables() {
    let vars: Variables = [("x".to_string(), Value::Int(1))].into();
    assert_eq!(eval("$x == 1", &Value::Null, &vars, &PredicateOptions::default()).outcome, Ok(true));
    let data: Variables = [
        ("a".to_string(), Value::Data(vec![1, 2])),
        ("b".to_string(), Value::Data(vec![1, 2])),
        ("c".to_string(), Value::Data(vec![1])),
    ]
    .into();
    assert_eq!(eval("$a == $b AND $a != $c", &Value::Null, &data, &PredicateOptions::default()).outcome, Ok(true));
    let e = eval("$y == 1", &Value::Null, &vars, &PredicateOptions::default()).outcome.expect_err("unbound");
    assert_eq!(e.code, "variable-not-bound");
    assert_eq!(e.args, vec![("name", "y".to_string())]);
    // a SUBQUERY's variable shadows a variable passed in, and the passed one is back after it
    let vars: Variables = [("x".to_string(), Value::Int(5)), ("xs".to_string(), wire_text("[1, 2]"))].into();
    assert_eq!(
        eval("SUBQUERY($xs, $x, $x == 5).@count == 0 AND $x == 5", &Value::Null, &vars, &PredicateOptions::default()).outcome,
        Ok(true)
    );
}

#[test]
fn injected_now() {
    let options = PredicateOptions {
        now: Some(Date::from_nanoseconds(0)),
        ..PredicateOptions::default()
    };
    assert_eq!(eval("now() == CAST(0, 'NSDate')", &Value::Null, &Variables::new(), &options).outcome, Ok(true));
    // without one, the system clock
    assert_eq!(eval("now() > CAST(0, 'NSDate')", &Value::Null, &Variables::new(), &PredicateOptions::default()).outcome, Ok(true));
}

#[test]
fn random_numbers() {
    let answer = |format: &str, random: Option<u64>| {
        let options = PredicateOptions {
            random,
            ..PredicateOptions::default()
        };
        eval(format, &Value::Null, &Variables::new(), &options).outcome.map_err(|e| e.code)
    };
    // the first two numbers of a seed are other ones, and each evaluation begins with the first
    let two = "random() == 0.5665615750476718 AND randomn:(1000) == 128";
    assert_eq!([answer(two, Some(1)), answer(two, Some(1)), answer(two, Some(2))], [Ok(true), Ok(true), Ok(false)]);
    // the numbers of a seed, below what NSPredicate reads as a whole number: the first of seed 1 is 1216681718
    for (limit, number) in [
        ("1000", 718),
        ("-1000", 718),
        ("1000.9", 718),
        ("1", 0),
        ("TRUE", 0),
        ("0", 1216681718),
        ("0.5", 1216681718),
        ("nil", 1216681718),
        ("1e300", 1216681718),
        ("CAST('1000.5', 'NSDecimalNumber')", 718),
    ] {
        assert_eq!(answer(&format!("randomn:({limit}) == {number}"), Some(1)), Ok(true), "{limit}");
    }
    assert_eq!(answer("randomn:() == 1216681718", Some(1)), Ok(true));
    for limit in ["'5'", "{1}", "now()"] {
        assert_eq!(answer(&format!("randomn:({limit}) == 0"), Some(1)), Err("function-needs-number"), "{limit}");
    }
    // without a seed they are other ones each time, and all are in their range
    let equal = "random() == random()";
    assert_eq!((0..100).filter(|_| answer(equal, None) == Ok(true)).count(), 0);
    for _ in 0..1000 {
        assert_eq!(answer("random() >= 0 AND random() < 1 AND randomn:(3) BETWEEN {0, 2}", None), Ok(true));
    }
    let object = Value::Null;
    let e = CompiledExpression::compile("random()", &[], &ReleaseRequest::LatestStable).unwrap();
    let value = |random| e.value(&object, &Variables::new(), EvaluationInputs { now: None, random });
    assert_eq!(value(Some(1)), Ok(Value::Real(0.5665615750476718)));
    assert_ne!(value(None), value(None));
}

// Trace is a test-side record of an evaluation, rebuilt from the observer: node, result, err, err_code, left, right, has_vals, children and subs.
#[derive(Debug)]
struct Trace {
    node: std::ops::Range<usize>,
    result: bool,
    err: String,
    err_code: &'static str,
    left: Value,
    right: Value,
    has_vals: bool,
    children: Vec<Trace>,
    subs: Vec<SubTrace>,
}

#[derive(Debug)]
struct SubTrace {
    node: std::ops::Range<usize>,
    items: Vec<(Value, Trace)>,
}

// Rebuild keeps the traces being evaluated, innermost last, and the item a SUBQUERY is on.
#[derive(Default)]
struct Rebuild {
    open: Vec<Trace>,
    item: Vec<Option<Value>>,
    done: Option<Trace>,
}

impl<'t> PredicateObserver<'t> for Rebuild {
    fn enter(&mut self, node: PredicateNode<'t>) {
        self.open.push(Trace {
            node: node.span(),
            result: false,
            err: String::new(),
            err_code: "",
            left: Value::Null,
            right: Value::Null,
            has_vals: false,
            children: Vec::new(),
            subs: Vec::new(),
        });
        self.item.push(None);
    }
    fn leave(&mut self, _node: PredicateNode<'t>, result: bool, error: Option<&PredicateEvaluationError>, values: Option<(&Value, &Value)>) {
        let mut t = self.open.pop().unwrap();
        self.item.pop();
        t.result = result;
        if let Some(e) = error {
            t.err = e.message.clone();
            t.err_code = e.code;
        }
        if let Some((l, r)) = values {
            (t.left, t.right, t.has_vals) = (l.clone(), r.clone(), true);
        }
        match self.open.last_mut() {
            None => self.done = Some(t),
            // a comparison's only predicates are its SUBQUERYs' items
            Some(p) if self.item.last().unwrap().is_some() => {
                let v = self.item.last_mut().unwrap().take().unwrap();
                p.subs.last_mut().unwrap().items.push((v, t));
            }
            Some(p) => p.children.push(t),
        }
    }
    fn subquery(&mut self, node: SubqueryNode<'t>) {
        self.open.last_mut().unwrap().subs.push(SubTrace { node: node.span(), items: Vec::new() });
    }
    fn subquery_item(&mut self, _node: SubqueryNode<'t>, item: &Value) {
        *self.item.last_mut().unwrap() = Some(item.clone());
    }
}

#[test]
fn observer_rebuilds_trace() {
    let object = wire_text(r#"{"dictionary": {"a": 1, "b": 3}}"#);
    let format = "a == 1 AND b == 2";
    let p = parse_predicate(format).unwrap();
    let mut r = Rebuild::default();
    let observed = p.evaluate_observed(&object, &Variables::new(), &PredicateOptions::default(), &mut r);
    assert_eq!(observed, p.evaluate(&object, &Variables::new(), &PredicateOptions::default()));
    assert_eq!(observed.outcome, Ok(false));
    let t = r.done.expect("a trace");
    assert_eq!((t.node.clone(), t.result, t.has_vals, t.children.len()), (0..17, false, false, 2));
    let (a, b) = (&t.children[0], &t.children[1]);
    assert_eq!(
        (&format[a.node.clone()], a.result, &a.left, &a.right, a.has_vals),
        ("a == 1", true, &Value::Int(1), &Value::Int(1), true)
    );
    assert_eq!(
        (&format[b.node.clone()], b.result, &b.left, &b.right, b.has_vals),
        ("b == 2", false, &Value::Int(3), &Value::Int(2), true)
    );

    // a SUBQUERY's items with their traces, and an error with its code and message
    let format = "SUBQUERY($xs, $x, $x > 1).@count == 1 AND $missing == 1";
    let vars: Variables = [("xs".to_string(), wire_text("[1, 2]"))].into();
    let p = parse_predicate(format).unwrap();
    let mut r = Rebuild::default();
    let observed = p.evaluate_observed(&Value::Null, &vars, &PredicateOptions::default(), &mut r);
    assert_eq!(observed, p.evaluate(&Value::Null, &vars, &PredicateOptions::default()));
    assert_eq!(observed.outcome.as_ref().map_err(|e| e.code), Err("variable-not-bound"));
    let t = r.done.unwrap();
    let (s, n) = (&t.children[0], &t.children[1]);
    assert_eq!((s.result, &s.left, s.subs.len()), (true, &Value::Int(1), 1));
    assert_eq!(&format[s.subs[0].node.clone()], "SUBQUERY($xs, $x, $x > 1)");
    let items: Vec<(&Value, bool, &Value)> = s.subs[0].items.iter().map(|(v, t)| (v, t.result, &t.left)).collect();
    assert_eq!(items, vec![(&Value::Int(1), false, &Value::Int(1)), (&Value::Int(2), true, &Value::Int(2))]);
    assert_eq!((n.err_code, n.err.as_str(), n.has_vals), ("variable-not-bound", observed.outcome.unwrap_err().message.as_str(), false));
}

// A parenthesized AND in an AND is reported as a child with children of its own, though NSPredicate has the clauses of both in one AND.
#[test]
fn observer_sees_groups() {
    let object = wire_text(r#"{"dictionary": {"a": 1, "b": 2, "c": 4}}"#);
    let format = "(a == 1 AND b == 2) AND c == 3";
    let mut r = Rebuild::default();
    parse_predicate(format).unwrap().evaluate_observed(&object, &Variables::new(), &PredicateOptions::default(), &mut r);
    let t = r.done.expect("a trace");
    let nodes = |t: &Trace| t.children.iter().map(|c| (format[c.node.clone()].to_string(), c.result)).collect::<Vec<_>>();
    assert_eq!(nodes(&t), [("a == 1 AND b == 2".to_string(), true), ("c == 3".to_string(), false)]);
    assert_eq!(nodes(&t.children[0]), [("a == 1".to_string(), true), ("b == 2".to_string(), true)]);
    assert!(t.children[1].children.is_empty());
}

struct Five;

impl PredicateHost for Five {
    fn key_path(&self, _object: &Value, path: &str) -> Option<Result<Value, PredicateEvaluationError>> {
        (path == "x").then_some(Ok(Value::Int(5)))
    }
    fn function(&self, name: &str, args: &[Value]) -> Option<Result<Value, PredicateEvaluationError>> {
        (name == "FUNCTION").then(|| Ok(args[0].clone()))
    }
}

#[test]
fn host_overrides() {
    let options = PredicateOptions {
        host: Some(&Five),
        ..PredicateOptions::default()
    };
    let none = Variables::new();
    assert_eq!(eval("x == 5", &Value::Null, &none, &options).outcome, Ok(true));
    // a path the host leaves alone is read as usual
    assert_eq!(eval("y == nil", &Value::Null, &none, &options).outcome, Ok(true));
    assert_eq!(eval("FUNCTION(3, 'negate') == 3", &Value::Null, &none, &options).outcome, Ok(true));
    // the host is asked before the methods that FUNCTION knows
    assert_eq!(eval("FUNCTION('a', 'uppercaseString') == 'a'", &Value::Null, &none, &options).outcome, Ok(true));
    assert_eq!(
        eval("FUNCTION(3, 'negate') == 3", &Value::Null, &none, &PredicateOptions::default()).outcome.unwrap_err().code,
        "function-not-run"
    );
    // one that reads a key path is the host's too, and is read as a key path only if it leaves it alone
    assert_eq!(eval("FUNCTION(3, 'valueForKeyPath:', 'x') == 3", &Value::Null, &none, &options).outcome, Ok(true));
    struct Paths;
    impl PredicateHost for Paths {
        fn key_path(&self, _object: &Value, path: &str) -> Option<Result<Value, PredicateEvaluationError>> {
            Some(Ok(Value::String(path.to_string())))
        }
    }
    let options = PredicateOptions {
        host: Some(&Paths),
        ..PredicateOptions::default()
    };
    assert_eq!(eval("FUNCTION(3, 'valueForKeyPath:', 'x.y') == 'x.y'", &Value::Null, &none, &options).outcome, Ok(true));
    assert_eq!(eval("FUNCTION(3, 'valueForKey:', 'x') == 'x'", &Value::Null, &none, &options).outcome, Ok(true));
    let one_key = eval("FUNCTION(3, 'valueForKey:', 'x.y') == 'x.y'", &Value::Null, &none, &options);
    assert_eq!(one_key.outcome.unwrap_err().code, "function-not-run");
}

// An object that only the caller can read gives the keys that came with it, and Mac OS X 10.5 can read a selector as another one.
#[test]
fn a_function_reads_a_key_path_only_where_it_calls_for_one() {
    let answer = |format: &str, release: &str| {
        let object = serde_json::json!({"dictionary": {"u": {"opaque": {"name": "URL", "id": 7, "keys": {"dictionary": {"host": "h"}}}}, "a": {"dictionary": {"b": 1}}}});
        let answer = moof::foundation::evaluate_predicate_json(&serde_json::json!({"format": format, "object": object, "release": release}).to_string());
        let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
        answer["result"].as_bool().map_or_else(|| answer["error"]["code"].as_str().unwrap().to_string(), |b| b.to_string())
    };
    for selector in ["valueForKeyPath:", "valueForKey:"] {
        assert_eq!(answer(&format!("FUNCTION(u, '{selector}', 'host') == 'h'"), "27"), "true");
        assert_eq!(answer(&format!("FUNCTION(u, '{selector}', 'port') == 1"), "27"), "value-not-readable");
        assert_eq!(answer(&format!("FUNCTION(a, '{selector}', u) == 1"), "27"), "value-not-readable");
        let escaped = format!("FUNCTION(a, '{}', 'b') == 1", selector.replacen('F', r"\u0046", 1));
        assert_eq!([answer(&escaped, "27"), answer(&escaped, "10.5.8")], ["true", "function-not-run"]);
        assert_eq!(answer(&format!("FUNCTION(a, '{selector}', 'b') == 1"), "10.4.11"), "release-doesnt-parse");
    }
}

// Where answers a key path by where its expression is in the format string: x at character 0 is 1, any other x is 2.
struct Where;

impl PredicateHost for Where {
    fn key_path_at(&self, _object: &Value, path: &str, span: std::ops::Range<usize>) -> Option<Result<Value, PredicateEvaluationError>> {
        (path == "x").then_some(Ok(Value::Int(if span.start == 0 { 1 } else { 2 })))
    }
}

#[test]
fn host_sees_where() {
    let options = PredicateOptions {
        host: Some(&Where),
        ..PredicateOptions::default()
    };
    let none = Variables::new();
    assert_eq!(eval("x == 1 AND 2 == x", &Value::Null, &none, &options).outcome, Ok(true));
    // a host that only implements key_path gets every read through it
    let five = PredicateOptions {
        host: Some(&Five),
        ..PredicateOptions::default()
    };
    assert_eq!(eval("1 == x OR x == 5", &Value::Null, &none, &five).outcome, Ok(true));
}

// In an optimized build the deepest predicates the parser accepts evaluate on a 1 MB stack, the smallest default a caller's thread gets (a Windows main thread). NSP_STACK_KB overrides the size, so tools/stack-probe.sh can find the smallest stack that works on a platform.
#[cfg(not(debug_assertions))]
#[test]
fn deepest_evaluates_1_mb() {
    std::thread::Builder::new()
        .stack_size(test_stack_kb() * 1024)
        .spawn(|| {
            // x is a collection of one item, so that every SUBQUERY of the deepest one runs, and nests as deep as a predicate can
            let mut object = Value::Dictionary(Default::default());
            for _ in 0..moof::foundation::MAX_PREDICATE_NESTING {
                object = Value::Dictionary([("x".to_string(), Value::Array(vec![object]))].into());
            }
            for p in common::deepest().iter().chain(&common::deepest_trees()) {
                let e = parse_predicate(p).unwrap_or_else(|e| panic!("{}...: {e}", &p[..40.min(p.len())]));
                let _ = e.evaluate(&object, &Variables::new(), &PredicateOptions::default());
                // compiled too, for the newest release and for the one that does most before evaluating
                for release in [moof::foundation::ReleaseRequest::LatestStable, moof::foundation::ReleaseRequest::Named("10.4.11".into())] {
                    let c = match moof::foundation::NSPredicate::predicate_with_format(p, &[], &release) {
                        Ok(c) => c,
                        // 10.4 has no FUNCTION, no operators between bits, and no TERNARY, MINUS and UNION
                        Err(e) if e.code == "release-doesnt-parse" && ["FUNCTION", "&", "^", "~", "TERNARY", " MINUS ", " UNION "].iter().any(|w| p.contains(w)) => continue,
                        Err(e) => panic!("{}...: {e}", &p[..40.min(p.len())]),
                    };
                    let _ = c.evaluate_detailed(&object, &Variables::new(), None);
                    // and through its encoding
                    let d = moof::foundation::NSPredicate::decode(&c.encode()).unwrap_or_else(|e| panic!("{}...: {e}", &p[..40.min(p.len())]));
                    let _ = d.evaluate_detailed(&object, &Variables::new(), None);
                }
            }
            // the deepest constant an encoding can have
            let deep = (0..155).fold(Value::Null, |v, _| Value::Array(vec![v]));
            let c = moof::foundation::NSPredicate::predicate_with_format("a == %@", &[moof::foundation::PredicateArgument::Value(deep)], &moof::foundation::ReleaseRequest::LatestStable).unwrap();
            moof::foundation::NSPredicate::decode(&c.encode()).unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}

#[cfg(not(debug_assertions))]
fn test_stack_kb() -> usize {
    std::env::var("NSP_STACK_KB").ok().and_then(|v| v.parse().ok()).unwrap_or(1024)
}

struct Clock(std::cell::Cell<usize>);

impl PredicateHost for Clock {
    fn function(&self, name: &str, _args: &[Value]) -> Option<Result<Value, PredicateEvaluationError>> {
        if name != "now" {
            return None;
        }
        self.0.set(self.0.get() + 1);
        Some(Ok(Value::Date(Date::from_nanoseconds(0))))
    }
}

// A part that is evaluated twice in each of the levels around it takes time that doubles with each of them.
#[test]
fn each_part_is_evaluated_once() {
    let object = Value::Dictionary([("l".to_string(), Value::Array(vec![Value::Int(1)]))].into());
    let text = Value::String("self".into());
    for (format, object, release) in [
        ("now().SELF.SELF.SELF == 1", &text, "10.4.11"),
        ("{now()}.@count.SELF == 1", &text, "10.4.11"),
        ("CAST(CAST(CAST(now(), 'NSString'), 'NSString'), 'NSString') == 'x'", &text, "10.4.11"),
        ("CAST(CAST({now()}[0], 'NSString'), 'NSString') == 'x'", &text, "10.4.11"),
        ("2 ** SUBQUERY(l, $x, now() == 1)[FIRST] == 1", &object, "27.3"),
        ("2 ** SUBQUERY(l, $x, 2 ** SUBQUERY(l, $x, now() == 1)[FIRST] == 2)[FIRST] == 1", &object, "27.3"),
        ("2 ** SUBQUERY(l, $x, now() == 1)[FIRST].a.b == 1", &object, "27.3"),
    ] {
        let clock = Clock(std::cell::Cell::new(0));
        let options = PredicateOptions {
            release: moof::foundation::ReleaseRequest::Named(release.into()),
            host: Some(&clock),
            ..PredicateOptions::default()
        };
        let answer = eval(format, object, &Variables::new(), &options);
        assert!(answer.outcome.is_ok(), "{format}: {answer:?}");
        assert_eq!(clock.0.get(), 1, "{format}");
    }
}
