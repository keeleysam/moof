//! Comparing compiled predicates: strict equality and hashing, the tree alone, Apple's looser isEqual, and the keys the encoding carries for all three.

use serde_json::{json, Value as J};
use sha2::{Digest, Sha256};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use moof::call_json;
use moof::foundation::{Date, NSPredicate, PredicateArgument, ReleaseRequest, Set, Value};

fn compile_on(format: &str, arguments: &[PredicateArgument], release: &ReleaseRequest) -> NSPredicate {
    NSPredicate::predicate_with_format(format, arguments, release).unwrap_or_else(|e| panic!("{format}: {e}"))
}

fn compile(format: &str) -> NSPredicate {
    compile_on(format, &[], &ReleaseRequest::LatestStable)
}

// with compiles a comparison of x to a constant, so that predicates differ by the constant alone.
fn with(value: Value) -> NSPredicate {
    compile_on("x == %@", &[PredicateArgument::Value(value)], &ReleaseRequest::LatestStable)
}

fn named(release: &str) -> ReleaseRequest {
    ReleaseRequest::Named(release.to_string())
}

fn hash(p: &NSPredicate) -> u64 {
    let mut h = DefaultHasher::new();
    p.hash(&mut h);
    h.finish()
}

fn sha(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn derived(p: &NSPredicate) -> J {
    serde_json::from_str::<J>(&p.encode()).unwrap()["derived"].take()
}

fn array(v: Value) -> Value {
    Value::Array(vec![v])
}

fn dictionary(v: Value) -> Value {
    Value::Dictionary([("k".to_string(), v)].into())
}

#[test]
fn strict_distinguishes_types() {
    let (whole, real) = (compile("x / 7 == 1"), compile("x / 7.0 == 1"));
    assert!(whole != real);
    assert_ne!(whole.strict_hash(), real.strict_hash());
    assert!(!whole.same_tree(&real));
    for (a, b) in [(Value::Int(1), Value::Real(1.0)), (Value::Int(1), Value::Bool(true)), (Value::Int(1), Value::String("1".into()))] {
        assert!(with(a.clone()) != with(b.clone()), "{a:?} and {b:?}");
    }
    assert!(compile("x / 7 == 1") == whole);
}

#[test]
fn release_and_source_are_identity() {
    let (new, old) = (compile_on("a == 1", &[], &named("27.3")), compile_on("a == 1", &[], &named("10.6.8")));
    assert!(new != old);
    assert_ne!(new.strict_key(), old.strict_key());
    assert!(new.same_tree(&old));
    assert_eq!(new.tree_key(), old.tree_key());
    assert!(new.is_equal(&old));

    let (spaced, tight) = (compile("a == 1"), compile("a==1"));
    assert!(spaced != tight);
    assert!(spaced.same_tree(&tight));
}

#[test]
fn reals_bitwise() {
    let (plus, minus) = (with(Value::Real(0.0)), with(Value::Real(-0.0)));
    assert!(plus != minus);
    assert!(!plus.same_tree(&minus));
    let (a, b) = (with(Value::Real(f64::NAN)), with(Value::Real(-f64::NAN)));
    assert!(a == b);
    assert_eq!(hash(&a), hash(&b));
    assert!(a.same_tree(&b));
}

#[test]
fn equal_predicates_hash_equally() {
    let p = compile("a == 1");
    let q = NSPredicate::decode(&p.encode()).unwrap();
    assert!(p == q);
    assert_eq!(hash(&p), hash(&q));
    assert_eq!(HashSet::from([p, q, compile("a == 2")]).len(), 2);
}

#[test]
fn apple_rule() {
    let numbers = ["x == 1", "x == 1.0", "x == YES"].map(compile);
    for a in &numbers {
        for b in &numbers {
            assert!(a.is_equal(b));
        }
        assert!(!a.is_equal(&compile("x == 'a'")));
        assert!(!a.is_equal(&compile("x == '1'")));
        assert!(!a.is_equal(&compile("y == 1")));
        assert!(!a.is_equal(&compile("x != 1")));
    }
}

#[test]
fn apples_numbers_are_compared_by_value() {
    let equal = |a: Value, b: Value| with(a).is_equal(&with(b));
    let two_63 = 9_223_372_036_854_775_808.0;
    for wrap in [(|v| v) as fn(Value) -> Value, array, dictionary] {
        let equal = |a: Value, b: Value| equal(wrap(a), wrap(b));
        assert!(!equal(Value::Int((1 << 53) + 1), Value::Int(1 << 53)));
        assert!(!equal(Value::Int((1 << 53) + 1), Value::Real(((1u64 << 53) + 2) as f64)));
        assert!(equal(Value::Int(1 << 53), Value::Real((1u64 << 53) as f64)));
        assert!(equal(Value::Int(i64::MAX), Value::Real(two_63)));
        assert!(equal(Value::Int(i64::MIN), Value::Real(-two_63)));
        assert!(!equal(Value::Int(i64::MIN), Value::Real(-two_63 * 2.0)));
        assert!(equal(Value::Real(0.0), Value::Real(-0.0)));
        assert!(equal(Value::Int(0), Value::Bool(false)));
        assert!(equal(Value::Real(1.5), Value::Real(1.5)));
        assert!(!equal(Value::Real(1.5), Value::Int(1)));
        assert!(!equal(Value::Real(1e300), Value::Real(2e300)));
        assert!(equal(Value::Real(f64::INFINITY), Value::Real(f64::INFINITY)));
        assert!(!equal(Value::Real(f64::INFINITY), Value::Real(f64::NEG_INFINITY)));
        assert!(!equal(Value::Int(1), Value::String("1".into())));
        assert!(!equal(Value::Int(1), Value::Date(Date::from_nanoseconds(1))));
    }
    assert!(!equal(Value::Int(1), array(Value::Int(1))));
}

// NSNumber compares an integer with a real as reals, so a real past 2^53 is equal to several integers, which aren't equal to each other. They all have the same key, and `derived` has what tells them apart.
#[test]
fn a_real_past_2_to_the_53_equals_several_integers() {
    let past = 1i64 << 53;
    let real = Value::Real(past as f64);
    let numbers = |p: &NSPredicate| derived(p)["apple_numbers"].clone();
    for wrap in [(|v| v) as fn(Value) -> Value, array, dictionary, |v| set([v, Value::Int(1)]), |v| array(set([v]))] {
        let of = |v: Value| with(wrap(v));
        let (one, two) = (of(Value::Int(past)), of(Value::Int(past + 1)));
        for integer in [&one, &two] {
            assert!(integer.is_equal(&of(real.clone())) && of(real.clone()).is_equal(integer));
            assert_eq!(integer.apple_key(), of(real.clone()).apple_key());
        }
        assert!(!one.is_equal(&two) && !two.is_equal(&one) && one.apple_key() == two.apple_key());
        assert_eq!(
            [numbers(&one), numbers(&two), numbers(&of(real.clone()))],
            [json!([past.to_string()]), json!([(past + 1).to_string()]), J::Null]
        );
    }
    let two = |a: i64, b: Value| with(Value::Array(vec![Value::Int(a), b]));
    assert_eq!(numbers(&two(past + 1, real.clone())), json!([(past + 1).to_string(), null]));
    assert!(two(past + 1, real.clone()).is_equal(&two(past + 1, Value::Int(past))));
    assert!(!two(past + 1, real.clone()).is_equal(&two(past, real.clone())));
    // 10.5 compares what is in a collection exactly
    let on = |release: &str, v: &Value| compile_on("x == %@", &[PredicateArgument::Value(array(v.clone()))], &named(release));
    for (release, equal) in [("10.4.11", true), ("10.5.8", false), ("10.7.5", true)] {
        assert_eq!(on(release, &Value::Int(past + 1)).is_equal(&on(release, &real)), equal, "{release}");
    }
}

fn set(items: impl IntoIterator<Item = Value>) -> Value {
    Value::Set(Set::new(items))
}

// A set is the same constant whatever order its items were given in, and never that of a list.
#[test]
fn sets_have_no_order() {
    let items = || [Value::Int(1), Value::String("a".into()), Value::Null, Value::Real(0.5), array(Value::Int(2))];
    let (one, other) = (with(set(items())), with(set(items().into_iter().rev())));
    assert!(one == other && one.is_equal(&other));
    assert_eq!(
        (hash(&one), one.strict_key(), one.apple_key(), one.encode()),
        (hash(&other), other.strict_key(), other.apple_key(), other.encode())
    );
    let list = with(Value::Array(items().into()));
    assert!(one != list && !one.is_equal(&list) && !list.is_equal(&one));
    let empty = with(set([]));
    assert!(empty != with(Value::Array(vec![])) && !empty.is_equal(&with(Value::Array(vec![]))) && !empty.is_equal(&one));
}

#[test]
fn sets_are_equal_by_apples_rule() {
    let (whole, real, yes) = (Value::Int(1), Value::Real(1.0), Value::Bool(true));
    let two = || Value::Int(2);
    for wrap in [(|v| v) as fn(Value) -> Value, array, dictionary, |v| set([v])] {
        for (a, b) in [(&whole, &real), (&whole, &yes), (&real, &yes)] {
            let of = |v: &Value| with(wrap(set([wrap(v.clone()), two()])));
            assert!(of(a) != of(b) && of(a).is_equal(&of(b)) && of(a).apple_key() == of(b).apple_key(), "{a:?} and {b:?}");
        }
    }
    // three that are one item are that one
    assert!(with(set([whole.clone(), real.clone(), yes.clone()])).is_equal(&with(set([yes.clone()]))));
    assert!(!with(set([whole.clone(), two()])).is_equal(&with(set([whole.clone()]))));
    let on = |release: &str, items: &[&Value]| compile_on("x == %@", &[PredicateArgument::Value(set(items.iter().map(|&v| v.clone())))], &named(release));
    for (release, one) in [("10.4.11", false), ("10.6.8", false), ("10.7.5", true), ("27.3", true)] {
        assert_eq!(on(release, &[&whole]).is_equal(&on(release, &[&yes])), one, "{release}");
        assert_eq!(on(release, &[&whole, &yes]).is_equal(&on(release, &[&whole])), one, "{release}");
        assert!(on(release, &[&whole, &yes]).is_equal(&on(release, &[&yes, &whole])), "{release}");
        assert!(on(release, &[&whole]).is_equal(&on(release, &[&real])), "{release}");
        // on 10.7, 1 is one item with each of them
        assert_eq!(on(release, &[&real]).is_equal(&on(release, &[&yes])), release == "27.3", "{release}");
        assert_eq!(on(release, &[&real, &yes]).is_equal(&on(release, &[&yes])), release == "27.3", "{release}");
        assert!(on(release, &[&real, &yes]).is_equal(&on(release, &[&yes, &real])), "{release}");
    }
}

#[test]
fn a_nan_equals_only_a_nan() {
    let of = |f: f64| [Value::Real(f), array(Value::Real(f)), dictionary(array(Value::Real(f)))].map(with);
    let nans = of(f64::NAN);
    for (i, p) in nans.iter().enumerate() {
        assert!(p.is_equal(&of(-f64::NAN)[i]));
        for other in [0.0, 1.0, f64::INFINITY].iter().flat_map(|&f| of(f)).chain([compile("x == nil"), compile("x == NO")]) {
            assert!(!p.is_equal(&other) && !other.is_equal(p));
        }
        assert_eq!(derived(p)["apple_key"], p.apple_key());
    }
    assert!(!nans[0].is_equal(&nans[1]));
}

#[test]
fn requested_is_not_identity() {
    let latest = compile("a == 1");
    let by_name = compile_on("a == 1", &[], &named(&latest.release().name()));
    assert_ne!(latest.encode(), by_name.encode());
    assert!(latest == by_name);
    assert_eq!(latest.strict_key(), by_name.strict_key());
    assert_eq!(hash(&latest), hash(&by_name));
}

// A change to the encoding changes what stored keys and hashes mean, so it must not go unnoticed. The release is named, so that recording a newer one leaves this alone.
#[test]
fn hash_is_stable() {
    assert_eq!(compile_on("a == 1", &[], &named("27.3")).strict_hash(), 8_240_681_889_874_414_674);
}

// As spec/foundation/wire.md says to compute them.
#[test]
fn keys_are_the_documented_hashes() {
    let p = compile_on("a == 1.0 AND b == %@", &[PredicateArgument::Value(array(Value::Bool(true)))], &named("27.3"));
    let text = p.encode();
    let (before, after) = text.split_once(r#""requested":"27.3","#).unwrap();
    let strict = format!("{before}{}}}", after.split_once(r#","derived":"#).unwrap().0);
    let whole = format!("{}}}", text.split_once(r#","derived":"#).unwrap().0);
    let tree = format!("{{{}", &strict[strict.find(r#""nodes":"#).unwrap()..]);
    let view = call_json("view", &json!({ "compiled": text }).to_string());
    let view = view.strip_prefix(r#"{"view":"#).and_then(|v| v.strip_suffix('}')).unwrap();
    let apple = view.replace(r#"{"real":"1"}"#, "1").replace("[true]", "[1]");
    assert_ne!(apple, view);
    assert_eq!((p.strict_key(), p.tree_key(), p.apple_key()), (sha(&strict), sha(&tree), sha(&apple)));
    assert_eq!(p.strict_hash(), u64::from_str_radix(&sha(&strict)[..16], 16).unwrap());
    let canonical = json!({"format": "a == 1.0 AND b == %@", "arguments": [{"value": [true]}]});
    assert_eq!(
        derived(&p),
        json!({"canonical": canonical, "key": p.strict_key(), "tree_key": p.tree_key(), "apple_key": p.apple_key(), "id": sha(&whole), "kind": "compound"})
    );
}

// The keys are computed from the tree, so what a text says they are doesn't matter.
#[test]
fn derived_is_not_read() {
    let p = compile("a == 1");
    let text = p.encode();
    let (head, _) = text.split_once(r#","derived":"#).unwrap();
    for derived in [
        "",
        r#","derived":null"#,
        r#","derived":7"#,
        r#","derived":[[],{}]"#,
        r#","derived":{"key":"0","tree_key":"0","apple_key":"0","id":"0","more":1,"more":2}"#,
        &format!(r#","derived":"{}""#, "x".repeat(1 << 20)),
    ] {
        let q = NSPredicate::decode(&format!("{head}{derived}}}")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(q.encode(), text);
    }
    let deep = format!(r#"{head},"derived":{}{}}}"#, "[".repeat(1 << 20), "]".repeat(1 << 20));
    assert_eq!(NSPredicate::decode(&deep).unwrap_err().code, "compiled-invalid");
}

/*
Pairs of formats as NSPredicate's isEqual: on macOS 27.3 answers for them. Its parser writes many formats as one tree: it joins an AND in an AND, drops NOT NOT, makes NONE a NOT ANY, orders the options, makes operators functions, and leaves SELF out of a key path.
*/
#[test]
fn apple_equal_formats() {
    let equal = [
        ("a == 1 AND (b == 2 AND c == 3)", "a == 1 AND b == 2 AND c == 3"),
        ("(a == 1 OR b == 2) OR c == 3", "a == 1 OR b == 2 OR c == 3"),
        ("NOT (NOT a == 1)", "a == 1"),
        ("NOT NOT NOT a == 1", "NOT a == 1"),
        ("a == 1 AND NOT NOT (b == 2 AND c == 3)", "a == 1 AND b == 2 AND c == 3"),
        ("a == 1 OR NOT NOT (b == 2 AND c == 3)", "a == 1 OR (b == 2 AND c == 3)"),
        (
            "SUBQUERY(x, $y, $y == 1 AND ($y == 2 AND $y == 3)).@count == 0",
            "SUBQUERY(x, $y, $y == 1 AND $y == 2 AND $y == 3).@count == 0",
        ),
        ("NOT NONE x.y == 1", "ANY x.y == 1"),
        ("NOT (NOT ANY x.y == 1)", "ANY x.y == 1"),
        ("NONE x.y == 1", "NOT ANY x.y == 1"),
        ("NONE x.y == 1", "NOT (ANY x.y == 1)"),
        ("SOME x.y == 1", "ANY x.y == 1"),
        ("any x.y == 1", "ANY x.y == 1"),
        ("a = 1", "a == 1"),
        ("a <> 1", "a != 1"),
        ("a => 1", "a >= 1"),
        ("a =< 1", "a <= 1"),
        ("a contains 'x'", "a CONTAINS 'x'"),
        ("a == 1 && b == 2", "a == 1 AND b == 2"),
        ("!(a == 1)", "NOT a == 1"),
        ("a CONTAINS[cd] 'x'", "a CONTAINS[dc] 'x'"),
        ("a CONTAINS[CD] 'x'", "a CONTAINS[cd] 'x'"),
        ("a == nil", "a == NULL"),
        ("a == YES", "a == TRUE"),
        ("a == YES", "a == 1"),
        ("a == 'x'", r#"a == "x""#),
        ("a == -1", "a == - 1"),
        ("a == 1 + 2", "a == add:to:(1, 2)"),
        ("a == b + 1", "a == add:to:(b, 1)"),
        ("a == {1, 2}", "a == { 1 , 2 }"),
        ("SELF.a == 1", "a == 1"),
        ("self == 1", "SELF == 1"),
        ("a.b == 1", "(a).b == 1"),
        ("#a == 1", "a == 1"),
        ("a.b.c == 1", "a.b.#c == 1"),
        ("(a) == 1", "a == 1"),
        ("TRUEPREDICATE", "truepredicate"),
        ("a BETWEEN {1, 2}", "a between {1, 2}"),
        ("a IN {1, 2}", "a in {1, 2}"),
        ("a[0] == 1", "a[00] == 1"),
        ("a[FIRST] == 1", "a[first] == 1"),
        ("a == 1", "a == 1.0"),
        ("a == 0x10", "a == 16"),
        ("a == CAST(1, 'NSDate')", "a == CAST(1.0, 'NSDate')"),
        ("a == sum({1, 2})", "a == sum:({1, 2})"),
        ("a == b * 2 + 1", "a == (b * 2) + 1"),
        ("a == b - 1", "a == from:subtract:(b, 1)"),
        ("a == b * 2", "a == multiply:by:(b, 2)"),
        ("a == b / 2", "a == divide:by:(b, 2)"),
        ("a == b ** 2", "a == raise:toPower:(b, 2)"),
        ("a == -b", "a == from:subtract:(0, b)"),
        ("a == -b", "a == 0 - b"),
        ("a == SELF.b.c", "a == b.c"),
        ("a == SELF.@count", "a == @count"),
        ("SELF.a.b == 1", "a.b == 1"),
        ("a == @avg.b", "a == SELF.@avg.b"),
        ("a.#b == 1", "a.b == 1"),
        ("(SELF).a == 1", "a == 1"),
        ("a.b.c == 1", "(a.b).c == 1"),
        ("NONE x.y != 1", "NOT ANY x.y != 1"),
        ("ALL x.y == 1", "all x.y == 1"),
        ("NOT SOME x.y == 1", "NONE x.y == 1"),
        ("a BEGINSWITH[c] 'x'", "a BEGINSWITH[C] 'x'"),
        ("a BEGINSWITH[nc] 'x'", "a BEGINSWITH[cn] 'x'"),
        ("a == {b + 1}", "a == {add:to:(b, 1)}"),
        ("SUBQUERY(x, $y, $y.a == 1 AND NOT NOT $y.b == 2).@count == 0", "SUBQUERY(x, $y, $y.a == 1 AND $y.b == 2).@count == 0"),
        ("SUBQUERY(x, $y, SELF.a == 1).@count == 0", "SUBQUERY(x, $y, a == 1).@count == 0"),
        // NSPredicate doesn't compare what a SUBQUERY goes through
        ("SUBQUERY(x, $y, $y == 1).@count == 0", "SUBQUERY({1, z}, $y, $y == 1).@count == 0"),
        ("a == {b, 1}", "a == {b, 1.0}"),
        ("a[self] == 1", "a[SELF] == 1"),
        ("Self.a == 1", "a == 1"),
        ("a.SELF == 1", "a.self == 1"),
        ("a == -(-b)", "a == 0 - (0 - b)"),
        ("a == -0.0", "a == 0"),
        ("a == {-b}", "a == {0 - b}"),
        ("a[#b] == 1", "a[b] == 1"),
        ("SELF.@avg.b == 1", "@avg.b == 1"),
        ("$x.#b == 1", "$x.b == 1"),
        ("a BEGINSWITH[ccd] 'x'", "a BEGINSWITH[cd] 'x'"),
        ("a BEGINSWITH[ln] 'x'", "a BEGINSWITH[nl] 'x'"),
        ("a BEGINSWITH[cl] 'x'", "a BEGINSWITH[lc] 'x'"),
        ("a BETWEEN {1, 2} AND (b == 1 AND c == 2)", "a BETWEEN {1, 2} AND b == 1 AND c == 2"),
        ("TRUEPREDICATE AND (TRUEPREDICATE AND a == 1)", "TRUEPREDICATE AND TRUEPREDICATE AND a == 1"),
        ("NOT NOT TRUEPREDICATE", "TRUEPREDICATE"),
        ("ANY a == 1 AND NOT NONE b == 1", "ANY a == 1 AND ANY b == 1"),
        ("a == CAST(1 + 2, 'NSString')", "a == CAST(add:to:(1, 2), 'NSString')"),
    ];
    let different = [
        ("a == 1 + 2", "a == 3"),
        ("#and == 1", "and2 == 1"),
        ("TRUEPREDICATE", "1 == 1"),
        ("a == $x", "a == $y"),
        ("SUBQUERY(x, $y, $y == 1).@count == 0", "SUBQUERY(x, $z, $z == 1).@count == 0"),
        ("1 == a", "a == 1"),
        ("a == -b", "a == b * -1"),
        ("SELF['a'] == 1", "a == 1"),
        ("#self == 1", "self == 1"),
        ("#SELF.a == 1", "a == 1"),
        ("a.'b' == 1", "a.b == 1"),
        ("a BEGINSWITH[n] 'x'", "a BEGINSWITH[cdn] 'x'"),
        ("a BEGINSWITH[nc] 'x'", "a BEGINSWITH[n] 'x'"),
        ("a[0] == 1", "a[SELF] == 1"),
        ("a == {1, 2}", "a == {1.0, YES}"),
        ("SELF.self == 1", "SELF == 1"),
        ("SELF.self == 1", "#self == 1"),
        ("SELF.'a' == 1", "a == 1"),
        ("#nil == 1", "#NIL == 1"),
        ("a == -(-b)", "a == b"),
        ("(a == 1 OR b == 2) AND c == 3", "a == 1 OR b == 2 AND c == 3"),
        ("a BEGINSWITH[l] 'x'", "a BEGINSWITH[cdl] 'x'"),
        ("a ==[l] 'x'", "a == 'x'"),
        ("a BEGINSWITH[l] 'x'", "a BEGINSWITH 'x'"),
        ("a BEGINSWITH[nd] 'x'", "a BEGINSWITH[n] 'x'"),
        ("NOT TRUEPREDICATE", "FALSEPREDICATE"),
    ];
    let wrong: Vec<_> = equal
        .iter()
        .map(|p| (p, true))
        .chain(different.iter().map(|p| (p, false)))
        .filter(|((a, b), want)| compile(a).is_equal(&compile(b)) != *want || compile(b).is_equal(&compile(a)) != *want)
        .collect();
    assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
}
