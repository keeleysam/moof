//! The Rust half of tools/bench/run.sh: `cargo run --release --example bench -- cases.json`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use serde_json::{json, Value as Json};

use moof::call_json;
use moof::foundation::{evaluate_predicate_json, NSPredicate, ReleaseRequest};

const RUNS: usize = 5;
const RUN: Duration = Duration::from_millis(50);
const THREADS: usize = 8;
const BATCH: usize = 100;

// The wire form of spec/foundation/wire.md, for the values the cases hold: dictionaries are wrapped, a real is written as text and the rest is as it is.
fn wire(value: &Json) -> Json {
    match value {
        Json::Array(items) => items.iter().map(wire).collect(),
        Json::Object(members) => json!({"dictionary": members.iter().map(|(k, v)| (k.clone(), wire(v))).collect::<serde_json::Map<_, _>>()}),
        Json::Number(n) if n.is_f64() => json!({"real": n.to_string()}),
        other => other.clone(),
    }
}

// microseconds is the time one call of f takes, over one run.
fn microseconds(f: &dyn Fn()) -> f64 {
    let start = Instant::now();
    let mut calls = 0;
    while start.elapsed() < RUN {
        for _ in 0..16 {
            f();
        }
        calls += 16;
    }
    start.elapsed().as_secs_f64() * 1e6 / f64::from(calls)
}

// throughput is the calls of f that THREADS threads make together in a second, over one run.
fn throughput(f: &(dyn Fn() + Sync)) -> f64 {
    let start = Instant::now();
    let calls: u64 = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS)
            .map(|_| {
                scope.spawn(|| {
                    let mut calls = 0;
                    while start.elapsed() < RUN {
                        for _ in 0..16 {
                            f();
                        }
                        calls += 16;
                    }
                    calls
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).sum()
    });
    calls as f64 / start.elapsed().as_secs_f64()
}

fn main() {
    let path = std::env::args().nth(1).expect("the path of cases.json");
    let cases: Vec<Json> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for case in &cases {
        let name = case["name"].as_str().unwrap();
        let format = case["format"].as_str().unwrap();
        let object = wire(&case["object"]);
        let request = json!({"format": format, "object": object}).to_string();
        let predicate = NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::LatestStable).unwrap();

        // Compiled calls are those of call_json by the id the library remembers the predicate by, which the bindings make, so that each side reads its object from JSON text.
        let encoding = predicate.encode();
        let id = serde_json::from_str::<Json>(&encoding).unwrap()["derived"]["id"].clone();
        let objects = vec![object; BATCH];
        call_json("evaluate_many", &json!({"compiled": encoding, "objects": [], "remember": true}).to_string());
        let single = json!({"compiled": {"id": id}, "object": objects[0]}).to_string();
        let batch = json!({"compiled": {"id": id}, "objects": objects}).to_string();

        let one_shot = || assert!(black_box(evaluate_predicate_json(black_box(&request))).starts_with(r#"{"result":true"#));
        let compiled = || assert!(black_box(call_json("evaluate", black_box(&single))).starts_with(r#"{"result":true"#));
        let many = || assert_eq!(black_box(call_json("evaluate_many", black_box(&batch))).matches(r#""result":true"#).count(), BATCH);

        let mut best = [f64::MAX, f64::MAX, f64::MAX];
        let mut together: f64 = 0.0;
        for _ in 0..RUNS {
            best[0] = best[0].min(microseconds(&one_shot));
            best[1] = best[1].min(microseconds(&compiled));
            best[2] = best[2].min(microseconds(&many) / BATCH as f64);
            together = together.max(throughput(&compiled));
        }
        println!("{name}\t{}\t{}\t{}\t{together}", best[0], best[1], best[2]);
    }
}
