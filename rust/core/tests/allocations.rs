//! What evaluating a compiled predicate again allocates, counted on the test's own thread.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use serde_json::{json, Value as J};

use moof::call_json;

struct Counting;

thread_local! {
    /// how many allocations this thread has made, and their bytes
    static MADE: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    /// how many bytes this thread has now, and the most it had
    static HELD: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
}

fn count(bytes: usize) {
    // a thread that is ending has no counter left
    let _ = MADE.try_with(|m| m.set((m.get().0 + 1, m.get().1 + bytes)));
}

fn hold(bytes: isize) {
    let _ = HELD.try_with(|h| {
        let now = h.get().0 + bytes;
        h.set((now, h.get().1.max(now)));
    });
}

// SAFETY: every call goes to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        hold(layout.size() as isize);
        System.alloc(layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(size);
        hold(size as isize - layout.size() as isize);
        System.realloc(ptr, layout, size)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        hold(-(layout.size() as isize));
        System.dealloc(ptr, layout);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

// evaluating is the result of a format by its id, and the allocations of that call: their number and their bytes.
fn evaluating(format: &str, object: &J) -> (J, (usize, usize)) {
    let made: J = serde_json::from_str(&call_json("compile", &json!({ "format": format }).to_string())).unwrap();
    let request = json!({"compiled": {"id": made["derived"]["id"]}, "object": object, "now": "2026-12-20T00:00:00Z"}).to_string();
    // the first call may make what the library makes once
    let response: J = serde_json::from_str(&call_json("evaluate", &request)).unwrap();
    let before = MADE.get();
    call_json("evaluate", &request);
    let after = MADE.get();
    (response["result"].clone(), (after.0 - before.0, after.1 - before.1))
}

// list is n items in braces.
fn list(n: usize, item: impl Fn(usize) -> String) -> String {
    format!("{{{}}}", (0..n).map(item).collect::<Vec<_>>().join(", "))
}

// A list of constants isn't copied to be read, so evaluating allocates as much with 1,000 items as with 10.
#[test]
fn a_constant_list_is_not_copied() {
    let object = json!({"dictionary": {"n": -7, "s": "none of them"}});
    let numbers = |n| list(n, |i| i.to_string());
    let strings = |n| list(n, |i| format!("'a string of the list, number {i}'"));
    let nested = |n| list(n, |i| format!("{{{i}, {{'x'}}}}"));
    type Format<'a> = &'a dyn Fn(usize) -> String;
    let formats: [(Format, bool); 9] = [
        (&|n| format!("n IN {}", numbers(n)), false),
        (&|n| format!("s IN {}", strings(n)), false),
        (&|n| format!("s IN {}", nested(n)), false),
        (&|n| format!("NOT {} CONTAINS s", strings(n)), true),
        (&|n| format!("ANY {} == s", strings(n)), false),
        (&|n| format!("{} == {}", strings(n), strings(n)), true),
        (&|n| format!("count:({}) == 5", strings(n)), false),
        (&|n| format!("{}[2] == 2", numbers(n)), true),
        (&|n| format!("{}.@count == 5", strings(n)), false),
    ];
    for (format, result) in formats {
        let (few, few_made) = evaluating(&format(10), &object);
        let (many, many_made) = evaluating(&format(1000), &object);
        assert_eq!((few, many), (json!(result), json!(result)), "{}", format(3));
        assert_eq!(few_made, many_made, "{}", format(3));
    }
}

// Nor is a list that a substitution completes, or one read from an encoding.
#[test]
fn a_list_made_constant_is_not_copied() {
    let evaluate = |n: usize| {
        let made: J = serde_json::from_str(&call_json("compile", &json!({"format": format!("n IN {}", list(n, |i| format!("{{{i}, $x}}")))}).to_string())).unwrap();
        let encoding: J = serde_json::from_str(made["compiled"].as_str().unwrap()).unwrap();
        let bound: J = serde_json::from_str(&call_json(
            "with_substitution_variables",
            &json!({"compiled": encoding, "variables": {"x": "a string for the variable"}}).to_string(),
        ))
        .unwrap();
        let bound = moof::foundation::NSPredicate::decode(bound["compiled"].as_str().unwrap()).unwrap();
        let before = MADE.get();
        assert_eq!(
            bound.evaluate_with_object(&moof::foundation::Value::Int(1), &moof::foundation::Variables::new()).unwrap_err().code,
            "key-of-value"
        );
        let object = moof::foundation::Value::Dictionary([("n".to_string(), moof::foundation::Value::Int(1))].into());
        assert_eq!(bound.evaluate_with_object(&object, &moof::foundation::Variables::new()), Ok(false));
        let after = MADE.get();
        (after.0 - before.0, after.1 - before.1)
    };
    evaluate(1);
    assert_eq!(evaluate(10), evaluate(1000));
}

// What a comparison only reads isn't copied either: a collection of the object, or one passed as a variable.
#[test]
fn a_collection_read_is_not_copied() {
    let evaluate = |n: usize| {
        let items = moof::foundation::Value::Array((0..n).map(|i| moof::foundation::Value::String(format!("item {i}"))).collect());
        let object = moof::foundation::Value::Dictionary([("tags".to_string(), items.clone()), ("s".to_string(), moof::foundation::Value::String("none".into()))].into());
        let variables = moof::foundation::Variables::from([("list".to_string(), items)]);
        let p = moof::foundation::NSPredicate::predicate_with_format("tags CONTAINS 'none' OR s IN $list", &[], &moof::foundation::ReleaseRequest::LatestStable).unwrap();
        let before = MADE.get();
        assert_eq!(p.evaluate_with_object(&object, &variables), Ok(false));
        let after = MADE.get();
        (after.0 - before.0, after.1 - before.1)
    };
    assert_eq!(evaluate(10), evaluate(1000));
}

/*
Reading a format, and everything done with what it made, takes steps that grow with the length of the format, however deep it is. A form that is tried one way and then another, or looked into by each level above it, would take twice as long for each level.

The steps are counted as allocations. Work that allocates nothing shows too: at these depths it would never end.
*/
#[test]
fn the_steps_grow_with_the_length() {
    use moof::foundation::{NSPredicate, ReleaseRequest, Value, Variables};

    // what goes around a predicate and gives a predicate
    let around: [(&str, &str); 18] = [
        ("(", ")"),
        ("NOT ", ""),
        ("(a == 1 AND ", ")"),
        ("(SUBQUERY(l, $x, ", ")).@count == 1"),
        ("(SUBQUERY(l, $x, ", ").@count) == 1"),
        ("1 == (TERNARY(", ", 1, 2))"),
        ("(TERNARY(", ", (a), 2) + 1) == (1)"),
        ("(abs:(TERNARY(", ", 1, 2))) == 1"),
        ("({1, TERNARY(", ", 1, 2)}) == 1"),
        ("(l[TERNARY(", ", 0, 1)]) == 1"),
        ("(TERNARY(", ", l, l)[(0)]) == 1"),
        ("CAST((TERNARY(", ", 1, 2)), 'NSNumber') == 1"),
        ("ANY (TERNARY(", ", l, l)) == 1"),
        ("(-(TERNARY(", ", 1, 2))) BETWEEN {(0), (1)}"),
        ("(l UNION TERNARY(", ", l, l)) == l"),
        ("(TERNARY(", ", $x, 2) + (a))[FIRST] == 1"),
        ("(1) == ~(TERNARY(", ", 1, 2) & (a | 1))"),
        ("($y := TERNARY(", ", 1, ($y := 2))) == (a)"),
    ];
    let latest = ReleaseRequest::LatestStable;
    let object = Value::Dictionary([("a".to_string(), Value::Int(1)), ("l".to_string(), Value::Array(vec![Value::Int(1)]))].into());
    let variables = Variables::from([("x".to_string(), Value::Int(1))]);
    // the steps of each thing that is done with a format
    let steps = |format: &str| {
        let mut all: Vec<(&str, usize)> = Vec::new();
        let mut step = |name: &'static str, f: &mut dyn FnMut()| {
            let before = MADE.get().0;
            f();
            all.push((name, MADE.get().0 - before));
        };
        let mut p = None;
        step("parse", &mut || {
            p = Some(NSPredicate::predicate_with_format(format, &[], &latest).unwrap_or_else(|e| panic!("{e:?}: {format}")))
        });
        let p = p.unwrap();
        let (mut view, mut encoded, mut canonical) = (None, String::new(), String::new());
        step("view", &mut || view = Some(p.view()));
        step("from_view", &mut || drop(NSPredicate::from_view(view.as_ref().unwrap(), &latest)));
        step("predicateFormat", &mut || drop(p.predicate_format()));
        step("canonicalFormat", &mut || canonical = p.canonical_format().format);
        step("from_canonical", &mut || drop(NSPredicate::from_canonical(&canonical, &[], &latest).unwrap()));
        step("encode", &mut || encoded = p.encode());
        let mut again = None;
        step("decode", &mut || again = Some(NSPredicate::decode(&encoded).unwrap()));
        step("isEqual", &mut || assert!(p.is_equal(again.as_ref().unwrap())));
        step("substitute", &mut || drop(p.predicate_with_substitution_variables(&variables)));
        step("evaluate", &mut || drop(p.evaluate_with_object(&object, &variables)));
        // a mistake at the end, at the start, and in the middle
        step("refuse", &mut || {
            let middle = format.len() / 2;
            for broken in [format!("{format})"), format!("({format}"), format!("{} , {}", &format[..middle], &format[middle..])] {
                drop(NSPredicate::predicate_with_format(&broken, &[], &latest));
            }
        });
        all
    };
    for (i, first) in around.iter().enumerate() {
        for second in &around[i..] {
            let nested = |n: usize| {
                let (mut open, mut close) = (String::new(), String::new());
                for k in 0..n {
                    let (o, c) = if k % 2 == 0 { first } else { second };
                    open += o;
                    close.insert_str(0, c);
                }
                format!("{open}a == 1{close}")
            };
            // the deepest that parses
            let most = (1..=256).rev().find(|n| NSPredicate::predicate_with_format(&nested(*n), &[], &latest).is_ok()).unwrap();
            for ((what, few), (_, many)) in steps(&nested(most / 2)).into_iter().zip(steps(&nested(most))) {
                assert!(many <= few * 5 / 2 + 100, "{what}: {few} steps for half of {many}: {}", nested(2));
            }
        }
    }
}

// However a short format makes values larger, with := or without, an evaluation takes some tens of MB at most, and the next one has as much room again.
#[test]
fn values_that_are_made_have_a_limit() {
    use moof::foundation::{NSPredicate, ReleaseRequest, Value, Variables};

    let text = |s: &str| Value::String(s.to_string());
    let small = Value::Dictionary([("k".to_string(), Value::Int(1))].into());
    let numbers = |n: i64| Value::Array((0..n).map(Value::Int).collect());
    // one that takes more than the limit, which doesn't matter as it is in the object
    let app = Value::Dictionary([("id", 5), ("size", 7)].map(|(k, v)| (k.to_string(), Value::Int(v))).into());
    let hosts = Value::Array(vec![Value::Dictionary([("apps".to_string(), Value::Array(vec![app; 60_000]))].into())]);
    let object = Value::Dictionary(
        [
            ("a", Value::Int(1)),
            ("d", small.clone()),
            ("l", numbers(100)),
            ("long", numbers(20_000)),
            ("dictionaries", Value::Array(vec![small; 100])),
            ("text", text(&"x".repeat(100_000))),
            ("hosts", hosts),
        ]
        .map(|(k, v)| (k.to_string(), v))
        .into(),
    );
    // each of them true, one after the other
    let all = |of: Vec<String>| of.iter().map(|e| format!("({e}) != 0")).collect::<Vec<_>>().join(" AND ");
    let grown = |from: &str, by: &str, times: usize| all([vec![format!("$x := {from}")], vec![format!("$x := {by}"); times]].concat());
    // 2^17 numbers, which is a quarter of what there is room for
    let quarter = grown("1", "{$x, $x}", 17);
    let nested = |open: &str, inner: &str, close: &str, n: usize| format!("{}{inner}{}", open.repeat(n), close.repeat(n));
    let chain: Vec<String> = (0..60).map(|i| format!("$v{} := {{$v{i}, $v{i}}}", i + 1)).collect();
    // a SUBQUERY in the predicate of another, each through a list of one item, which has the item of the one around it more than once
    let through = |item: &str, times: usize| {
        let open: String = (0..times).map(|i| format!("SUBQUERY({{{}}}, $v{}, ", item.replace("$x", &format!("$v{i}")), i + 1)).collect();
        format!("SUBQUERY({{{{1, 1}}}}, $v0, {open}TRUEPREDICATE{}", ").@count == 1".repeat(times + 1))
    };
    let too_large = [
        through("{$x, $x}", 30),
        through("{$x, {$x}}", 30),
        through("$x UNION {$x, {$x}, {{$x}}}", 25),
        through("TERNARY(a == 1, {$x, $x}, 1)", 22),
        through("FUNCTION({$x, $x}, 'valueForKeyPath:', 'self')", 22),
        through("SUBQUERY({$x, $x}, $i, TRUEPREDICATE)", 22),
        through("noindex:({$x, $x})", 22),
        through("CAST({$x, $x}, nil)", 22),
        through("SUBQUERY({$x} UNION {{$x, $x}}, $i, TRUEPREDICATE)", 22),
        through("{{$x, $x}}[0]", 22),
        // a := inside of them all
        through("{$x, $x}", 30).replace("TRUEPREDICATE", "($y := $v30) != 0"),
        grown("1", "{$x, $x}", 60),
        grown("text", "{$x, $x}", 60),
        grown("d", "{$x, $x}", 60),
        grown("dictionaries", "{$x, {$x}}", 60),
        grown("{1}", "$x UNION {$x, {$x}}", 60),
        grown("{1}", "FUNCTION({$x, $x}, 'valueForKeyPath:', 'self')", 60),
        grown("{1}", "SUBQUERY({$x, $x}, $i, $i != 0)", 60),
        grown("{1}", "TERNARY(a == 1, {$x, $x}, 1)", 60),
        grown("{1}", "$y := {$x, $x}", 60),
        // variables that each have the one before twice
        format!("$v0 := {{1}} != 0 AND {}", all(chain)),
        // in the predicate of a SUBQUERY, once for each item
        "$x := 1 == 1 AND SUBQUERY(l, $i, ($x := {$x, $x}) != 0).@count == 0".to_string(),
        "SUBQUERY(l, $i, ($x := {$i, $i, l}) != 0 AND ($x := {$x, $x}) != 0 AND ".to_string() + &grown("$x", "{$x, $x}", 30) + ").@count == 0",
        // a list that only nests deeper
        "$x := 1 == 1 AND SUBQUERY(long, $i, ($x := {$x}) != 0).@count == 0".to_string(),
        // many copies in one comparison: in a list, held on each level of parentheses, and as the items of a SUBQUERY in a SUBQUERY
        format!("{quarter} AND {} != 0", list(3000, |_| "$x".to_string())),
        format!("{quarter} AND {} != 0", nested("{$x, ", "1", "}", 100)),
        format!("{quarter} AND 0 != {}", nested("{$x} UNION (", "{1}", ")", 80)),
        format!("{quarter} AND {}", nested("$x != TERNARY(", "a == 1", ", 1, 2)", 60)),
        format!("{quarter} AND {}", nested("SUBQUERY({$x}, $x, ", "$x != 0", ").@count == 1", 50)),
        // a large value of its own on each level, or one that is there again after it
        format!(
            "{}a == 1{}",
            (0..50).map(|i| format!("TERNARY({} AND ", quarter.replace("$x", &format!("$x{i}")))).collect::<String>(),
            ", 1, 2) == 1".repeat(50)
        ),
        nested(&format!("SUBQUERY({{1}}, $x, {quarter} AND "), "a == 1", ").@count == 1", 50),
    ];
    let variables = Variables::new();
    let evaluate = |format: &str| {
        let p = NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::LatestStable).unwrap_or_else(|e| panic!("{format:.100}: {e}"));
        let before = HELD.get().0;
        HELD.set((before, before));
        let outcome = p.evaluate_with_object(&object, &variables).map_err(|e| e.code);
        assert_eq!(HELD.get().0, before, "{format:.100} leaves something");
        (outcome, (HELD.get().1 - before) >> 20)
    };
    let half = grown("1", "{$x, $x}", 17);
    let mut most = 0;
    for format in &too_large {
        let (outcome, taken) = evaluate(format);
        println!("{taken} MB {outcome:?} {format:.90}");
        assert_eq!(outcome, Err("value-too-large"), "{format:.200}");
        most = most.max(taken);
        assert_eq!(evaluate(&half).0, Ok(true), "after {format:.200}");
    }
    assert!(most < 48, "{most} MB");
    // it is of the comparison that a copy is made for, so any number of comparisons can read a value
    let read = format!("{half} AND {}", vec!["$x != 0"; 100].join(" AND "));
    assert_eq!(evaluate(&read).0, Ok(true));
    let read = format!("{half} AND SUBQUERY(l, $i, $x != $i AND {{$i, $x}} != 0).@count == 100");
    assert_eq!(evaluate(&read).0, Ok(true));
    // what is in the object isn't measured, whether a := comes before it or not
    for of in [
        "SUBQUERY(hosts, $h, $h.apps.@count > $n).@count == 1",
        "SUBQUERY(hosts.apps, $apps, $apps.@count > $n).@count == 1",
        "SUBQUERY(hosts, $h, SUBQUERY($h.apps, $a, $a.id > $n).@count > 5).@count == 1",
        "SUBQUERY(SUBQUERY(hosts, $h, TRUEPREDICATE), $h, $h.apps.@count > $n).@count == 1",
        "SUBQUERY(TERNARY($n == 1, hosts, l), $h, $h.apps.@count > $n).@count == 1",
        "SUBQUERY(hosts UNION {}, $h, $h.apps.@count > $n).@count == 1",
        "SUBQUERY({hosts[0], hosts[0]}, $h, $h.apps.@count > $n).@count == 2",
        "SUBQUERY(noindex:(hosts), $h, $h.apps.@count > $n).@count == 1",
        "SUBQUERY(CAST(hosts, nil), $h, $h.apps.@count > $n).@count == 1",
        "SUBQUERY(SUBQUERY({noindex:(hosts[0])}, $h, TRUEPREDICATE), $h, $h.apps.@count > $n).@count == 1",
    ] {
        assert_eq!(evaluate(&format!("($n := 1) == 1 AND {of}")).0, Ok(true), "{of}");
        assert_eq!(evaluate(&of.replace("$n", "1")).0, Ok(true), "{of}");
    }
}

// The texts that CAST and description make of lists have one limit for all that a comparison makes, and the same one as what := keeps.
#[test]
fn texts_that_are_made_have_a_limit_together() {
    use moof::foundation::{NSPredicate, ReleaseRequest, Value, Variables};

    let numbers = Value::Array((0..2000).map(Value::Int).collect());
    // a string from the object that takes more than the limit
    let long = Value::String("x".repeat(33 << 20));
    let object = Value::Dictionary([("l", numbers), ("long", long)].map(|(k, v)| (k.to_string(), v)).into());
    let variables = Variables::from([("k".to_string(), Value::String("a".to_string()))]);
    let evaluate = |format: &str| {
        let p = NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::LatestStable).unwrap_or_else(|e| panic!("{format:.100}: {e}"));
        let before = HELD.get().0;
        HELD.set((before, before));
        let outcome = p.evaluate_with_object(&object, &variables).map_err(|e| e.code);
        assert_eq!(HELD.get().0, before, "{format:.100} leaves something");
        (outcome, (HELD.get().1 - before) >> 20)
    };
    // each one has the quotes of the one in it with twice as many backslashes, so this is about 2^(n+1) bytes long, and all of them together twice that
    let text = |n: usize| (0..n).fold("$k".to_string(), |s, _| format!("CAST({{{s}}}, 'NSString')"));
    let described = |n: usize| (0..n).fold("$k".to_string(), |s, _| format!("FUNCTION({{{s}}}, 'description')"));
    let list = |of: &str, n: usize| format!("{{{}}}", vec![of; n].join(", "));
    for format in [
        format!("{} == 'a'", list(&text(23), 40)),
        format!("{} == 'a'", list(&described(23), 40)),
        format!("SUBQUERY(l, $i, {} == 'a').@count == 0", list(&text(23), 40)),
        format!("SUBQUERY({}, $i, $i == 'a').@count == 0", list(&text(23), 40)),
        format!("{} == 'a'", list(&(0..23).fold("$k".to_string(), |s, _| format!("{{{s}}}.@description")), 40)),
        // one for each item of a list
        format!("{}.@unionOfObjects.@description == 'a'", list(&format!("{{{}}}", text(22)), 6)),
        format!("{}.@max.@description == 'a'", list(&format!("{{{}}}", text(22)), 6)),
        // one that is held while the predicate of a TERNARY makes the next
        format!("{}1 == 1{}", format!("{} != TERNARY(", text(22)).repeat(20), ", 1, 2)".repeat(20)),
        format!("{} == 'a'", text(40)),
    ] {
        let (outcome, taken) = evaluate(&format);
        println!("{taken} MB {outcome:?} {format:.90}");
        assert_eq!(outcome, Err("description-too-large"), "{format:.200}");
        assert!(taken < 100, "{taken} MB for {format:.200}");
    }
    // a comparison's texts are gone after it, so there can be any number of them, one after the other
    let (outcome, taken) = evaluate(&vec![format!("{} != 'a'", text(21)); 40].join(" AND "));
    assert_eq!(outcome, Ok(true));
    assert!(taken < 100, "{taken} MB");
    assert_eq!(evaluate(&format!("SUBQUERY(l, $i, CAST({{$i, {}}}, 'NSString') != 'a').@count == 2000", text(14))).0, Ok(true));
    // a string is a text already, and doesn't count
    assert_eq!(evaluate("CAST(long, 'NSString') == long AND CAST({1}, 'NSString') != long").0, Ok(true));
    // and they share their room with what := keeps
    let kept = |n: usize| (0..n).map(|i| format!("($v{i} := {}) != 'a' AND ", text(21))).collect::<String>() + &format!("{} != 'a'", text(22));
    assert_eq!(evaluate(&kept(1)).0, Ok(true));
    assert_eq!(evaluate(&kept(5)).0, Err("description-too-large"));
}

// The variables that := set aren't copied for each clause, TERNARY or SUBQUERY that comes after.
#[test]
fn many_assigned_variables_cost_what_they_are() {
    use moof::foundation::{NSPredicate, ReleaseRequest, Value, Variables};

    let steps = |n: usize, after: &str| {
        let all: String = (0..n).map(|i| format!("($v{i} := 1) == 1 AND ")).collect();
        let format = format!("{all} (a == nil OR {})", vec![after; n].join(" OR "));
        let p = NSPredicate::predicate_with_format(&format, &[], &ReleaseRequest::LatestStable).unwrap();
        let before = MADE.get().0;
        assert_eq!(p.evaluate_with_object(&Value::Null, &Variables::new()), Ok(true));
        MADE.get().0 - before
    };
    for after in ["1 == 2", "TERNARY(1 == 1, 1, 2) == 2", "SUBQUERY({1}, $i, $i == 2).@count == 1"] {
        let (few, many) = (steps(200, after), steps(400, after));
        assert!(many < few * 5 / 2, "{after}: {few} steps for 200, and {many} for 400");
    }
}
