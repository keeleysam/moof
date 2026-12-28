//! spec/foundation/nspredicate/parse.yml, format arguments, the nesting limit and positions.

mod common;

use moof::foundation::{parse_predicate, parse_predicate_with_arguments, Date, NSPredicate, PredicateArgument, ReleaseRequest, Value, MAX_PREDICATE_NESTING};

#[test]
fn parse_spec() {
    let spec = common::yaml("spec/foundation/nspredicate/parse.yml");
    let parses = spec["parses"].as_sequence().expect("parses");
    let fails = spec["fails"].as_sequence().expect("fails");
    assert!(!parses.is_empty() && !fails.is_empty());
    let mut bad = Vec::new();
    for p in parses {
        let p = p.as_str().expect("a parses entry is a string");
        if let Err(e) = parse_predicate(p) {
            bad.push(format!("{p:?} should parse, got {} at {}: {}", e.code, e.position, e.message));
        }
    }
    // A case marked as one NSPredicate parses is a known difference: this library must still refuse it, with its code and position, as every other case here.
    for f in fails {
        let p = common::str_of(f, "predicate");
        let code = common::str_of(f, "code");
        let pos = f["pos"].as_u64().expect("pos") as usize;
        match parse_predicate(&p) {
            Ok(_) => bad.push(format!("{p:?} should fail with {code} at {pos}, but parses")),
            Err(e) if e.code != code || e.position != pos => bad.push(format!("{p:?} should fail with {code} at {pos}, got {} at {}", e.code, e.position)),
            Err(_) => {}
        }
    }
    assert!(bad.is_empty(), "{} of spec/foundation/nspredicate/parse.yml:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn format_arguments() {
    let args = [PredicateArgument::KeyPath("a.b".into()), PredicateArgument::Value(Value::Int(1))];
    let p = parse_predicate_with_arguments("%K == %@", &args).expect("parses");
    assert_eq!(p.format(), "%K == %@");
    // an NSDecimalNumber can't be these, and is 0 for the negative infinity
    let cast = |f: f64| {
        parse_predicate_with_arguments("CAST(%@, 'NSDecimalNumber') == 0", &[PredicateArgument::Value(Value::Real(f))])
            .map(|_| ())
            .map_err(|e| e.code)
    };
    assert_eq!([f64::NAN, f64::INFINITY, 1e300, 1e-300].map(cast), [Err("cast-constant"); 4]);
    assert_eq!([f64::NEG_INFINITY, 1.5e128, 1e-128].map(cast), [Ok(()); 3]);
    // the arguments may also continue a key path and stand for any value
    parse_predicate_with_arguments("x.%K == %@", &[PredicateArgument::KeyPath("y".into()), PredicateArgument::Value(Value::Array(vec![Value::Null]))]).expect("parses");
    parse_predicate_with_arguments("'%K' == '%@' AND 1 == 1 % 1", &[]).expect_err("a lone % is a specifier");
    parse_predicate_with_arguments("'%K' == '%@'", &[]).expect("a specifier in a string is text");
    parse_predicate("a == %%").expect("%% is a literal %");

    let e = parse_predicate("%K == 1").expect_err("no argument");
    assert_eq!((e.code, e.position), ("format-specifier", 0));
    let e = parse_predicate_with_arguments("%K == %@", &[PredicateArgument::KeyPath("a".into())]).expect_err("one argument short");
    assert_eq!((e.code, e.position), ("format-specifier", 6));
    let e = parse_predicate_with_arguments("%K == 1", &[PredicateArgument::Value(Value::Int(1))]).expect_err("a number for %K");
    assert_eq!((e.code, e.position), ("format-argument-kind", 0));
    assert_eq!(e.args, vec![("spec", "%K".to_string()), ("want", "key path".to_string())]);
    let e = parse_predicate_with_arguments("a == %@", &[PredicateArgument::KeyPath("b".into())]).expect_err("a key path for %@");
    assert_eq!((e.code, e.position), ("format-argument-kind", 5));
    let e = parse_predicate_with_arguments("a == %ld", &[PredicateArgument::KeyPath("b".into())]).expect_err("a key path for %ld");
    assert_eq!((e.code, e.position), ("format-argument-kind", 5));
    assert_eq!(e.args, vec![("spec", "%ld".to_string()), ("want", "value".to_string())]);
}

// NSPredicate's other specifiers, as macOS 27.3 takes them with an argument array: each stands for the next argument as it is, whatever type its letter names.
#[test]
fn format_specifiers() {
    let args = [PredicateArgument::Value(Value::String("s".into())), PredicateArgument::Value(Value::Real(0.5))];
    let tree = |format: &str, args: &[PredicateArgument]| {
        moof::foundation::NSPredicate::predicate_with_format(format, args, &moof::foundation::ReleaseRequest::LatestStable)
            .map(|p| p.canonical_format().format)
            .map_err(|e| format!("{format}: {e:?}"))
    };
    let want = tree("a == %@ AND b == %@", &args).unwrap();
    for letter in "diuxXoODUfFeEgGaAcCsSp".chars() {
        for modifier in ["", "h", "hh", "l", "ll", "q", "L", "lq", " ", "#"] {
            assert_eq!(tree(&format!("a == %{modifier}{letter} AND b == %@"), &args).as_ref(), Ok(&want));
        }
    }
    // the specifier is a whole word, whose letters after the first are ignored
    for format in ["a == %dx AND b == %f1", "a == % @ AND b == %\tlf_", "a == (%d)AND b == %@"] {
        assert_eq!(tree(format, &args).as_ref(), Ok(&want));
    }
    let key = [PredicateArgument::KeyPath("a.b".into())];
    for format in ["%K == 1", "%KAND == 1", "%lK == 1", "%K1 == 1", "% K == 1"] {
        assert_eq!(tree(format, &key), tree("a.b == 1", &[]), "{format}");
    }
    // a string argument is a key after a dot and in [ ], and a whole number an index
    assert_eq!(
        tree("a[%d] == 1 AND b[%@] == 1", &[args[0].clone(), PredicateArgument::Value(Value::Int(2))]),
        tree("a['s'] == 1 AND b[2] == 1", &[])
    );
    assert_eq!(tree("a.%@.b == 1", &args), tree("a.'s'.b == 1", &[]));
    // any other value is an expression there, and so is a string with a NUL, which has no text form
    let nul = PredicateArgument::Value(Value::String("a\0b".into()));
    for argument in [&args[1..], &[nul]] {
        for format in ["a.%@ == 1", "a[%@] == 1"] {
            let written = tree(format, argument).unwrap();
            assert_eq!(written.contains('('), format.starts_with("a."), "{written}");
        }
    }
    assert_eq!(tree("a == % %", &[]), tree("a == '%'", &[]));
    assert_eq!(tree("a == '%d'", &[]).unwrap(), "a == \"%d\"");

    for (spec, text) in [
        ("%zd", "%zd"),
        ("%td", "%td"),
        ("%n", "%n"),
        ("%b", "%b"),
        ("%5d", "%5d"),
        ("%.1f", "%."),
        ("%+d", "%+"),
        ("%1$@", "%1"),
        ("%l", "%l"),
        ("%l@", "%l"),
        ("%", "%"),
        ("%é AND 1 == 1", "%é"),
    ] {
        let e = parse_predicate_with_arguments(&format!("a == {spec}"), &args).expect_err(spec);
        assert_eq!((e.code, e.position), ("format-specifier-unsupported", 5), "{spec}");
        assert_eq!(e.args, vec![("spec", text.to_string())]);
    }
    // the word after %d is part of it, so there is no AND here
    assert_eq!(parse_predicate_with_arguments("a == %dAND b == 1", &args).expect_err("%dAND").code, "expected-end");
}

// nesting_limit runs on a thread with a 16 MB stack: an unoptimized build needs about 3 MB for the deepest predicates (MAX_PREDICATE_NESTING), more than the 2 MB a test thread has.
#[test]
fn nesting_limit() {
    std::thread::Builder::new().stack_size(16 << 20).spawn(nesting_limit_cases).unwrap().join().unwrap();
}

fn nesting_limit_cases() {
    assert_eq!(MAX_PREDICATE_NESTING, 256);
    let e = parse_predicate(&"(".repeat(100_000)).expect_err("too deep");
    assert_eq!(e.code, "nesting-too-deep");
    assert_eq!(e.args, vec![("max", "256".to_string())]);
    parse_predicate(&format!("{}a == 1{}", "(".repeat(256), ")".repeat(256))).expect("256 levels parse");
    let e = parse_predicate(&format!("{}a == 1{}", "(".repeat(257), ")".repeat(257))).expect_err("257 levels");
    assert_eq!((e.code, e.position), ("nesting-too-deep", 256));
    // every kind of nesting counts, so none of these runs out of stack
    for deep in [
        format!("a == {}1", "-".repeat(100_000)),
        format!("{}a == 1", "NOT ".repeat(100_000)),
        format!("a == {}", "{".repeat(100_000)),
        format!("a == {}", "abs:(".repeat(100_000)),
    ] {
        assert_eq!(parse_predicate(&deep).expect_err("too deep").code, "nesting-too-deep");
    }
    // a chain nests the tree one level for each link, so a long one fails rather than overflowing the stack when the tree is dropped
    for chain in [
        format!("a == 1{}", "+1".repeat(1_000_000)),
        format!("a{} == 1", ".b".repeat(1_000_000)),
        format!("a{} == 1", "[0]".repeat(1_000_000)),
    ] {
        assert_eq!(parse_predicate(&chain).expect_err("too long").code, "nesting-too-deep");
    }
    let keys = vec!["b"; 1_000_000].join(".");
    assert_eq!(
        parse_predicate_with_arguments("%K == 1", &[PredicateArgument::KeyPath(keys)]).expect_err("too long").code,
        "nesting-too-deep"
    );
    // the budget is the tree's height, so a chain on top of a nested part counts both
    for p in common::too_deep_trees() {
        assert_eq!(parse_predicate(&p).expect_err("too high").code, "nesting-too-deep", "{}...", &p[..40]);
    }
}

#[test]
fn deepest_accepted() {
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(|| {
            for p in common::deepest().iter().chain(&common::deepest_trees()) {
                parse_predicate(p).unwrap_or_else(|e| panic!("{}...: {e}", &p[..40.min(p.len())]));
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

// In an optimized build the deepest predicates parse and drop on a 1 MB stack, the smallest default a caller's thread gets (a Windows main thread), and so do the ones that are too deep or too long. NSP_STACK_KB overrides the size, so tools/stack-probe.sh can find the smallest stack that works on a platform.
#[cfg(not(debug_assertions))]
#[test]
fn deepest_fits_1_mb() {
    std::thread::Builder::new()
        .stack_size(test_stack_kb() * 1024)
        .spawn(|| {
            for p in common::deepest().iter().chain(&common::deepest_trees()) {
                parse_predicate(p).unwrap_or_else(|e| panic!("{}...: {e}", &p[..40.min(p.len())]));
            }
            for p in [
                "(".repeat(100_000),
                format!("a == {}", "(".repeat(100_000)),
                format!("a == 1{}", "+1".repeat(1_000_000)),
                format!("a{} == 1", ".b".repeat(1_000_000)),
                format!("a{} == 1", "[0]".repeat(1_000_000)),
            ]
            .iter()
            .chain(&common::too_deep_trees())
            {
                assert_eq!(parse_predicate(p).expect_err("too deep").code, "nesting-too-deep");
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

// A format that ends anywhere, begins anywhere or has a character missing is read or refused, and never stops the parser.
#[test]
fn a_part_of_a_format_is_read_or_refused() {
    let latest = ReleaseRequest::LatestStable;
    let mut formats: Vec<_> = common::inputs().into_iter().map(|i| (i.format, i.arguments)).filter(|(f, _)| f.len() < 100).collect();
    formats.sort_by(|a, b| a.0.cmp(&b.0));
    formats.dedup_by(|a, b| a.0 == b.0);
    assert!(formats.len() > 2000, "{}", formats.len());
    let part = |format: &str, arguments: &[PredicateArgument]| {
        let read = std::panic::catch_unwind(|| _ = NSPredicate::predicate_with_format(format, arguments, &latest));
        assert!(read.is_ok(), "{format}");
    };
    for (format, arguments) in &formats {
        for (i, c) in format.char_indices() {
            let after = &format[i + c.len_utf8()..];
            part(&format[..i], arguments);
            part(after, arguments);
            part(&format!("{}{after}", &format[..i]), arguments);
        }
    }
}

#[test]
fn positions_count_code_points() {
    let e = parse_predicate("\"😀\" ==").expect_err("no right side");
    let a = parse_predicate("\"a\" ==").expect_err("no right side");
    assert_eq!((e.code, e.position), (a.code, 6));
    assert_eq!(a.code, "expected-value");
    assert_eq!(e.message, "expected a value, found end of predicate");
    assert_eq!(e.args, vec![("found", "end of predicate".to_string())]);
}

#[test]
fn wire_values() {
    let cases = [
        ("null", Value::Null),
        ("true", Value::Bool(true)),
        ("-2", Value::Int(-2)),
        ("\"x\"", Value::String("x".into())),
        (r#"{"real": "1.5"}"#, Value::Real(1.5)),
        (r#"{"real": "4"}"#, Value::Real(4.0)),
        (r#"{"real": "-Inf"}"#, Value::Real(f64::NEG_INFINITY)),
        (r#"{"date": "2001-01-01T00:00:00.5Z"}"#, Value::Date(Date::from_nanoseconds(500_000_000))),
        (r#"{"data": "AAEC/w=="}"#, Value::Data(vec![0, 1, 2, 255])),
        (
            r#"[1, {"dictionary": {"b": [], "a": {"dictionary": {}}}}]"#,
            Value::Array(vec![
                Value::Int(1),
                Value::Dictionary([("a".to_string(), Value::Dictionary(Default::default())), ("b".to_string(), Value::Array(vec![]))].into()),
            ]),
        ),
    ];
    for (json, want) in cases {
        let j: serde_json::Value = serde_json::from_str(json).unwrap();
        let v = Value::from_wire(&j).unwrap_or_else(|e| panic!("{json}: {e}"));
        assert_eq!(v, want, "{json}");
        assert_eq!(v.to_wire(), j, "{json}");
    }
    let nan = Value::from_wire(&serde_json::json!({"real": "NaN"})).unwrap();
    assert!(matches!(nan, Value::Real(f) if f.is_nan()));
    assert_eq!(nan.to_wire(), serde_json::json!({"real": "NaN"}));
    for bad in [
        r#"1.5"#,
        r#"1e3"#,
        r#"18446744073709551615"#,
        r#"{}"#,
        r#"{"real": "1", "date": "x"}"#,
        r#"{"other": 1}"#,
        r#"{"real": "x"}"#,
        r#"{"real": 1.5}"#,
        r#"{"date": "yesterday"}"#,
        r#"{"data": "!"}"#,
        r#"{"dictionary": [1]}"#,
        r#"[{"real": "y"}]"#,
    ] {
        let j: serde_json::Value = serde_json::from_str(bad).unwrap();
        assert!(Value::from_wire(&j).is_err(), "{bad} should be refused");
    }
}

// subquery_not_groups nests SUBQUERY(x, $y, NOT ( ... )) == {} n levels deep, six levels of MAX_PREDICATE_NESTING each: a failed ( group is retried as an expression, which goes back into the predicate through the SUBQUERY.
fn subquery_not_groups(n: usize) -> String {
    format!("{}a == 1{}", "SUBQUERY(x, $y, NOT (".repeat(n), ")) == {}".repeat(n))
}

// A predicate that fails deep inside fails in linear time, not by retrying every ( both ways at every level.
#[test]
fn retries_stay_linear() {
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(|| {
            parse_predicate(&subquery_not_groups(42)).expect("42 levels parse");
            for n in [43, 100] {
                let start = std::time::Instant::now();
                assert_eq!(parse_predicate(&subquery_not_groups(n)).expect_err("too deep").code, "nesting-too-deep");
                if cfg!(not(debug_assertions)) {
                    assert!(start.elapsed() < std::time::Duration::from_secs(1), "{n} levels took {:?}", start.elapsed());
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

// The message names the budget as levels of height, which a parenthesized expression or a function call takes more than one of, not as a count of nested parentheses.
#[test]
fn nesting_message_explains_the_budget() {
    let e = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(|| parse_predicate(&format!("a == {}1{}", "(".repeat(129), ")".repeat(129))).expect_err("too deep"))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(e.code, "nesting-too-deep");
    assert!(!e.message.contains("nests more than"), "{}", e.message);
    assert!(e.message.contains("256 levels high") && e.message.contains("four for a SUBQUERY"), "{}", e.message);
}

#[cfg(not(debug_assertions))]
fn test_stack_kb() -> usize {
    std::env::var("NSP_STACK_KB").ok().and_then(|v| v.parse().ok()).unwrap_or(1024)
}
