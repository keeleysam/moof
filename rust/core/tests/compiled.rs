//! NSPredicate against the one-shot path: compiling a predicate for a release and evaluating it gives what parsing it and evaluating it as that release does.

mod common;

use serde_json::json;

use common::{inputs, now, Input};

use moof::call_json;
use moof::foundation::{
    evaluate_predicate_json, parse_predicate, parse_predicate_with_arguments, releases, NSPredicate, PredicateArgument, PredicateCompileError, PredicateEvaluationError, PredicateHost, PredicateNode,
    PredicateObserver, PredicateOptions, PredicateResult, ReleaseRequest, Value, Variables, Warning,
};

// Threads can share a compiled predicate: this doesn't compile if one can't be sent or shared.
const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<NSPredicate>();
};

// Refusal is the fields of a PredicateCompileError: its code, message, phase, position and warnings.
type Refusal = (&'static str, String, &'static str, Option<usize>, Vec<Warning>);

fn refusal(e: PredicateCompileError) -> Refusal {
    (e.code, e.message, e.phase, e.position, e.warnings)
}

// one_shot evaluates i as the release without compiling it: the evaluation, or the error compiling it should give.
fn one_shot(i: &Input, release: &ReleaseRequest) -> Result<PredicateResult, Refusal> {
    let p = parse_predicate_with_arguments(&i.format, &i.arguments).map_err(|e| (e.code, e.message, "parse", Some(e.position), Vec::new()))?;
    let options = PredicateOptions {
        release: release.clone(),
        now: Some(now()),
        ..PredicateOptions::default()
    };
    let e = p.evaluate(&i.object, &i.variables, &options);
    match e.outcome {
        Err(o) if o.code == "release-doesnt-parse" => Err((o.code, o.message, "parse", None, e.warnings)),
        _ => Ok(e),
    }
}

// The deepest fixtures need more than a test thread's stack in an unoptimized build.
#[test]
fn compiled_matches_one_shot_on_every_release() {
    std::thread::Builder::new().stack_size(16 << 20).spawn(compare_all).unwrap().join().unwrap();
}

fn keys_there(release: &str, format: &str) -> bool {
    let old = release.starts_with("10.4");
    let minor = release.strip_prefix("10.").and_then(|r| r.split('.').next()).and_then(|r| r.parse().ok());
    minor.is_some_and(|m: u32| m < 10) && format.contains("uti-equals")
        || old && [" union ", " intersect ", " minus "].iter().any(|w| format.contains(w))
        || (old || release.starts_with("10.5")) && format.contains("ternary(")
}

fn compare_all() {
    let inputs = inputs();
    assert!(inputs.len() > 1000, "only {} distinct inputs", inputs.len());
    let (mut evaluated, mut refused, mut keys, mut failures) = (0, 0, 0, Vec::new());
    for r in releases() {
        let request = ReleaseRequest::Named(r.name());
        for i in &inputs {
            let want = one_shot(i, &request);
            let compiled = NSPredicate::predicate_with_format(&i.format, &i.arguments, &request);
            let got = compiled.map(|c| c.evaluate_detailed(&i.object, &i.variables, Some(now()))).map_err(refusal);
            match &want {
                Ok(_) => evaluated += 1,
                Err(_) => refused += 1,
            }
            // parse has no release, and reserves these as the newest one does
            if want.is_err() && got.is_ok() && ["apply", "tokenmatches", "ternary", "union", "minus", "uti-equals"].iter().any(|w| i.format.to_lowercase().contains(w)) {
                assert!(r.name().starts_with("10."));
                keys += 1;
            // the refusals differ where an old release has a key and the newest an operator or TERNARY
            } else if got != want && !(want.is_err() && got.is_err() && keys_there(&r.name(), &i.format.to_lowercase())) {
                failures.push(format!("{}: {:?}\n  one-shot {want:?}\n  compiled {got:?}", r.name(), i.format));
            }
        }
    }
    println!("{} inputs on {} releases: {evaluated} evaluated, {refused} refused", inputs.len(), releases().len());
    assert!(evaluated > 0 && refused > 0 && keys > 0);
    assert!(failures.is_empty(), "{} differ, first ones:\n{}", failures.len(), failures[..failures.len().min(10)].join("\n"));
}

fn named(release: &str) -> ReleaseRequest {
    ReleaseRequest::Named(release.to_string())
}

#[test]
fn a_compiled_predicate_says_what_it_was_compiled_from() {
    let arguments = [PredicateArgument::KeyPath("a".into()), PredicateArgument::Value(Value::Int(1))];
    let c = NSPredicate::predicate_with_format("%K == %@", &arguments, &named("27")).unwrap();
    let source = c.source().unwrap();
    assert_eq!((source.format.as_str(), source.arguments.as_slice(), &source.variables), ("%K == %@", &arguments[..], &None));
    assert_eq!(c.release(), moof::foundation::resolve_release(&named("27")).unwrap().0);
    assert!(c.warnings().is_empty());
}

// A word that isn't a key where somebody can have meant one has a warning, once for each way that it is written, also after a predicate was stored or made from a view.
#[test]
fn a_word_that_is_not_a_key_has_a_warning() {
    let words = |ws: &[moof::foundation::Warning]| {
        assert!(ws.iter().all(|w| w.code == "bare-word"), "{ws:?}");
        ws.iter().map(|w| w.args[0].1.clone()).collect::<Vec<_>>().join(" ")
    };
    let key = [PredicateArgument::KeyPath("size.first.true".into())];
    for (format, arguments, expected) in [
        ("size == 10", &[][..], "size"),
        ("Size == 10 AND size > 1 AND size < 3", &[], "Size size"),
        ("a.first == a.LAST", &[], "first LAST"),
        ("SUBQUERY(size, $x, $x.last == 1).@count == count:(FIRST)", &[], "size last FIRST"),
        ("a.true == a.yes OR a.false.no == NOT_A_WORD", &[], "true yes no false"),
        ("a.nil == a.NULL", &[], "nil NULL"),
        ("a.size[0] == a.nil[SIZE]", &[], "size nil"),
        ("a[SIZE] == a[FIRST] OR a[last] == a[nil] OR a[true] == a['size']", &[], ""),
        ("#size == a.#first OR a.#true == a.'nil' OR a.@count == #nil", &[], ""),
        ("%K == a.%K", &[key.clone(), key].concat(), ""),
        ("x == true OR x == NO OR x == nil OR SELF == a.SELF", &[], ""),
        ("$sizes == 'size' OR sizes == a.nilly", &[], ""),
    ] {
        for release in ["27.3", "10.4.11"] {
            let p = NSPredicate::predicate_with_format(format, arguments, &named(release)).unwrap();
            assert_eq!(words(p.warnings()), expected, "{format}");
            assert_eq!(words(&p.evaluate_detailed(&Value::Null, &Variables::new(), None).warnings), expected, "{format}");
            assert_eq!(NSPredicate::decode(&p.encode()).unwrap().warnings(), p.warnings(), "{format}");
            let built = NSPredicate::from_view(&p.view(), &named("27.3")).unwrap();
            // a view has the symbol or the constant, and not how it was written
            assert_eq!(words(built.warnings()).is_empty(), expected.is_empty(), "{format} from its view");
            assert_eq!(NSPredicate::decode(&built.encode()).unwrap().warnings(), built.warnings());
            assert_eq!(words(p.with_release(&named("10.9.5")).unwrap().warnings()), expected, "{format}");
        }
    }
    let message = |format: &str| NSPredicate::predicate_with_format(format, &[], &named("27.3")).unwrap().warnings()[0].message.clone();
    assert_eq!(
        message("Size == 1"),
        "Size isn't a key here in NSPredicate, which reads it as a symbol; write # before it, or use %K, for the key with that name"
    );
    assert_eq!(
        message("a.YES == 1"),
        "YES isn't a key here in NSPredicate, which reads it as a constant; write # before it, or use %K, for the key with that name"
    );
}

// The warning about the release chosen is known once compiled, and every evaluation repeats it once, before its own.
#[test]
fn creation_warnings_come_first_in_every_evaluation() {
    let format = r"'\u0061' == 'a' OR CAST(now(), 'NSString') == ''";
    let release = named("10.5.9");
    let c = NSPredicate::predicate_with_format(format, &[], &release).unwrap();
    let codes = |ws: &[moof::foundation::Warning]| ws.iter().map(|w| (w.code, w.args[0].1.clone())).collect::<Vec<_>>();
    let creation = vec![("release-not-recorded", "10.5.9".to_string())];
    assert_eq!(codes(c.warnings()), creation);
    let mut all = creation;
    all.push(("release-rule-unconfirmed", "a-dates-description-has-the-form-2001-01".to_string()));
    for _ in 0..2 {
        let e = c.evaluate_detailed(&Value::Null, &Variables::new(), None);
        assert_eq!(codes(&e.warnings), all);
        assert_eq!(
            e,
            parse_predicate(format).unwrap().evaluate(
                &Value::Null,
                &Variables::new(),
                &PredicateOptions {
                    release: release.clone(),
                    ..PredicateOptions::default()
                }
            )
        );
    }
}

#[test]
fn a_predicate_with_a_value_answers_it() {
    for value in [true, false] {
        let p = NSPredicate::predicate_with_value(value, &named("14.8.7")).unwrap();
        assert_eq!(p.evaluate_with_object(&Value::Null, &Variables::new()), Ok(value));
        assert_eq!(p.release(), moof::foundation::resolve_release(&named("14.8.7")).unwrap().0);
    }
    assert_eq!(NSPredicate::predicate_with_value(true, &named("nonsense")).unwrap_err().phase, "release");
}

// 10.4 substitutes the variables of each evaluation, so whether one is missing isn't decided when compiling.
#[test]
fn a_missing_variable_is_an_evaluation_error() {
    let c = NSPredicate::predicate_with_format("TRUEPREDICATE OR $x == 1", &[], &named("10.4.11")).unwrap();
    assert_eq!(c.evaluate_with_object(&Value::Null, &Variables::new()).unwrap_err().code, "release-raises");
    assert_eq!(c.evaluate_with_object(&Value::Null, &[("x".to_string(), Value::Int(1))].into()), Ok(true));
}

#[test]
fn compile_errors() {
    let error = |format: &str, release: &str| {
        let e = NSPredicate::predicate_with_format(format, &[], &named(release)).unwrap_err();
        (e.code, e.phase, e.position, e.warnings.iter().map(|w| w.code).collect::<Vec<_>>())
    };
    // the release is resolved before the format is parsed
    assert_eq!(error("a ==", "no"), ("release-invalid", "release", None, vec![]));
    assert_eq!(error("a ==", "27"), ("expected-value", "parse", Some(4), vec![]));
    assert_eq!(error("a ==", "10.5.9"), ("expected-value", "parse", Some(4), vec!["release-not-recorded"]));
    assert_eq!(error("a ==[c] 'x'", "10.5.9"), ("release-doesnt-parse", "parse", None, vec!["release-not-recorded"]));
}

/// one node seen by an observer: where it is, its result, and the values it compared
type Seen = (std::ops::Range<usize>, bool, Option<(Value, Value)>);

// Log is an observer that keeps the steps of an evaluation: the place of each node left, with its result and values.
#[derive(Default)]
struct Log(Vec<Seen>);

impl<'t> PredicateObserver<'t> for Log {
    fn leave(&mut self, node: PredicateNode<'t>, result: bool, _: Option<&PredicateEvaluationError>, values: Option<(&Value, &Value)>) {
        self.0.push((node.span(), result, values.map(|(l, r)| (l.clone(), r.clone()))));
    }
}

// Places is a host that answers each key path with where it is in the format.
struct Places;

impl PredicateHost for Places {
    fn key_path_at(&self, _: &Value, _: &str, span: std::ops::Range<usize>) -> Option<Result<Value, PredicateEvaluationError>> {
        Some(Ok(Value::Int(span.start as i64)))
    }
}

#[test]
fn a_compiled_predicate_is_observed_as_the_one_shot_path_is() {
    let format = "a == 0 AND (b == 1 OR SUBQUERY({1, 2}, $x, $x == 1).@count == 1) AND NOT c == TRUE";
    let p = NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::LatestStable).unwrap();
    let parsed = parse_predicate(format).unwrap();
    for host in [None, Some(&Places as &dyn PredicateHost)] {
        let options = PredicateOptions {
            release: ReleaseRequest::LatestStable,
            now: Some(now()),
            host,
            ..PredicateOptions::default()
        };
        let (mut want, mut got) = (Log::default(), Log::default());
        let one_shot = parsed.evaluate_observed(&Value::Null, &Variables::new(), &options, &mut want);
        let compiled = p.evaluate_observed(&Value::Null, &Variables::new(), Some(now()), host, &mut got);
        assert_eq!(compiled, one_shot);
        assert_eq!(got.0, want.0);
        assert!(got.0.len() > 5, "{:?}", got.0);
    }
}

#[test]
fn an_error_has_what_its_message_is_made_of() {
    let e = NSPredicate::predicate_with_format("a == 1 b", &[], &ReleaseRequest::LatestStable).unwrap_err();
    let parsed = parse_predicate("a == 1 b").unwrap_err();
    assert!(!parsed.args.is_empty());
    assert_eq!((e.code, e.args), (parsed.code, parsed.args));
}

#[test]
fn a_predicate_read_from_an_encoding_has_no_places() {
    let p = NSPredicate::predicate_with_format("a == 1 AND b == 2", &[], &ReleaseRequest::LatestStable).unwrap();
    let mut log = Log::default();
    NSPredicate::decode(&p.encode())
        .unwrap()
        .evaluate_observed(&Value::Null, &Variables::new(), Some(now()), None, &mut log);
    assert_eq!(log.0.len(), 3);
    assert!(log.0.iter().all(|(place, ..)| *place == (0..0)), "{:?}", log.0);
}

// NSPredicate takes a string for %K. The source keeps it as the key path it is, so the predicate is the one a KeyPath gives.
#[test]
fn a_string_fills_a_key_path_specifier() {
    let string = |s: &str| PredicateArgument::Value(Value::String(s.into()));
    let key = |s: &str| PredicateArgument::KeyPath(s.into());
    let format = "%K == %@ AND a == '%K' AND %%.x != %#K";
    let marked = NSPredicate::predicate_with_format(format, &[key("b.c"), string("d"), key("e")], &ReleaseRequest::LatestStable).unwrap();
    let plain = NSPredicate::predicate_with_format(format, &[string("b.c"), string("d"), string("e")], &ReleaseRequest::LatestStable).unwrap();
    assert_eq!(plain, marked);
    assert_eq!(plain.encode(), marked.encode());
}

// A null that fills a %@ is an NSNull to NSPredicate, which a nil that is written isn't. It is one in every way there is to evaluate the predicate.
#[test]
fn a_null_argument_is_not_a_nil() {
    let object = json!({"dictionary": {"s": {"set": [1, 2, 3]}, "n": {"set": [null, 1]}, "l": [1, 2], "o": {"dictionary": {"k": null}}}});
    let outcome = |answer: &str| {
        let answer: serde_json::Value = serde_json::from_str(answer).unwrap();
        answer["error"]["code"].as_str().map_or_else(|| answer["result"].to_string(), str::to_string)
    };
    for (format, want) in [
        ("s MINUS %@ == s", "set-operator-needs-collection"),
        ("s UNION %@ == s", "set-operator-needs-collection"),
        ("s INTERSECT (%@) == s", "set-operator-needs-collection"),
        ("s MINUS TERNARY(1 == 1, %@, nil) == s", "set-operator-needs-collection"),
        ("%@ UNION s == s", "set-operator-needs-collection"),
        ("s MINUS nil == s", "true"),
        ("s MINUS $nothing == s", "true"),
        ("s MINUS missing == s", "true"),
        ("l == l OR s MINUS %@ == s", "true"),
        ("nil == nil AND s MINUS TERNARY(1 == 1, nil, %@) == s", "true"),
        ("2 ** %@ == 1", "arithmetic-with-nil"),
        ("%@ ** 2 == 0", "arithmetic-with-nil"),
        ("2 ** nil == 1", "true"),
        ("($v := %@) == nil AND $v == nil", "true"),
        ("($v := nil) == nil", "assigned-nil"),
        ("CAST(%@, 'NSString') == '<null>'", "true"),
        ("CAST(nil, 'NSString') == nil", "true"),
        ("CAST(o.k, $string) == '<null>'", "true"),
        ("CAST(%@, $string) == '<null>'", "true"),
        ("CAST(noindex:(o.k), TERNARY(1 == 1, 'NSString', 'NSDate')) == '<null>'", "true"),
        ("CAST(o.missing, $string) == nil AND CAST(nil, $string) == nil AND CAST($nothing, $string) == nil", "true"),
        ("CAST(o.k, $nothing) == nil AND CAST(1, $string) == '1'", "true"),
        ("SUBQUERY(%@, $x, TRUEPREDICATE) == nil", "subquery-needs-collection"),
        ("SUBQUERY(noindex:(%@), $x, TRUEPREDICATE) == nil", "subquery-needs-collection"),
        ("SUBQUERY(TERNARY(1 == 1, %@, l), $x, TRUEPREDICATE) == nil", "subquery-needs-collection"),
        ("SUBQUERY(TERNARY(1 == 1, nil, %@), $x, TRUEPREDICATE) == nil", "true"),
        ("SUBQUERY(($v := %@), $x, TRUEPREDICATE) == nil", "subquery-needs-collection"),
        ("SUBQUERY(o.k, $x, TRUEPREDICATE) == nil", "subquery-needs-collection"),
        ("SUBQUERY(o.missing, $x, TRUEPREDICATE) == nil", "true"),
        ("SUBQUERY($nothing, $x, TRUEPREDICATE) == nil", "true"),
        ("FUNCTION(%@, 'valueForKey:', l) == nil", "true"),
        ("FUNCTION(%@, 'valueForKey:', l.@count) == nil", "true"),
        ("FUNCTION(o.k, 'valueForKey:', o.k) == nil", "true"),
        ("FUNCTION(%@, 'valueForKey:', {1}) == nil", "key-path-not-text"),
        ("FUNCTION(%@, 'valueForKey:', l[0]) == nil", "key-path-not-text"),
        ("FUNCTION(%@, 'valueForKey:', SELF) == nil", "key-path-not-text"),
        ("FUNCTION(%@, 'valueForKeyPath:', l) == nil", "key-path-not-text"),
        ("FUNCTION(o, 'valueForKey:', l) == nil", "key-path-not-text"),
        ("n[%@] == nil", "true"),
        ("l[%@] == nil", "subscript-by-key-path"),
        ("%@ == nil", "true"),
        ("(%@).a == nil", "true"),
        ("length:(%@) == 0", "function-needs-string"),
    ] {
        let arguments = vec![PredicateArgument::Value(Value::Null); format.matches("%@").count()];
        let given = vec![json!({"value": null}); arguments.len()];
        let once = json!({"format": format, "arguments": given, "object": object, "variables": {"nothing": null, "string": "NSString"}});
        assert_eq!(outcome(&evaluate_predicate_json(&once.to_string())), want, "{format}");
        let encoded = NSPredicate::predicate_with_format(format, &arguments, &ReleaseRequest::LatestStable).unwrap().encode();
        let compiled = json!({"compiled": encoded, "object": object, "variables": {"nothing": null, "string": "NSString"}});
        assert_eq!(outcome(&call_json("evaluate", &compiled.to_string())), want, "{format}, compiled");
        assert_eq!(NSPredicate::decode(&encoded).unwrap().encode(), encoded, "{format}");
    }
}

// CAST(x, nil) is x, and with a minus sign before it a constant is one too, in the predicate's text and parts as well.
#[test]
fn a_minus_before_a_cast_to_nil_makes_a_constant() {
    let compile = |format: &str| NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::LatestStable).unwrap();
    for (format, text, answer) in [
        ("-CAST(5, nil) == b", "-5 == b", true),
        ("-CAST(YES, nil) == -1", "-1 == -1", true),
        ("-(-CAST(CAST(5, nil), nil)) == b", "5 == b", false),
        ("CAST(CAST(5, nil), 'NSString') == '5'", "\"5\" == \"5\"", true),
        ("CAST(CAST(b, nil), 'NSString') == '-5'", "CAST(CAST(b, nil), \"NSString\") == \"-5\"", true),
    ] {
        let p = compile(format);
        assert_eq!((p.predicate_format(), p.predicate_format_warnings()), (text.to_string(), Vec::new()));
        assert!(p.is_equal(&compile(text)), "{format}");
        let object = Value::Dictionary([("b".to_string(), Value::Int(-5))].into());
        let made = NSPredicate::from_view(&p.view(), &ReleaseRequest::LatestStable).unwrap();
        for p in [&p, &made] {
            assert_eq!(p.evaluate_with_object(&object, &Variables::new()), Ok(answer), "{format}");
        }
    }
}
