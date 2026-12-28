//! The canonical format of a compiled predicate: the text and arguments compile back to the same tree, under its release, and read like a predicate.

mod common;

use common::{deepest, deepest_trees, inputs};

use moof::foundation::{CanonicalFormat, Date, NSPredicate, PredicateArgument, ReleaseRequest, Value, MAX_PREDICATE_NESTING};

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

// round_trip prints a predicate, compiles the text for the predicate's release and checks that the tree is the same.
fn round_trip(p: &NSPredicate) -> CanonicalFormat {
    let c = p.canonical_format();
    let release = named(&p.release().name());
    let q = NSPredicate::from_canonical(&c.format, &c.arguments, &release).unwrap_or_else(|e| panic!("{e}: {:?} {:?}", c.format, c.arguments));
    assert!(q.same_tree(p), "another tree: {:?} {:?}\nfrom {:?}", c.format, c.arguments, p.source());
    // compared as text, where a NaN is like any other
    assert_eq!(format!("{:?}", q.canonical_format()), format!("{c:?}"));
    c
}

// printed round-trips a format compiled for the latest release and returns its canonical text and arguments.
fn printed(format: &str, arguments: &[PredicateArgument]) -> (String, Vec<PredicateArgument>) {
    let c = round_trip(&compile(format, arguments, &ReleaseRequest::LatestStable));
    (c.format, c.arguments)
}

fn value(v: Value) -> PredicateArgument {
    PredicateArgument::Value(v)
}

fn key_path(k: &str) -> PredicateArgument {
    PredicateArgument::KeyPath(k.to_string())
}

#[test]
fn canonical_round_trip_every_fixture() {
    with_large_stack(|| {
        let inputs = inputs();
        for release in [ReleaseRequest::LatestStable, named("10.4.11"), named("10.5.8")] {
            let mut compiled = 0;
            for i in &inputs {
                let Ok(p) = NSPredicate::predicate_with_format(&i.format, &i.arguments, &release) else { continue };
                compiled += 1;
                round_trip(&p);
            }
            assert!(compiled > 1000, "only {compiled} compiled for {release:?}");
        }
    });
}

#[test]
fn canonical_is_deterministic() {
    with_large_stack(|| {
        for i in &inputs() {
            let Ok(p) = NSPredicate::predicate_with_format(&i.format, &i.arguments, &ReleaseRequest::LatestStable) else {
                continue;
            };
            // compared as text, where a NaN is like any other
            let again = compile(&i.format, &i.arguments, &ReleaseRequest::LatestStable);
            assert_eq!(format!("{:?}", p.canonical_format()), format!("{:?}", again.canonical_format()));
        }
    });
}

#[test]
fn canonical_reads_like_a_predicate() {
    for format in [
        r#"name BEGINSWITH[c] "Mac" AND count > 3"#,
        r#"ANY tags.name IN {"a", "b"} OR NOT (a == 1 AND b != -2.5)"#,
        r#"SUBQUERY(items, $i, $i.price >= 10).@count > 0 && TRUEPREDICATE"#,
        r#"(a + b) * 2 - c / -d ** 2 BETWEEN {nil, 1e300}"#,
        r#"FUNCTION(a, "uppercase") == uppercase:(b) AND CAST(c, "NSNumber") == sum:({1, 2})"#,
        r#"x[FIRST].y == x["k"] OR x[0] == x[c] OR SELF == $v OR FALSEPREDICATE"#,
        r#"a.#like == $#in AND #size.@count == x[#first] AND now() == nil AND b == TRUE"#,
    ] {
        let want = format.replace("&&", "AND");
        assert_eq!(printed(format, &[]), (want, Vec::new()));
    }
    // only what the parser needs
    assert_eq!(printed("((a == 1) OR ((b == 2) AND (c == (3))))", &[]).0, "a == 1 OR b == 2 AND c == 3");
    assert_eq!(printed("(a == 1 AND b == 2) AND c == 3", &[]).0, "(a == 1 AND b == 2) AND c == 3");
    assert_eq!(printed("a == (1 + 2) + (3 + 4) * (5 * 6)", &[]).0, "a == 1 + 2 + (3 + 4) * (5 * 6)");
}

#[test]
fn canonical_keeps_types() {
    assert_eq!(printed("x == 1.0 AND y == 1", &[]).0, "x == 1.0 AND y == 1");
    assert_eq!(printed("x == -5 AND y == a - -5 ** -1.5", &[]).0, "x == -5 AND y == a - -5 ** -1.5");
    for v in [
        Value::Date(Date::from_nanoseconds(1)),
        Value::Data(vec![0, 255]),
        Value::Array(vec![Value::Int(1)]),
        Value::Dictionary([("k".to_string(), Value::Int(1))].into()),
        Value::Real(-0.0),
        Value::Real(f64::NAN),
        Value::Real(f64::INFINITY),
        Value::Real(f64::NEG_INFINITY),
        Value::Int(i64::MIN),
        Value::String("a\0b".into()),
    ] {
        let (format, arguments) = printed("x == %@", &[value(v.clone())]);
        assert_eq!(format, "x == %@", "{v:?}");
        assert_eq!(format!("{arguments:?}"), format!("{:?}", [value(v)]));
    }
}

#[test]
fn numbers_print_as_literals_that_read_back() {
    for i in [0, 1, -1, i64::MAX, i64::MIN + 1] {
        assert_eq!(printed("x == %@", &[value(Value::Int(i))]), (format!("x == {i}"), Vec::new()));
    }
    let mut bits = 0x9e37_79b9_7f4a_7c15u64;
    let mut reals = vec![0.0, 1.0, 0.1, 1e300, 1.5e-7, -2.0, f64::MIN, f64::MAX, f64::MIN_POSITIVE, f64::from_bits(1)];
    for _ in 0..2000 {
        bits = bits.wrapping_mul(0x2545_f491_4f6c_dd1d).wrapping_add(1);
        reals.push(f64::from_bits(bits));
    }
    for f in reals.into_iter().filter(|f| f.is_finite()) {
        let (format, arguments) = printed("x == %@", &[value(Value::Real(f))]);
        assert_eq!((format, arguments), (format!("x == {f:?}"), Vec::new()));
    }
}

#[test]
fn strings_are_written_with_escapes_every_release_reads() {
    let s = "q\"u'o\\te\\u0061 \n\t\r\u{8}\u{c}\u{7}\u{b}\u{1}\u{7f} é😀\u{2028} %@";
    for release in ["27.3", "10.4.11", "10.5.8"] {
        let p = compile("x == %@", &[value(Value::String(s.into()))], &named(release));
        let c = round_trip(&p);
        assert!(c.arguments.is_empty() && !c.format.contains('\n'), "{:?}", c.format);
        // and as a quoted key and a subscript
        let quoted = s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        round_trip(&compile(&format!("x.\"{quoted}\" == y[\"{quoted}\"]"), &[], &named(release)));
    }
    assert_eq!(printed(r#"x == 'a"b\\\n'"#, &[]).0, r#"x == "a\"b\\\n""#);
    // a mark at the start of a string is dropped when it's read, so one that has to stay is written twice
    let mark = "\u{feff}";
    let format = format!(r#"x == "{mark}{mark}a" AND x."{mark}{mark}b" == y["{mark}{mark}"] AND x == "a{mark}""#);
    let given = format.replacen(&format!("{mark}{mark}a"), "%@", 1).replacen("\"%@\"", "%@", 1);
    for release in ["27.3", "10.4.11", "10.5.8"] {
        assert_eq!(round_trip(&compile(&format, &[], &named(release))).format, format);
        assert_eq!(round_trip(&compile(&given, &[value(Value::String(format!("{mark}a")))], &named(release))).format, format);
    }
}

#[test]
fn names_that_are_not_words_go_as_arguments() {
    let arguments = [key_path("a b"), key_path("in.true.c d"), key_path("é"), key_path("a\0b"), key_path(""), key_path("#x y")];
    let (format, printed_arguments) = printed("%K == 1 AND %K == %K AND %K == %K AND %K == 1", &arguments);
    assert_eq!(format, "%K == 1 AND %K.#true.%K == %K AND %K == %K AND %K == 1");
    assert_eq!(printed_arguments, ["a b", "in", "c d", "é", "a\0b", "", "#x y"].map(key_path));
    // both are reserved words
    let words = "#apply == 1 AND a.%K == $#apply AND a[#tokenmatches] == a.@#apply";
    let want = "#apply == 1 AND a.#TokenMatches == $#apply AND a[#tokenmatches] == a.@#apply";
    assert_eq!(printed(words, &[key_path("TokenMatches")]), (want.to_string(), Vec::new()));
    // but not everywhere, and what is written is read on every release
    for (release, format) in [("10.4.11", "apply == 1 AND a.Apply == $apply AND a[apply] == a.@apply"), ("10.8.5", "TOKENMATCHES == $tokenmatches")] {
        let printed = round_trip(&compile(format, &[], &named(release))).format;
        let unescaped = printed.replace('#', "");
        assert_eq!(unescaped, format);
        assert_eq!(
            printed.len() - unescaped.len(),
            format.to_lowercase().matches("apply").count() + format.to_lowercase().matches("tokenmatches").count()
        );
        for newer in ["10.9.5", "27.3"] {
            assert!(NSPredicate::predicate_with_format(format, &[], &named(newer)).is_err());
            compile(&printed, &[], &named(newer));
        }
    }
    // a dot takes a space after a number
    assert_eq!(printed("1 .%K == 2 AND -1 .%K == 2", &[key_path("a b"), key_path("c d")]).0, "1 .%K == 2 AND -1 .%K == 2");
    let words = "x.#like.nil.SELF.@count.@#in == true.'a.b c' AND FIRST == x[#like] AND y[#size] == @#in";
    let want = r#"x.#like.nil.SELF.@count.@#in == TRUE."a.b c" AND FIRST == x[#like] AND y[#size] == @#in"#;
    assert_eq!(printed(words, &[]), (want.to_string(), Vec::new()));
}

#[test]
fn arguments_are_numbered_as_they_appear() {
    let arguments = [value(Value::Date(Date::from_nanoseconds(1))), key_path("a b"), value(Value::Date(Date::from_nanoseconds(2)))];
    assert_eq!(printed("%@ == %K + %@", &arguments), ("%@ == %K + %@".to_string(), arguments.to_vec()));
}

// Mac OS X 10.5 reads \u in a FUNCTION's selector otherwise, so its tree can have a selector that the parser refuses as written: only the same trick gives it.
#[test]
fn old_selectors_round_trip() {
    for (format, want) in [
        (r"FUNCTION(a, 'x\u0061:', 1) == 1", r#"FUNCTION(a, "x\u003a", 1) == 1"#),
        (r"FUNCTION(a, 'len\u6774h') == 1", r#"FUNCTION(a, "len") == 1"#),
        (r"FUNCTION(a, 'isEqual:\u003a', 1) == 1", r#"FUNCTION(a, "isEqual:\u003a", 1) == 1"#),
        (r"FUNCTION(a, 'x\u003a\u003a', 1, 2) == 1", r#"FUNCTION(a, "x\u003a\u003a", 1, 2) == 1"#),
    ] {
        let c = round_trip(&compile(format, &[], &named("10.5.8")));
        assert_eq!(c.format, want, "{format}");
    }
}

#[test]
fn canonical_round_trips_the_deepest_predicates() {
    with_large_stack(|| {
        for format in deepest().iter().chain(&deepest_trees()) {
            for release in [ReleaseRequest::LatestStable, named("10.9")] {
                round_trip(&compile(format, &[], &release));
            }
        }
        let not = |inner: &str, n: usize| format!("{}{inner}", "NOT ".repeat(n));
        let path = |keys: usize| key_path(&vec!["b"; keys].join("."));
        // a minus sign takes levels that an argument doesn't, so at the limit the number is one
        for (format, want) in [(not("a == %@", MAX_PREDICATE_NESTING - 1), "a == %@"), (not("a == %@", MAX_PREDICATE_NESTING - 2), "a == -1")] {
            let c = round_trip(&compile(&format, &[value(Value::Int(-1))], &ReleaseRequest::LatestStable));
            assert!(c.format.contains(want), "{}", c.format);
        }
        // %K negates a key path without the parentheses that the path written out needs
        for (keys, want) in [(MAX_PREDICATE_NESTING - 1, "-%K"), (MAX_PREDICATE_NESTING - 3, "-(b.b")] {
            let p = compile("a == -%K", &[path(keys)], &ReleaseRequest::LatestStable);
            assert!(round_trip(&p).format.contains(want));
            assert_eq!(NSPredicate::decode(&p.encode()).unwrap().encode(), p.encode());
        }
    });
}

// below is splitmix64, so that the trees are the same in every run.
fn below(seed: &mut u64, n: usize) -> usize {
    *seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *seed;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) % n as u64) as usize
}

// Parentheses come mostly as a form of their own, so that most trees take as many levels written as they are high, and an argument takes none that its literal would.
fn random_expression(seed: &mut u64, depth: usize) -> String {
    let leaves = ["a", "a.b.c", "-1", "0.5", "$v", "'s'", "nil", "%@", "%@", "%K", "-%K", "SELF", "@count"];
    if depth == 0 {
        return leaves[below(seed, leaves.len())].to_string();
    }
    let a = random_expression(seed, depth - 1);
    match below(seed, 11) {
        0 => format!("{a} {} {}", ["+", "-", "*", "/", "**"][below(seed, 5)], random_expression(seed, depth - 1)),
        1 => format!("-{a}"),
        2 => format!("{a}.k"),
        3 => format!("{a}[0]"),
        4 => format!("{{{a}, {}}}", random_expression(seed, depth - 1)),
        5 => format!("abs:({a})"),
        6 => format!("SUBQUERY({a}, $s, $s == {}).@count", random_expression(seed, depth - 1)),
        7 => format!("({a})"),
        8 => format!("({a}.k.j)[0]"),
        9 => format!("({a}).%K[0]"),
        _ => a,
    }
}

fn random_predicate(seed: &mut u64, depth: usize) -> String {
    if depth == 0 || below(seed, 2) == 0 {
        return format!("{} == {}", random_expression(seed, 3), random_expression(seed, 3));
    }
    let (a, b) = (random_predicate(seed, depth - 1), random_predicate(seed, depth - 1));
    match below(seed, 3) {
        0 => format!("{a} AND {b}"),
        1 => format!("{a} OR {b}"),
        _ => format!("({a}) AND {b}"),
    }
}

// The canonical format of a predicate at the nesting limit has the fewest levels to spare, and the mutation test (encoding.rs) passes over formats that long.
#[test]
fn canonical_round_trips_random_trees_at_the_limit() {
    with_large_stack(|| {
        let mut seed = 1;
        for _ in 0..300 {
            let inner = random_predicate(&mut seed, 2);
            // an argument for every specifier the text can hold
            let arguments: Vec<PredicateArgument> = inner
                .match_indices('%')
                .map(|(i, _)| if inner[i..].starts_with("%K") { key_path("x.y z") } else { value(Value::Int(-7)) })
                .collect();
            let padded = |n: usize| NSPredicate::predicate_with_format(&format!("{}({inner})", "NOT ".repeat(n)), &arguments, &ReleaseRequest::LatestStable);
            let most = (0..MAX_PREDICATE_NESTING).rev().find(|n| padded(*n).is_ok()).unwrap_or_else(|| panic!("{inner}"));
            round_trip(&padded(most).unwrap());
        }
    });
}

// The deepest predicates print, and are read back, on a 1 MB stack in an optimized build (tools/stack-probe.sh measures how little is enough).
#[cfg(not(debug_assertions))]
#[test]
fn deepest_prints_1_mb() {
    let kb: usize = std::env::var("NSP_STACK_KB").ok().and_then(|s| s.parse().ok()).unwrap_or(1024);
    let run = || {
        for format in deepest().iter().chain(&deepest_trees()) {
            let p = compile(format, &[], &named("10.9"));
            round_trip(&p);
            p.encode();
        }
    };
    std::thread::Builder::new().stack_size(kb << 10).spawn(run).unwrap().join().unwrap();
}
