//! Moving a compiled predicate to another release, and substituting its variables for good.

mod common;

#[cfg(not(debug_assertions))]
use common::{deepest, deepest_trees};
use common::{inputs, now};
use serde_json::{json, Value as J};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use moof::foundation::{Date, NSPredicate, PredicateArgument, PredicateCompileError, ReleaseRequest, Value, Variables};

// What each thread has allocated, and the most it had at once, so that a test can bound what a call builds on its way to refusing.
struct Counting;

thread_local! {
    static HELD: Cell<usize> = const { Cell::new(0) };
    static PEAK: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let held = HELD.get().wrapping_add(layout.size());
        HELD.set(held);
        PEAK.set(PEAK.get().max(held));
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        HELD.set(HELD.get().saturating_sub(layout.size()));
        System.dealloc(ptr, layout)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

// peak is the most f has allocated at once on this thread.
fn peak<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = HELD.get();
    PEAK.set(before);
    let out = f();
    (out, PEAK.get() - before)
}

// The deepest predicates need more than a test thread's stack in an unoptimized build.
fn with_large_stack(f: fn()) {
    std::thread::Builder::new().stack_size(16 << 20).spawn(f).unwrap().join().unwrap();
}

fn named(release: &str) -> ReleaseRequest {
    ReleaseRequest::Named(release.to_string())
}

fn compile_for(format: &str, release: &ReleaseRequest) -> NSPredicate {
    NSPredicate::predicate_with_format(format, &[], release).unwrap_or_else(|e| panic!("{}...: {e}", format.chars().take(60).collect::<String>()))
}

fn compile(format: &str) -> NSPredicate {
    compile_for(format, &named("27.3"))
}

fn variables<const N: usize>(of: [(&str, Value); N]) -> Variables {
    of.map(|(k, v)| (k.to_string(), v)).into()
}

fn substitute(p: &NSPredicate, v: &Variables) -> NSPredicate {
    p.predicate_with_substitution_variables(v).unwrap_or_else(|e| panic!("{e}: {:?}", p.source()))
}

fn codes(p: &NSPredicate) -> Vec<&'static str> {
    p.warnings().iter().map(|w| w.code).collect()
}

fn code(r: Result<NSPredicate, PredicateCompileError>) -> &'static str {
    r.map_or_else(|e| e.code, |_| "ok")
}

fn format_of(p: &NSPredicate) -> String {
    p.canonical_format().format
}

// sound checks that a predicate reads back from its encoding and from its canonical format.
fn sound(p: &NSPredicate) {
    let text = p.encode();
    let q = NSPredicate::decode(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(q.encode(), text);
    if p.source().is_some() {
        assert_eq!(q.warnings(), p.warnings(), "{text}");
    }
    let c = p.canonical_format();
    let again = NSPredicate::from_canonical(&c.format, &c.arguments, &named(&p.release().name())).unwrap_or_else(|e| panic!("{e}: {c:?}"));
    assert!(again.same_tree(p), "another tree: {c:?}");
}

#[test]
fn with_release_rederives_from_source() {
    let format = r"a == '\u0061'";
    let moved = compile(format).with_release(&named("10.4.11")).unwrap();
    let fresh = compile_for(format, &named("10.4.11"));
    assert_eq!(moved, fresh);
    assert_eq!(moved.warnings(), fresh.warnings());
    for a in ["a", "\0a", "\0"] {
        let object = Value::Dictionary(variables([("a", Value::String(a.into()))]));
        assert_eq!(moved.evaluate_detailed(&object, &Variables::new(), None), fresh.evaluate_detailed(&object, &Variables::new(), None));
    }
    // and back again, which only the source allows
    assert_eq!(moved.with_release(&named("27.3")).unwrap(), compile(format));
}

#[test]
fn with_release_can_fail() {
    let e = compile("a ==[c] 'x'").with_release(&named("10.4.11")).unwrap_err();
    assert_eq!((e.code, e.phase), ("release-doesnt-parse", "parse"));
    assert_eq!(code(compile("a == 1").with_release(&named("no"))), "release-invalid");
}

// A predicate without a source keeps its tree, old readings and all, and takes the new release's warnings.
#[test]
fn with_release_without_a_source_validates_the_tree() {
    let sourceless = |p: &NSPredicate| {
        let mut j: J = serde_json::from_str(&p.encode()).unwrap();
        j["source"] = J::Null;
        NSPredicate::decode(&j.to_string()).unwrap()
    };
    let old = sourceless(&compile_for(r"a == '\u0061'", &named("10.4.11")));
    let moved = old.with_release(&named("27.3")).unwrap();
    assert!(moved.same_tree(&old) && !moved.same_tree(&compile(r"a == '\u0061'")));
    assert_eq!((moved.release().macos, moved.source(), codes(&moved)), ("27.3", None, vec![]));
    assert_eq!(codes(&old.with_release(&named("10.5.9")).unwrap()), ["release-not-recorded"]);
    assert_eq!(
        moved.with_release(&ReleaseRequest::LatestStable).unwrap().release(),
        compile_for("a == 1", &ReleaseRequest::LatestStable).release()
    );
    let e = sourceless(&compile("uppercase:(a) == 'A'")).with_release(&named("10.4.11")).unwrap_err();
    assert_eq!(e.code, "release-doesnt-parse");
}

#[test]
fn substitution_replaces_variables() {
    let p = compile("$a == 1 AND SUBQUERY(xs, $x, $x == $a).@count > 0");
    let q = substitute(&p, &variables([("a", Value::Int(1)), ("x", Value::Int(7))]));
    assert_eq!(format_of(&q), "1 == 1 AND SUBQUERY(xs, $x, $x == 1).@count > 0");
    assert_eq!(q.source().unwrap().variables, Some(variables([("a", Value::Int(1))])));
    assert_eq!(q.source().unwrap().format, p.source().unwrap().format);
    assert_eq!(codes(&q), Vec::<&str>::new());
    // the predicate substituted into is as it was
    assert_eq!(p, compile("$a == 1 AND SUBQUERY(xs, $x, $x == $a).@count > 0"));
    sound(&q);
}

// A SUBQUERY binds its variable in its predicate alone: the name in its collection, or anywhere else, is free.
#[test]
fn only_free_variables_are_replaced() {
    for (format, want) in [
        ("SUBQUERY($x, $x, $x == 1).@count == $x", "SUBQUERY(7, $x, $x == 1).@count == 7"),
        (
            "SUBQUERY(a, $y, SUBQUERY($y, $x, $x == $y).@count == $x).@count == 0",
            "SUBQUERY(a, $y, SUBQUERY($y, $x, $x == $y).@count == 7).@count == 0",
        ),
        (
            "SUBQUERY(a, $x, SUBQUERY($x, $x, $x == 1).@count == $x).@count == $x",
            "SUBQUERY(a, $x, SUBQUERY($x, $x, $x == 1).@count == $x).@count == 7",
        ),
    ] {
        let q = substitute(&compile(format), &variables([("x", Value::Int(7))]));
        assert_eq!(format_of(&q), want);
        assert_eq!(codes(&q), Vec::<&str>::new(), "{format}");
        sound(&q);
    }
}

#[test]
fn substitution_keeps_missing() {
    let p = compile("$a == $b");
    let q = substitute(&p, &variables([("a", Value::Int(1))]));
    assert_eq!((format_of(&q), codes(&q)), ("1 == $b".to_string(), vec![]));
    assert_eq!(q.evaluate_with_object(&Value::Null, &Variables::new()).unwrap_err().code, "variable-not-bound");
    assert_eq!(q.evaluate_detailed(&Value::Null, &variables([("b", Value::Int(1))]), None).warnings, q.warnings());
    sound(&q);
    let none = substitute(&p, &Variables::new());
    assert_eq!(none.source().unwrap().variables, Some(Variables::new()));
    assert!(none.same_tree(&p) && none != p);
    sound(&none);
    let all = substitute(&q, &variables([("b", Value::Int(2))]));
    assert_eq!(format_of(&all), "1 == 2");
    assert_eq!(all.source().unwrap().variables, Some(variables([("a", Value::Int(1)), ("b", Value::Int(2))])));
    // a name already bound isn't in the tree any more, so the first binding stays
    let twice = substitute(&q, &variables([("a", Value::Int(9)), ("b", Value::Int(2))]));
    assert_eq!(twice, all);
    let nothing = substitute(&compile("a == 1"), &variables([("a", Value::Int(1))]));
    assert_eq!((nothing.source().unwrap().variables.clone(), codes(&nothing)), (Some(Variables::new()), vec![]));
}

// 10.4 raises for a variable without a value, though not for one in a SUBQUERY, which it leaves alone.
#[test]
fn a_missing_variable_is_refused_by_10_4() {
    let one = variables([("a", Value::Int(1))]);
    for format in ["$a == $b", "FALSEPREDICATE AND $b == 1", "$a == $b AND $c == 1"] {
        let e = compile_for(format, &named("10.4.11")).predicate_with_substitution_variables(&one).unwrap_err();
        assert_eq!((e.code, e.phase), ("variable-not-bound", "request"));
        assert!(e.message.starts_with("$b "), "{}", e.message);
        assert_eq!(code(substitute(&compile(format), &one).with_release(&named("10.4.11"))), "variable-not-bound");
        sound(&substitute(&compile_for(format, &named("10.5.8")), &one));
    }
    sound(&substitute(&compile_for("SUBQUERY(l, $x, $x == $b).@count == $a", &named("10.4.11")), &one));
}

// 10.4 has an NSNull for a null that is filled in, and this library a nil.
#[test]
fn a_null_on_10_4_has_a_warning() {
    let null = variables([("a", Value::Null)]);
    let format = "$a == b AND $c == 1";
    let old = substitute(&compile_for("$a == b", &named("10.4.5")), &null);
    assert_eq!(codes(&old), ["release-older-than-recordings", UNCONFIRMED]);
    assert_eq!(codes(&substitute(&old, &Variables::new())), ["release-older-than-recordings", UNCONFIRMED]);
    assert_eq!(old.evaluate_detailed(&Value::Dictionary(Variables::new()), &Variables::new(), None).warnings, old.warnings());
    sound(&old);
    let new = old.with_release(&named("27.3")).unwrap();
    assert_eq!(codes(&new), Vec::<&str>::new());
    assert_eq!(codes(&new.with_release(&named("10.4.11")).unwrap()), [UNCONFIRMED]);
    assert_eq!(codes(&substitute(&compile_for(format, &named("10.5.8")), &null)), Vec::<&str>::new());
}

// Without a source there is nowhere to record a substitution, so only the call that wrote a null says so.
#[test]
fn a_predicate_without_a_source_stays_without_one() {
    let mut j: J = serde_json::from_str(&compile_for("$a == $b", &named("10.4.11")).encode()).unwrap();
    j["source"] = J::Null;
    let p = NSPredicate::decode(&j.to_string()).unwrap();
    let q = substitute(&p, &variables([("a", Value::Int(1)), ("b", Value::Null)]));
    assert_eq!((format_of(&q), q.source(), codes(&q)), ("1 == nil".to_string(), None, vec![UNCONFIRMED]));
    assert_eq!(codes(&NSPredicate::decode(&q.encode()).unwrap()), Vec::<&str>::new());
    sound(&q);
}

#[test]
fn release_after_substitution_keeps_variables() {
    let one = variables([("a", Value::Int(1))]);
    let q = substitute(&compile("$a == n AND $b == 2"), &one);
    let moved = q.with_release(&named("10.6.8")).unwrap();
    assert_eq!(format_of(&moved), "1 == n AND $b == 2");
    assert_eq!(moved.source().unwrap().variables, Some(one));
    assert_eq!(moved.release().macos, "10.6.8");
    sound(&moved);
    // a substituted string isn't read again as a literal of the old release
    let text = Value::String(r"\u0061".into());
    let moved = substitute(&compile("$s == s"), &variables([("s", text.clone())])).with_release(&named("10.4.11")).unwrap();
    assert_eq!(moved.canonical_format().format, r#""\\u0061" == s"#);
    sound(&moved);
}

#[test]
fn decode_compares_the_substituted_tree() {
    let q = substitute(&compile("$a == n"), &variables([("a", Value::Int(1))]));
    let forged = |change: J| {
        let mut j: J = serde_json::from_str(&q.encode()).unwrap();
        j["source"]["variables"] = change;
        code(NSPredicate::decode(&j.to_string()))
    };
    assert_eq!(forged(json!({"a": 1})), "ok");
    assert_eq!(forged(json!({"a": 2})), "compiled-source-mismatch");
    assert_eq!(forged(json!({})), "compiled-source-mismatch");
    assert_eq!(forged(J::Null), "compiled-source-mismatch");
    // a binding that replaced nothing is never recorded
    assert_eq!(forged(json!({"a": 1, "z": 1})), "compiled-source-mismatch");
}

// values are of every type, with those that the parser or a release treats as their own.
fn values() -> Vec<Value> {
    let mut v = vec![Value::Null, Value::Bool(true), Value::Bool(false), Value::Int(0), Value::Int(3), Value::Int(-1), Value::Int(i64::MIN)];
    v.extend([0.0, -0.0, 2.5, -2.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY].map(Value::Real));
    v.extend(["", "a", "NSNumber", r"\u0061 0x10000000000000000", "a\0b"].map(|s| Value::String(s.into())));
    v.extend([Value::Date(Date::from_nanoseconds(-1)), Value::Data(vec![0]), Value::Array(vec![Value::Int(1), Value::Null])]);
    v.push(Value::Dictionary(variables([("k", Value::Int(-1)), ("e5", Value::Int(2))])));
    v
}

// The substituted tree is the one the parser makes with %@ and the value where the variable stood, but that a minus sign and a CAST stay what they are, where the parser makes one constant of them and their own.
#[test]
fn a_value_goes_where_the_variable_was() {
    let formats = [
        ("$x == a", "%@ == a"),
        ("-$x == a", "0 - %@ == a"),
        ("- -$x == a", "-(0 - %@) == a"),
        ("-($x) == -(-($x))", "0 - %@ == -(0 - %@)"),
        ("-$x[0] == a", "(0 - %@)[0] == a"),
        ("-$x.k == $x.e5", "(0 - %@).k == %@.e5"),
        ("-($x.k) == $x[FIRST]", "-(%@.k) == %@[FIRST]"),
        ("a - -$x == $x - $x ** -$x", "a - (0 - %@) == %@ - %@ ** (0 - %@)"),
        ("a IN {$x, -$x}", "a IN {%@, 0 - %@}"),
        ("$x BETWEEN {-$x, $x}", "%@ BETWEEN {0 - %@, %@}"),
        ("abs:(-$x) == sum:($x)", "abs:(0 - %@) == sum:(%@)"),
        ("CAST($x, 'NSNumber') == 1", "castObject:toType:(%@, 'NSNumber') == 1"),
        ("-CAST($x, 'NSNumber') == a", "-castObject:toType:(%@, 'NSNumber') == a"),
        ("CAST(CAST($x, 'NSNumber'), 'NSString') == a", "CAST(castObject:toType:(%@, 'NSNumber'), 'NSString') == a"),
        ("CAST('1', $x) == 1", "castObject:toType:('1', %@) == 1"),
        ("CAST(a, $x) == 1", "CAST(a, %@) == 1"),
        ("FUNCTION($x, 'uppercase') == 'A'", "FUNCTION(%@, 'uppercase') == 'A'"),
        ("SUBQUERY($x, $y, $y == -$x).@count == 0", "SUBQUERY(%@, $y, $y == 0 - %@).@count == 0"),
        ("ANY $x == $x AND NOT $x LIKE[c] $x", "ANY %@ == %@ AND NOT %@ LIKE[c] %@"),
    ];
    for release in [named("27.3"), named("10.4.11"), named("10.5.8")] {
        for (format, with_arguments) in formats {
            let p = NSPredicate::predicate_with_format(format, &[], &release);
            for v in values() {
                let arguments = vec![PredicateArgument::Value(v.clone()); with_arguments.matches("%@").count()];
                let want = NSPredicate::predicate_with_format(with_arguments, &arguments, &release);
                let Ok(p) = &p else {
                    assert_eq!(p.as_ref().unwrap_err().code, want.unwrap_err().code, "{format}");
                    continue;
                };
                match p.predicate_with_substitution_variables(&variables([("x", v.clone())])) {
                    Ok(q) => {
                        let stays = format.starts_with("SUBQUERY") && release != named("27.3");
                        let want = if stays { p } else { &want.unwrap_or_else(|e| panic!("{e}: {format} with {v:?}")) };
                        assert!(q.same_tree(want), "{format} with {v:?}: {} and {}", format_of(&q), format_of(want));
                        // as text, where a NaN is one
                        assert_eq!(format!("{:?}", q.view()), format!("{:?}", want.view()), "{format} with {v:?}");
                        sound(&q);
                    }
                    // the nil of a variable is NSNull there
                    Err(e) => assert!(e.code == CHANGES && release == named("10.4.11") && v == Value::Null, "{format} with {v:?} on {release:?}: {e}"),
                }
            }
        }
    }
}

// keeps_in_subqueries says whether a release leaves the variables in a SUBQUERY, so that they have to be passed again.
fn keeps_in_subqueries(release: &str) -> bool {
    ["10.4", "10.5", "10.6"].iter().any(|r| release.starts_with(r))
}

#[test]
fn substitution_keeps_meaning_on_every_fixture() {
    with_large_stack(|| {
        for release in ["27.2.1", "10.7.5", "10.6.8", "10.4.11"] {
            let (mut substituted, mut refused) = (0, 0);
            for i in inputs().iter().filter(|i| !i.variables.is_empty()) {
                let Ok(p) = NSPredicate::predicate_with_format(&i.format, &i.arguments, &named(release)) else {
                    continue;
                };
                let want = p.evaluate_detailed(&i.object, &i.variables, Some(now()));
                match p.predicate_with_substitution_variables(&i.variables) {
                    Ok(q) => {
                        substituted += 1;
                        sound(&q);
                        let again = if keeps_in_subqueries(release) { &i.variables } else { &Variables::new() };
                        assert_eq!(q.evaluate_detailed(&i.object, again, Some(now())).outcome, want.outcome, "{} on {release}", i.format);
                    }
                    Err(e) => {
                        refused += 1;
                        let missing = e.code == "variable-not-bound" && want.outcome.as_ref().is_err_and(|e| e.code == "release-raises");
                        let null = e.code == CHANGES && i.variables.values().any(|v| *v == Value::Null);
                        assert!(release == "10.4.11" && (missing || null), "{} on {release}: {e}, and {want:?}", i.format);
                    }
                }
            }
            assert!(
                substituted > 100 && (refused > 0) == (release == "10.4.11"),
                "{substituted} substituted and {refused} refused for {release}"
            );
        }
    });
}

const CHANGES: &str = "substitution-changes-answer";
const UNCONFIRMED: &str = "substitution-unconfirmed";

fn answer(p: &NSPredicate, v: &Variables) -> Result<bool, &'static str> {
    p.evaluate_with_object(&Value::Null, v).map_err(|e| e.code)
}

// refuses checks that substituting is refused for the variable named.
fn refuses(format: &str, release: &str, v: &Variables, name: &str) {
    let e = compile_for(format, &named(release)).predicate_with_substitution_variables(v).expect_err(format);
    assert_eq!((e.code, e.phase, e.position), (CHANGES, "request", None), "{format}");
    assert!(e.message.contains(&format!("${name} ")), "{format}: {}", e.message);
}

// keeps checks that the predicate answers without the variables what it answers with them.
fn keeps(format: &str, release: &str, v: &Variables) {
    let p = compile_for(format, &named(release));
    let q = substitute(&p, v);
    assert_eq!(answer(&q, &Variables::new()), answer(&p, v), "{format} on {release}");
    sound(&q);
}

// NSPredicate negates a constant boolean while it parses, and raises for one that a variable had.
#[test]
fn a_boolean_after_a_minus_sign_goes_on_raising() {
    let v = variables([("a", Value::Bool(true)), ("b", Value::Bool(false)), ("c", Value::String("NSNumber".into())), ("n", Value::Int(1))]);
    for release in ["27.3", "10.4.11"] {
        for format in [
            "-$b == 0",
            "- -$b == 0",
            "-(($b)) == 0",
            "-CAST($b, 'NSNumber') == 0",
            "-CAST(TRUE, $c) == -1",
            "$n == -$b AND -$a == -1",
        ] {
            // 13 and before don't cast a boolean to a number
            if release == "27.3" || !format.contains("CAST") {
                assert_eq!(
                    answer(&substitute(&compile_for(format, &named(release)), &v), &Variables::new()),
                    Err("arithmetic-boolean"),
                    "{format} on {release}"
                );
            }
            keeps(format, release, &v);
        }
        for format in [
            "-TRUE == -1 AND -$n == -1",
            "FALSEPREDICATE AND -$a == -1",
            "$a == -$n",
            "SUBQUERY({1}, $a, -$a == -1).@count == 1",
            "-CAST($a, 'NSString') == 1",
            "-($a.k) == 1",
        ] {
            keeps(format, release, &v);
        }
    }
}

// 10.4 has NSNull for the nil of a variable, and nil for one that is written.
#[test]
fn a_nil_is_not_substituted_where_10_4_reads_it_as_nsnull() {
    let v = variables([("x", Value::Null), ("n", Value::Int(1))]);
    for format in [
        "$x.k == nil",
        "$x.k.@max == nil",
        "$x[0] == nil",
        "$n + $x == 1",
        "$x ** 2 == 0",
        "-$x == 0",
        "CAST($x, 'NSString') == 'a'",
        "a == 1 OR $x.k == nil",
    ] {
        refuses(format, "10.4.11", &v, "x");
        assert_ne!(code(compile(format).predicate_with_substitution_variables(&v)), CHANGES, "{format}");
    }
    assert_eq!(answer(&compile_for("$x.k.l.@max == nil", &named("10.4.11")), &v), Ok(true));
    for format in ["$x == nil", "$n + 1 == 2 AND $x == $x", "$x IN {1, 2}", "SUBQUERY({1}, $x, $x.k == 1).@count == 0"] {
        keeps(format, "10.4.11", &v);
    }
}

// Up to 10.6 a SUBQUERY keeps its variables, so each release a predicate moves to replaces what it replaces.
#[test]
fn a_subquery_keeps_its_variables_up_to_10_6() {
    let v = variables([("c", Value::Array(vec![Value::Int(1)])), ("n", Value::Int(1)), ("z", Value::Int(1))]);
    let format = "SUBQUERY($c, $y, $y == $n).@count == $n";
    let (kept, replaced) = ("SUBQUERY($c, $y, $y == $n).@count == 1", "SUBQUERY(%@, $y, $y == 1).@count == 1");
    for (release, want) in [("10.4.11", kept), ("10.5.8", kept), ("10.6.8", kept), ("10.7.5", replaced), ("27.3", replaced)] {
        let q = substitute(&compile_for(format, &named(release)), &v);
        assert_eq!((format_of(&q).as_str(), codes(&q)), (want, vec![]), "{release}");
        let recorded = &q.source().unwrap().variables;
        assert_eq!(recorded.as_ref().unwrap().keys().collect::<Vec<_>>(), ["c", "n"], "{release}");
        sound(&q);
        for (other, want) in [("10.6.8", kept), ("27.3", replaced), ("10.4.11", kept)] {
            let moved = q.with_release(&named(other)).unwrap();
            assert_eq!(format_of(&moved), want, "from {release} to {other}");
            assert_eq!(moved, substitute(&compile_for(format, &named(other)), &v));
        }
    }
    // the first value given for a name is the one that is filled in, as where it was filled in at once
    let old = substitute(&substitute(&compile_for(format, &named("10.6.8")), &v), &variables([("n", Value::Int(7))]));
    assert_eq!(old.source().unwrap().variables.as_ref().unwrap()["n"], Value::Int(1));

    let old = substitute(&compile_for(format, &named("10.6.8")), &v);
    assert_eq!(answer(&old, &Variables::new()), Err("variable-not-bound"));
    assert_eq!(answer(&old, &v), Ok(true));
    // 10.4 has no variables for a SUBQUERY but its own
    let old = compile_for("SUBQUERY({1}, $y, $y == $n).@count == 1", &named("10.4.11"));
    assert_eq!((answer(&old, &v), answer(&substitute(&old, &v), &v)), (Err("release-raises"), Err("release-raises")));
    assert_eq!(answer(&compile_for("SUBQUERY({}, $y, $y == $n).@count == 0", &named("10.4.11")), &Variables::new()), Ok(true));
}

#[test]
fn decode_refuses_what_substitution_refuses() {
    let mut j: J = serde_json::from_str(&compile_for("$b.k == 1", &named("10.4.11")).encode()).unwrap();
    j["source"]["variables"] = json!({ "b": null });
    assert_eq!(code(NSPredicate::decode(&j.to_string())), CHANGES);
}

// macOS 13 casts no number to a number: it refuses a constant as it parses, and raises for one that a variable had.
#[test]
fn a_cast_of_a_variable_isnt_one_of_a_constant() {
    let one = variables([("n", Value::Int(1))]);
    let p = compile_for("CAST($n, 'NSNumber') == 1", &named("13.7.4"));
    assert_eq!((answer(&p, &one), answer(&substitute(&p, &one), &Variables::new())), (Err("cast-impossible"), Err("cast-impossible")));
    assert_eq!(code(NSPredicate::predicate_with_format("CAST(1, 'NSNumber') == 1", &[], &named("13.7.4"))), "release-doesnt-parse");
}

const MIB: usize = 1 << 20;

fn uses(n: usize) -> String {
    vec!["a == $x"; n].join(" OR ")
}

fn large() -> Variables {
    variables([("x", Value::String("s".repeat(MIB)))])
}

// An encoding holds a constant in its tree and again in its canonical format, so a value used often is refused before it is copied.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow unoptimized: runs in the release run of tools/check-all.sh")]
fn substitution_is_bounded_in_size() {
    let fits = substitute(&compile(&uses(7)), &large());
    assert!(fits.encode().len() > 14 * MIB);
    sound(&fits);
    // one more use is just too long, which only the encoding itself shows
    assert!(too_large(compile(&uses(8)).predicate_with_substitution_variables(&large())) > 17 * MIB);
    // far too long is refused before anything is built, whether by a long value or one long in every place
    let many = variables([("x", Value::Array(vec![Value::Null; 100_000]))]);
    for (n, v) in [(4000, large()), (100, many)] {
        let p = compile(&uses(n));
        let (r, most) = peak(|| p.predicate_with_substitution_variables(&v));
        assert!(too_large(r) > 16 * MIB);
        assert!(most < 32 * MIB, "{n} uses took {} MiB", most / MIB);
    }
}

// Substituting in steps gives what substituting at once does, so what is made in steps decodes.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow unoptimized: runs in the release run of tools/check-all.sh")]
fn substitution_in_steps_decodes_at_the_limit() {
    let half = || Value::String("s".repeat(MIB / 2));
    let p = compile(&format!("-$n == 1 AND ({})", ["a == $x OR a == $y"; 7].join(" OR ")));
    let steps = substitute(
        &substitute(&substitute(&p, &variables([("n", Value::Int(-1))])), &variables([("x", half())])),
        &variables([("y", half())]),
    );
    sound(&steps);
    assert_eq!(steps, substitute(&p, &variables([("n", Value::Int(-1)), ("x", half()), ("y", half())])));
}

// too_large is the length a compiled-too-large refusal states.
fn too_large(r: Result<NSPredicate, PredicateCompileError>) -> usize {
    let e = r.expect_err("it fits");
    assert_eq!((e.code, e.phase), ("compiled-too-large", "request"), "{}", e.message);
    let stated = e
        .message
        .strip_prefix("this compiled predicate is ")
        .and_then(|m| m.split_once(" bytes long"))
        .map(|m| m.0.trim_start_matches("at least "));
    stated.and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{}", e.message))
}

// A number under a minus sign is written as it is once negated, so only the encoding says how long the result is, and steps, all at once, decoding and moving agree at the last byte.
fn negated_uses_agree_at_the_limit(n: Value) {
    let p = compile(&format!("$s IN {{{}}}", vec!["-$n"; 2_000].join(", ")));
    let s = |len: usize| variables([("s", Value::String("s".repeat(len)))]);
    let n = variables([("n", n)]);
    let negated = substitute(&p, &n);
    // the value is in the nodes, the canonical format and the source
    let empty = substitute(&negated, &s(0)).encode().len();
    let fits = (16 * MIB - empty) / 3;
    let at_once = |len| p.predicate_with_substitution_variables(&[s(len), n.clone()].into_iter().flatten().collect());
    let q = substitute(&negated, &s(fits));
    let text = q.encode();
    assert_eq!(text.len(), empty + 3 * fits);
    assert_eq!(at_once(fits).unwrap().encode(), text);
    assert_eq!(NSPredicate::decode(&text).unwrap().encode(), text);
    assert_eq!(q.with_release(&named("27.3")).unwrap().encode(), text);
    for r in [negated.predicate_with_substitution_variables(&s(fits + 1)), at_once(fits + 1)] {
        assert_eq!(too_large(r), empty + 3 * (fits + 1));
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow unoptimized: runs in the release run of tools/check-all.sh")]
fn a_negated_zero_agrees_at_the_limit() {
    negated_uses_agree_at_the_limit(Value::Real(-0.0));
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow unoptimized: runs in the release run of tools/check-all.sh")]
fn a_negated_integer_agrees_at_the_limit() {
    negated_uses_agree_at_the_limit(Value::Int(-1));
}

// Constants that the predicate already has take what they take: a long list of numbers or strings that fits is not refused.
fn fits_with_a_list(items: &[String]) {
    let q = substitute(&compile(&format!("a IN {{{}}} AND b == $x", items.join(","))), &variables([("x", Value::Int(1))]));
    let text = q.encode();
    assert!(text.len() < 16 * MIB);
    NSPredicate::decode(&text).unwrap();
}

#[test]
fn a_long_list_of_numbers_that_fits_is_not_refused() {
    fits_with_a_list(&vec!["1".to_string(); 131_000]);
}

#[test]
fn a_long_list_of_strings_that_fits_is_not_refused() {
    let uuids: Vec<String> = (0..60_000).map(|i| format!("'{i:08x}-0000-4000-8000-{i:012x}'")).collect();
    fits_with_a_list(&uuids);
}

// Minus signs that stay, as before a string, are nodes of their own and count.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow unoptimized: runs in the release run of tools/check-all.sh")]
fn minus_signs_that_stay_are_counted() {
    let p = compile(&format!("a IN {{{}}}", vec![format!("{}$x", "-".repeat(100)); 10_000].join(",")));
    let length = too_large(p.predicate_with_substitution_variables(&variables([("x", Value::String("s".into()))])));
    assert!((20_000_000..25_000_000).contains(&length), "{length}");
}

// What compiling makes too long to read back, moving and substituting don't hand on.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow unoptimized: runs in the release run of tools/check-all.sh")]
fn a_result_too_long_to_read_back_is_refused() {
    let p = NSPredicate::predicate_with_format("a == %@", &[PredicateArgument::Value(Value::String("s".repeat(6 * MIB)))], &named("27.3")).unwrap();
    let length = p.encode().len();
    assert!(length > 16 * MIB);
    for r in [p.with_release(&named("27.3")), p.predicate_with_substitution_variables(&Variables::new())] {
        // a substitution also records that there was one
        assert!(too_large(r).abs_diff(length) < 100);
    }
}

// Both refusals for length carry the creation warnings, as the other refusals do, and nothing about the result that wasn't made.
#[test]
fn a_refusal_for_length_has_the_creation_warnings() {
    let value = Value::String("s".repeat(6 * MIB));
    let release = named("99");
    // refused before the result is built
    let many = NSPredicate::predicate_with_format(&uses(4000), &[], &release).unwrap();
    // refused once the result is measured, with a variable left in it
    let long = NSPredicate::predicate_with_format("a == %@ AND b == $y", &[PredicateArgument::Value(value.clone())], &release).unwrap();
    for (p, v) in [(many, variables([("x", value)])), (long, Variables::new())] {
        let e = p.predicate_with_substitution_variables(&v).unwrap_err();
        assert_eq!(e.code, "compiled-too-large");
        assert_eq!(e.warnings.iter().map(|w| w.code).collect::<Vec<_>>(), ["release-not-recorded"]);
    }
}

// A source small enough to read can name a large value for many places.
#[test]
fn decode_is_bounded_in_size() {
    let mut j: J = serde_json::from_str(&compile(&uses(4000)).encode()).unwrap();
    j["source"]["variables"] = json!({ "x": "s".repeat(MIB) });
    let text = j.to_string();
    let (r, most) = peak(|| NSPredicate::decode(&text));
    assert_eq!(code(r), "compiled-too-large");
    assert!(most < 32 * MIB, "it took {} MiB", most / MIB);
}

#[test]
fn rebinding_every_fixture_is_sound() {
    with_large_stack(|| {
        for i in &inputs() {
            let Ok(p) = NSPredicate::predicate_with_format(&i.format, &i.arguments, &ReleaseRequest::LatestStable) else {
                continue;
            };
            let q = match p.predicate_with_substitution_variables(&i.variables) {
                Ok(q) => q,
                Err(e) => {
                    assert_eq!(e.code, CHANGES, "{}", i.format);
                    continue;
                }
            };
            for release in [named("10.4.11"), named("10.5.8")] {
                let fresh = NSPredicate::predicate_with_format(&i.format, &i.arguments, &release);
                match q.with_release(&release) {
                    Ok(moved) => assert_eq!(moved, substitute(&fresh.unwrap(), &i.variables), "{}", i.format),
                    Err(e) => assert_eq!(e.code, fresh.and_then(|f| f.predicate_with_substitution_variables(&i.variables)).unwrap_err().code, "{}", i.format),
                }
            }
        }
    });
}

// The deepest predicates are substituted into and moved on a 1 MB stack in an optimized build (tools/stack-probe.sh measures how little is enough).
#[cfg(not(debug_assertions))]
#[test]
fn deepest_rebinds_1_mb() {
    let kb: usize = std::env::var("NSP_STACK_KB").ok().and_then(|s| s.parse().ok()).unwrap_or(1024);
    let run = || {
        let mut formats = [deepest(), deepest_trees()].concat();
        formats.push(format!("{}a == -$v", "NOT ".repeat(254)));
        formats.push(format!("a == {}$v{}", "SUBQUERY(".repeat(60), ", $y, TRUEPREDICATE)".repeat(60)));
        let v = variables([("v", Value::Int(1))]);
        for format in &formats {
            substitute(&compile(format), &v).with_release(&named("10.9")).unwrap();
        }
    };
    std::thread::Builder::new().stack_size(kb << 10).spawn(run).unwrap().join().unwrap();
}
