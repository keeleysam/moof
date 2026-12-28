//! Every recording of spec/foundation/nspredicate/apple-answers/, reproduced by behaving as its release.

mod common;

use serde_json::Value as J;
use serde_yaml::Value as Y;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use moof::foundation::{parse_predicate, PredicateOptions, ReleaseRequest, Value, Variables};

/// Outcome is an answer as the comparison sees it: a boolean, or the phase an error happened in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Bool(bool),
    Parse,
    Evaluate,
    Crashed,
}

// apple reads a recorded answer.
fn apple(a: &J) -> Outcome {
    if let Some(b) = a["result"].as_bool() {
        return Outcome::Bool(b);
    }
    let e = a["error"].as_str().expect("an answer has a result or an error");
    if e.starts_with("parse: ") {
        Outcome::Parse
    } else if e.starts_with("evaluate: ") {
        Outcome::Evaluate
    } else if e.starts_with("crashed: ") {
        Outcome::Crashed
    } else {
        panic!("an error starts with parse:, evaluate: or crashed:, not {e:?}")
    }
}

// ours answers a question as the release named.
fn ours(format: &str, variables: &Variables, release: &str) -> Outcome {
    let p = match parse_predicate(format) {
        Ok(p) => p,
        Err(_) => return Outcome::Parse,
    };
    let options = PredicateOptions {
        release: ReleaseRequest::Named(release.to_string()),
        ..PredicateOptions::default()
    };
    let e = p.evaluate(&Value::Null, variables, &options);
    assert_eq!(e.release.name(), release, "{release} resolves to itself");
    match e.outcome {
        Ok(b) => Outcome::Bool(b),
        Err(e) if e.code == "release-doesnt-parse" => Outcome::Parse,
        Err(e) if e.code == "release-crashes" => Outcome::Crashed,
        Err(_) => Outcome::Evaluate,
    }
}

/// Recording is one file of spec/foundation/nspredicate/apple-answers/: its name, and each answer as (question index, outcome).
struct Recording {
    name: String,
    answers: Vec<(usize, Outcome)>,
}

/// Question is a recorded question, with the key it is listed under: its format and its variables as JSON text.
struct Question {
    key: (String, String),
    format: String,
    variables: Variables,
}

// load reads every recording, with the questions shared between them.
fn load() -> (Vec<Question>, Vec<Recording>) {
    let mut paths: Vec<_> = std::fs::read_dir(common::repo("spec/foundation/nspredicate/apple-answers"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    let mut questions = Vec::new();
    let mut index: HashMap<(String, String), usize> = HashMap::new();
    let mut recordings = Vec::new();
    for p in paths {
        let j: J = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let name = format!("{}-{}", j["macos"].as_str().unwrap(), j["build"].as_str().unwrap());
        let mut answers = Vec::new();
        for a in j["answers"].as_array().unwrap() {
            let format = a["format"].as_str().unwrap().to_string();
            let variables = a.get("variables").cloned().unwrap_or_else(|| serde_json::json!({}));
            let key = (format.clone(), variables.to_string());
            let i = *index.entry(key.clone()).or_insert_with(|| {
                let variables = variables.as_object().unwrap().iter().map(|(k, v)| (k.clone(), Value::from_wire(v).unwrap())).collect();
                questions.push(Question { key, format, variables });
                questions.len() - 1
            });
            answers.push((i, apple(a)));
        }
        recordings.push(Recording { name, answers });
    }
    (questions, recordings)
}

// variables_key writes a YAML mapping of variables as the JSON text a question's key has.
fn variables_key(y: Option<&Y>) -> String {
    match y {
        Some(y) if !y.is_null() => serde_json::to_value(y).unwrap().to_string(),
        _ => "{}".to_string(),
    }
}

/// Listed is a difference listed in spec/foundation/nspredicate/: where it is listed, and the recordings it is listed for (None: every recording that answers as the reference does).
struct Listed {
    place: String,
    recordings: Option<BTreeSet<String>>,
}

// listed reads the known differences of spec/foundation/nspredicate/eval.yml and spec/foundation/nspredicate/parse.yml, by question key (a parse.yml case by its format alone), and the entries of spec/foundation/nspredicate/recording-differences.yml.
fn listed() -> (HashMap<(String, String), Listed>, HashMap<String, Listed>) {
    let mut by_key = HashMap::new();
    let mut by_format = HashMap::new();
    for c in common::yaml("spec/foundation/nspredicate/eval.yml")["cases"].as_sequence().unwrap() {
        if c.get("known_difference").is_some() && c["object"].is_null() {
            let key = (common::str_of(c, "format"), variables_key(c.get("variables")));
            by_key.insert(
                key,
                Listed {
                    place: format!("spec/foundation/nspredicate/eval.yml {}", common::str_of(c, "id")),
                    recordings: None,
                },
            );
        }
    }
    for c in common::yaml("spec/foundation/nspredicate/parse.yml")["fails"].as_sequence().unwrap() {
        // the marker is the field whose value is parses, read without spelling its name (Apple's NSPredicate), which a rename of this project would change
        if c.as_mapping().is_some_and(|m| m.values().any(|v| v.as_str() == Some("parses"))) {
            let format = common::str_of(c, "predicate");
            by_format.insert(
                format.clone(),
                Listed {
                    place: format!("spec/foundation/nspredicate/parse.yml {format:?}"),
                    recordings: None,
                },
            );
        }
    }
    for (i, d) in common::yaml("spec/foundation/nspredicate/recording-differences.yml")["differences"]
        .as_sequence()
        .unwrap()
        .iter()
        .enumerate()
    {
        let key = (common::str_of(d, "format"), variables_key(d.get("variables")));
        assert!(
            !common::str_of(d, "reason").is_empty(),
            "spec/foundation/nspredicate/recording-differences.yml entry {i} needs a reason"
        );
        let recordings: BTreeSet<String> = d["recordings"].as_sequence().expect("recordings").iter().map(|r| r.as_str().unwrap().to_string()).collect();
        let l = Listed {
            place: format!("spec/foundation/nspredicate/recording-differences.yml entry {i} ({:?})", key.0),
            recordings: Some(recordings),
        };
        assert!(
            by_key.insert(key, l).is_none(),
            "spec/foundation/nspredicate/recording-differences.yml entry {i} repeats a listed question"
        );
    }
    (by_key, by_format)
}

// A recorded question nests 300 parentheses, past the nesting limit, and an unoptimized build needs more than the test thread's stack to reach it.
#[test]
fn every_recording_reproduced() {
    std::thread::Builder::new().stack_size(16 << 20).spawn(reproduce).unwrap().join().unwrap();
}

fn reproduce() {
    let reference = common::str_of(&common::yaml("spec/foundation/nspredicate/apple-version-differences.yml"), "reference");
    let (questions, recordings) = load();
    assert_eq!(recordings.len(), 24);
    let refs: HashMap<usize, Outcome> = recordings.iter().find(|r| r.name == reference).expect("the reference recording").answers.iter().cloned().collect();
    let (by_key, by_format) = listed();
    let mut failures = Vec::new();
    // used: each listing that applied to a recorded answer (for spec/foundation/nspredicate/recording-differences.yml, per recording), with whether one of those answers differed
    let mut used: BTreeMap<(String, String), bool> = BTreeMap::new();
    let mut counts = Vec::new();
    for rec in &recordings {
        let mut matched = 0;
        // excused: the answers that differ, by the file that lists them
        let mut excused: BTreeMap<&str, usize> = BTreeMap::new();
        for &(qi, want) in &rec.answers {
            let q = &questions[qi];
            let got = ours(&q.format, &q.variables, &rec.name);
            let listing = by_key.get(&q.key).or_else(|| by_format.get(&q.format));
            // A known difference of eval.yml or parse.yml is Apple's reference answer, so it applies where the recording answers as the reference does.
            let applies = listing.filter(|l| match &l.recordings {
                Some(names) => names.contains(&rec.name),
                None => refs.get(&qi) == Some(&want),
            });
            if let Some(l) = applies {
                let per = if l.recordings.is_some() { rec.name.clone() } else { String::new() };
                let differs = used.entry((l.place.clone(), per)).or_insert(false);
                *differs |= got != want;
            }
            if got == want {
                matched += 1;
            } else if let Some(l) = applies {
                *excused.entry(l.place.split(' ').next().unwrap()).or_insert(0) += 1;
            } else {
                failures.push(format!("{}: {:?} (variables {}): Apple {want:?}, this library {got:?}", rec.name, q.format, q.key.1));
            }
        }
        counts.push(format!("{}: {} answers, {matched} matched, listed {excused:?}", rec.name, rec.answers.len()));
    }
    for ((place, rec), differs) in &used {
        if !differs {
            failures.push(format!("{place} is listed as a difference {rec}, but every recorded answer it applies to now agrees"));
        }
    }
    for l in by_key.values() {
        for rec in l.recordings.iter().flatten() {
            if !used.contains_key(&(l.place.clone(), rec.clone())) {
                failures.push(format!("{} names {rec}, which doesn't answer it", l.place));
            }
        }
    }
    println!("{}", counts.join("\n"));
    if let Ok(path) = std::env::var("MOOF_RECORDING_FAILURES") {
        std::fs::write(path, failures.join("\n")).unwrap();
    }
    assert!(
        failures.is_empty(),
        "{} failures, first ones:\n{}",
        failures.len(),
        failures.iter().take(1000).cloned().collect::<Vec<_>>().join("\n")
    );
}

// The last consonant of a Devanagari syllable is found in it up to macOS 14, and the first isn't. None of the recordings of spec/foundation/nspredicate/apple-answers/ asks this.
#[test]
fn indic_syllables_are_divided_up_to_14() {
    let text = "\u{915}\u{94D}\u{937}";
    for (release, divided) in [
        ("10.6.8-10K549", true),
        ("12.7.6-21H1320", true),
        ("13.7.4-22H420", true),
        ("14.8.7-23J520", true),
        ("26.6.2-25G83", false),
        ("27.3-26C60", false),
    ] {
        let finds = |part: &str| ours(&format!("'{text}' CONTAINS '{part}'"), &Variables::new(), release);
        assert_eq!([finds("\u{937}"), finds("\u{915}")], [Outcome::Bool(divided), Outcome::Bool(!divided)], "{release}");
    }
}

#[test]
fn every_difference_has_a_switch() {
    let file: BTreeSet<String> = common::yaml("spec/foundation/nspredicate/apple-version-differences.yml")["differences"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(|d| common::str_of(d, "id"))
        .collect();
    assert_eq!(file.len(), 99);
    let re = regex_lite_ids(&common::read("rust/core/src/foundation/behavior.rs"));
    assert_eq!(re, file, "behavior.rs declares a switch for each difference, by id");
}

// regex_lite_ids collects the ids behavior.rs declares, each written as id: "...".
fn regex_lite_ids(src: &str) -> BTreeSet<String> {
    src.match_indices("id: \"").map(|(i, m)| src[i + m.len()..].split('"').next().unwrap().to_string()).collect()
}
