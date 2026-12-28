//! Choosing the macOS release to behave as: the recorded releases and how a request resolves to one.

use moof::foundation::{evaluate_predicate_json, parse_predicate, releases, resolve_release, Channel, NSPredicate, PredicateOptions, PredicateResult, ReleaseRequest, Value, Variables};
use serde_json::json;

fn named(s: &str) -> ReleaseRequest {
    ReleaseRequest::Named(s.to_string())
}

// picked resolves a request, returning the release's name and the warning codes.
fn picked(r: &ReleaseRequest) -> (String, Vec<&'static str>) {
    let (release, warnings) = resolve_release(r).unwrap_or_else(|e| panic!("{r:?}: {}", e.message));
    (release.name(), warnings.iter().map(|w| w.code).collect())
}

#[test]
fn latest_stable_is_27_2_1() {
    assert_eq!(picked(&ReleaseRequest::LatestStable), ("27.2.1-26B131".to_string(), vec![]));
    assert_eq!(picked(&ReleaseRequest::default()), ("27.2.1-26B131".to_string(), vec![]));
}

#[test]
fn named_forms() {
    for s in ["27.2.1-26B131", "26B131", "27.2.1"] {
        assert_eq!(picked(&named(s)), ("27.2.1-26B131".to_string(), vec![]), "{s}");
    }
    let (rc, warnings) = resolve_release(&named("27.3")).unwrap();
    assert_eq!((rc.name(), warnings), ("27.3-26C60".to_string(), vec![]));
    assert_eq!(rc.channel, Channel::ReleaseCandidate);
    assert_eq!(picked(&named("27")), ("27.2.1-26B131".to_string(), vec![]));
    assert_eq!(picked(&named("10")), ("10.15.8-19H2036".to_string(), vec![]));
    assert_eq!(picked(&named("10.4")), ("10.4.11-8S2167".to_string(), vec![]));
}

#[test]
fn between_recordings() {
    let (release, warnings) = resolve_release(&named("15.5")).unwrap();
    assert_eq!(release.name(), "15.4-24E248");
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].code, "release-not-recorded");
    assert_eq!(warnings[0].args, vec![("requested", "15.5".to_string()), ("used", "15.4-24E248".to_string())]);
    assert_eq!(picked(&named("27.1")), ("27.0.1-26A434".to_string(), vec!["release-not-recorded"]));
    assert_eq!(picked(&named("26.3.2")), ("26.3.1-25D2128".to_string(), vec!["release-not-recorded"]));
    // an unrecorded version falls back to a stable recording; a release candidate is used only when named exactly
    for s in ["28", "27.3.1"] {
        let (release, warnings) = resolve_release(&named(s)).unwrap();
        assert_eq!(release.name(), "27.2.1-26B131", "{s}");
        assert_eq!(
            warnings.iter().map(|w| (w.code, w.args.clone())).collect::<Vec<_>>(),
            vec![("release-not-recorded", vec![("requested", s.to_string()), ("used", "27.2.1-26B131".to_string())])],
            "{s}"
        );
    }
    assert_eq!(picked(&named("27.3")), ("27.3-26C60".to_string(), vec![]));
}

#[test]
fn errors() {
    let code = |s: &str| resolve_release(&named(s)).map(|(r, _)| r.name()).map_err(|e| e.code);
    // The code names Apple's NSPredicate, so a rename of this project leaves it as it is: the test reads only its prefix.
    for s in ["9.0", "10.3.9", "10.3", "1"] {
        let c = code(s);
        assert!(matches!(c, Err(c) if c.starts_with("release-before-")), "{s:?}: {c:?}");
    }
    for s in ["bogus", "", "27.", ".27", "27..1", "27.x", "-27", "27-"] {
        assert_eq!(code(s), Err("release-invalid"), "{s:?}");
    }
}

#[test]
fn table_from_recordings() {
    let all = releases();
    assert_eq!(all.len(), 24);
    assert_eq!(all[0].name(), "10.4.11-8S2167");
    assert_eq!(all[all.len() - 1].name(), "27.3-26C60");
    let mac = all.iter().find(|r| r.macos == "12.7.6").unwrap();
    assert_eq!(
        (mac.build, mac.sdk, mac.deployment_target, mac.arch, mac.channel),
        ("21H1320", "13.1", "12.0", "x86_64", Channel::Stable)
    );
    let tiger = &all[0];
    assert_eq!((tiger.sdk, tiger.deployment_target, tiger.arch), ("10.4u", "10.4", "i386"));
}

// as_release evaluates a predicate against nil with no variables, behaving as the release named.
fn as_release(format: &str, release: &str) -> PredicateResult {
    let options = PredicateOptions {
        release: named(release),
        ..PredicateOptions::default()
    };
    parse_predicate(format).unwrap().evaluate(&Value::Null, &Variables::new(), &options)
}

fn codes(e: &PredicateResult) -> Vec<(&'static str, String)> {
    e.warnings.iter().map(|w| (w.code, w.args.iter().map(|a| a.1.clone()).collect::<Vec<_>>().join(" "))).collect()
}

#[test]
fn evaluation_behaves_as_release() {
    let latest = parse_predicate("1 == 1").unwrap().evaluate(&Value::Null, &Variables::new(), &PredicateOptions::default());
    assert_eq!((latest.outcome.clone(), latest.release.name(), latest.warnings.len()), (Ok(true), "27.2.1-26B131".to_string(), 0));

    let between = as_release("1 == 1", "15.5");
    assert_eq!((between.outcome.clone(), between.release.name()), (Ok(true), "15.4-24E248".to_string()));
    assert_eq!(codes(&between), vec![("release-not-recorded", "15.5 15.4-24E248".to_string())]);

    assert_eq!(as_release("1 == 1", "bogus").outcome.map_err(|e| e.code), Err("release-invalid"));

    // a rule that depends on the Mac says so
    let tiger = as_release("CAST(CAST(0, 'NSDate'), 'NSString') == '2001-01-01 00:00:00 +0000'", "10.4");
    assert_eq!(tiger.outcome, Ok(false));
    assert_eq!(codes(&tiger), vec![("release-rule-unconfirmed", "a-dates-description-has-the-form-2001-01".to_string())]);
    // and one that is recorded doesn't
    let tiger = as_release("'a' <= 'İ'", "10.4");
    assert_eq!((tiger.outcome, tiger.warnings.len()), (Ok(true), 0));
    let now = as_release("'a' <= 'İ'", "27");
    assert_eq!((now.outcome, now.warnings.len()), (Ok(false), 0));

    let crash = as_release("count:() == 0", "10.5.8").outcome.unwrap_err();
    assert_eq!((crash.code, crash.args), ("release-crashes", vec![("release", "10.5.8-9L31a".to_string())]));
    assert_eq!(as_release("count:() == 0", "10.7").outcome.map_err(|e| e.code), Err("function-arguments"));

    let refused = as_release("1 ==[c] 1", "10.4").outcome.unwrap_err();
    assert!(!refused.message.contains("yml"), "{}", refused.message);
    assert_eq!((refused.code, refused.args[1].1.as_str()), ("release-doesnt-parse", "comparison-options-c-d-cd-n-x-c-parse"));
    assert_eq!(as_release("1 ==[c] 1", "10.6").outcome, Ok(true));
    // the parse error comes first, even in a clause NSPredicate wouldn't reach
    assert_eq!(
        as_release("FALSEPREDICATE AND CAST(TRUE, 'NSNumber') == YES", "13").outcome.map_err(|e| e.code),
        Err("release-doesnt-parse")
    );
    assert_eq!(as_release("CAST(TRUE, 'NSNumber') == YES", "14").outcome, Ok(true));

    // 10.4 substitutes every variable before it evaluates
    assert_eq!(as_release("FALSEPREDICATE AND $x == 1", "10.4").outcome.map_err(|e| e.code), Err("release-raises"));
    assert_eq!(as_release("FALSEPREDICATE AND $x == 1", "10.5").outcome, Ok(false));
}

#[test]
fn trailing_zeros_are_ignored() {
    // a version written with extra .0 components is the same version, down to the two components of a series such as 27.0
    for (s, want) in [
        ("27.3.0", "27.3-26C60"),
        ("27.2.1.0.0", "27.2.1-26B131"),
        ("26.0.0", "26.0-25A354"),
        ("27.0.0", "27.0.1-26A434"),
        ("27.0", "27.0.1-26A434"),
    ] {
        assert_eq!(picked(&named(s)), (want.to_string(), vec![]), "{s}");
    }
    assert_eq!(picked(&named("26")), ("26.6.2-25G83".to_string(), vec![]));
}

#[test]
fn older_than_every_recording() {
    // 10.4.5 is after NSPredicate arrived but before the oldest recording, so the oldest one is used and the warning says so
    let (release, warnings) = resolve_release(&named("10.4.5")).unwrap();
    assert_eq!(release.name(), "10.4.11-8S2167");
    assert_eq!(
        warnings.iter().map(|w| (w.code, w.args.clone())).collect::<Vec<_>>(),
        vec![("release-older-than-recordings", vec![("requested", "10.4.5".to_string()), ("used", "10.4.11-8S2167".to_string())])]
    );
    assert!(warnings[0].message.contains("oldest recorded release"), "{}", warnings[0].message);
    assert!(!warnings[0].message.contains("before it"), "{}", warnings[0].message);
}

// On a release where UNION and TERNARY are still keys, a format with the operator isn't called a mistake. One that is wrong for every release keeps its error and where it is.
#[test]
fn an_operator_that_a_release_does_not_have_is_named_so() {
    let code = |format: &str, release: &str| {
        let e = NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::Named(release.into())).err();
        let one_shot: serde_json::Value = serde_json::from_str(&evaluate_predicate_json(&json!({"format": format, "object": {"dictionary": {}}, "release": release}).to_string())).unwrap();
        let (code, position) = e.map_or(("", None), |e| (e.code, e.position));
        if !code.is_empty() {
            assert_eq!(
                (one_shot["error"]["code"].as_str(), one_shot["error"]["position"].as_u64()),
                (Some(code), position.map(|p| p as u64)),
                "{format} on {release}"
            );
        }
        (code, position)
    };
    let refused = ("release-doesnt-parse", None);
    for (format, on_10_4, on_10_5) in [
        ("a UNION b == a", refused, ("", None)),
        ("a == b intersect {1} OR (a MINUS b).@count == 1", refused, ("", None)),
        ("TERNARY(i > 3, 1, 2) == 1", refused, refused),
        ("a UNION TERNARY(a == b, a, b) == a", refused, refused),
        // the word is a key there
        ("minus == 1 AND ternary == 2", ("", None), ("keyword-not-value", Some(0))),
        ("a UNION b", ("expected-comparison-operator", Some(2)), ("expected-comparison-operator", Some(9))),
        ("TERNARY(i > 3, 1) == 1", ("unclosed-call", Some(10)), ("unclosed-call", Some(10))),
        ("a == == 1", ("expected-value", Some(5)), ("expected-value", Some(5))),
        // the release ends this key at the \\u, and that is no operator
        ("a.'\\u0041' == 1", ("", None), ("", None)),
    ] {
        assert_eq!((code(format, "10.4.11"), code(format, "10.5.8")), (on_10_4, on_10_5), "{format}");
        assert_ne!(code(format, "10.6.8").0, "release-doesnt-parse", "{format}");
    }
}
