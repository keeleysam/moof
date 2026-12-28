//! Equality and hashes of the nodes of a view, by the rule of spec/foundation/wire.md.

use std::collections::{BTreeMap, HashSet};

use moof::call_json;
use moof::foundation::view::{self, NSComparisonPredicate, NSCompoundPredicate, NSCompoundPredicateType, NSExpression, NSExpressionType, NSPredicate as View};
use moof::foundation::{NSPredicate, ReleaseRequest, Value};

mod common;

// fnv is 64-bit FNV-1a, whose known answers are checked below.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}

fn text(s: &str) -> Vec<u8> {
    [&(s.len() as u64).to_le_bytes(), s.as_bytes()].concat()
}

fn constant(v: Value) -> NSExpression {
    NSExpression::ConstantValue(v)
}

fn key(s: &str) -> NSExpression {
    NSExpression::KeyPath(s.to_string())
}

fn view_of(format: &str) -> View {
    NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::LatestStable).unwrap().view()
}

#[test]
fn a_hash_is_of_these_bytes() {
    assert_eq!((fnv(b""), fnv(b"a"), fnv(b"foobar")), (0xcbf29ce484222325, 0xaf63dc4c8601ec8c, 0x85944171f73967e8));
    let one = 1_u64.to_le_bytes();
    let path = fnv(&[vec![3], text("a.b")].concat());
    assert_eq!(key("a.b").strict_hash(), path);
    // the example of spec/foundation/wire.md
    assert_eq!(path, 0x253a_a982_ee98_6c08);
    assert_eq!(NSExpression::EvaluatedObject.strict_hash(), fnv(&[1]));
    for (value, bytes) in [
        (Value::Null, vec![0]),
        (Value::Bool(true), vec![1, 1]),
        (Value::Int(-2), [vec![2], (-2_i64).to_le_bytes().to_vec()].concat()),
        (Value::Real(1.5), [vec![3], 1.5_f64.to_bits().to_le_bytes().to_vec()].concat()),
        (Value::Real(-f64::NAN), vec![3, 0, 0, 0, 0, 0, 0, 0xf8, 0x7f]),
        (Value::String("é".into()), [vec![4], text("é")].concat()),
        (
            Value::from_wire(&serde_json::json!({"date": "2001-01-01T01:00:00.50+01:00"})).unwrap(),
            [vec![5], text("2001-01-01T00:00:00.5Z")].concat(),
        ),
        (Value::Data(vec![0, 255]), [&[6][..], &2_u64.to_le_bytes(), &[0, 255]].concat()),
        (Value::Array(vec![Value::Null, Value::Bool(false)]), [&[7][..], &2_u64.to_le_bytes(), &[0, 1, 0]].concat()),
        (
            // U+FFFF comes before U+10000, which it doesn't in UTF-16
            Value::Dictionary(BTreeMap::from([("\u{10000}".into(), Value::Null), ("\u{ffff}".into(), Value::Bool(true))])),
            [&[8][..], &2_u64.to_le_bytes(), &text("\u{ffff}"), &[1, 1], &text("\u{10000}"), &[0]].concat(),
        ),
    ] {
        assert_eq!(constant(value.clone()).strict_hash(), fnv(&[vec![0], bytes].concat()), "{value:?}");
    }
    let function = |operand: Option<NSExpression>| NSExpression::Function {
        function: "f:".into(),
        operand: operand.map(Box::new),
        arguments: vec![key("a.b")],
        class_name: None,
    };
    let of = |operand: u64| fnv(&[&[4][..], &text("f:"), &operand.to_le_bytes(), &one, &path.to_le_bytes()].concat());
    assert_eq!((function(None).strict_hash(), function(Some(key("a.b"))).strict_hash()), (of(0), of(path)));

    let truth = fnv(&[130, 1]);
    assert_eq!(View::Constant(true).strict_hash(), truth);
    let not = View::Compound(NSCompoundPredicate {
        compound_predicate_type: NSCompoundPredicateType::Not,
        subpredicates: vec![View::Constant(true)],
    });
    assert_eq!(not.strict_hash(), fnv(&[&[129][..], &[0; 8], &one, &truth.to_le_bytes()].concat()));
    let View::Comparison(c) = view_of("a.b ==[c] a.b") else { panic!() };
    let numbers = [0, 4, 1_u64].map(u64::to_le_bytes).concat();
    assert_eq!(View::Comparison(c).strict_hash(), fnv(&[&[128][..], &path.to_le_bytes(), &path.to_le_bytes(), &numbers].concat()));
    let symbol = NSExpression::Unnamed {
        class_name: "NSSymbolicExpression".into(),
        expression_type: NSExpressionType(11),
        text: "FIRST".into(),
    };
    assert_eq!(symbol.strict_hash(), fnv(&[&[131][..], &text("NSSymbolicExpression"), &11_u64.to_le_bytes(), &text("FIRST")].concat()));
}

#[test]
fn equality_tells_types_and_bits_apart() {
    let list = |v: Value| Value::Array(vec![v]);
    let values = [
        Value::Int(1),
        Value::Real(1.0),
        Value::Bool(true),
        Value::String("1".into()),
        Value::Data(b"1".to_vec()),
        Value::Null,
        Value::Real(f64::NAN),
        Value::Real(0.0),
        Value::Real(-0.0),
        Value::Int(0),
        Value::Array(vec![]),
        Value::Dictionary(BTreeMap::new()),
    ];
    let mut all: Vec<NSExpression> = values.iter().cloned().map(constant).collect();
    all.extend(values.iter().cloned().map(list).map(constant));
    all.extend(values.iter().map(|v| constant(Value::Dictionary(BTreeMap::from([("k".into(), v.clone())])))));
    all.extend([
        key("1"),
        NSExpression::Variable("1".into()),
        NSExpression::Aggregate(vec![]),
        NSExpression::EvaluatedObject,
        NSExpression::AnyKey,
    ]);
    for (i, a) in all.iter().enumerate() {
        for (j, b) in all.iter().enumerate() {
            assert_eq!((a == b, a.strict_hash() == b.strict_hash()), (i == j, i == j), "{a:?} {b:?}");
        }
    }
    assert_eq!(all.iter().cloned().collect::<HashSet<_>>().len(), all.len());
    let other = f64::from_bits(f64::NAN.to_bits() ^ 1 << 63 | 5);
    assert!(other.is_nan());
    assert_eq!(constant(list(Value::Real(f64::NAN))), constant(list(Value::Real(other))));
    assert_eq!(constant(Value::Real(f64::NAN)).strict_hash(), constant(Value::Real(other)).strict_hash());
}

#[test]
fn equality_of_predicates_is_of_every_field() {
    let formats = [
        "a == 1",
        "b == 1",
        "a == 2",
        "a != 1",
        "a ==[c] 1",
        "ANY a == 1",
        "NOT a == 1",
        "a == 1 AND a == 1",
        "a == 1 OR a == 1",
        "TRUEPREDICATE",
        "FALSEPREDICATE",
    ];
    let all: Vec<View> = formats.iter().map(|f| view_of(f)).collect();
    for (i, a) in all.iter().enumerate() {
        for (j, b) in all.iter().enumerate() {
            assert_eq!((a == b, a.strict_hash() == b.strict_hash()), (i == j, i == j), "{a:?} {b:?}");
        }
    }
    assert_eq!(all.iter().cloned().collect::<HashSet<_>>().len(), all.len());
    // a comparison on its own is a type of its own
    let comparisons: HashSet<NSComparisonPredicate> = all.iter().filter_map(|p| if let View::Comparison(c) = p { Some(c.clone()) } else { None }).collect();
    assert_eq!(comparisons.len(), 6);
}

/*
constant_bytes is what a constant in the JSON of spec/foundation/wire.md is hashed by, and is the same for two that are equal. It is written from the words there for a set and has nothing of the library, as a binding would have it.

A date is taken as it is written, so this is only for those in the form that the library writes.
*/
fn constant_bytes(v: &serde_json::Value) -> Vec<u8> {
    use serde_json::Value as J;
    let number = |n: usize| (n as u64).to_le_bytes().to_vec();
    match v {
        J::Null => vec![0],
        J::Bool(b) => vec![1, (*b).into()],
        J::Number(n) => [vec![2], n.as_i64().unwrap().to_le_bytes().to_vec()].concat(),
        J::String(s) => [vec![4], text(s)].concat(),
        J::Array(a) => [vec![7], number(a.len()), a.iter().flat_map(constant_bytes).collect()].concat(),
        J::Object(o) => match o.iter().next().map(|(tag, v)| (tag.as_str(), v)).unwrap() {
            ("real", J::String(s)) => {
                let bits = if s == "NaN" { 0x7ff8_0000_0000_0000 } else { s.parse::<f64>().unwrap().to_bits() };
                [vec![3], bits.to_le_bytes().to_vec()].concat()
            }
            // the only dates there that aren't in the library's form
            ("date", J::String(s)) => {
                let own = match s.as_str() {
                    "2026-01-01T02:00:00.500+02:00" => "2026-01-01T00:00:00.5Z",
                    "2025-12-31T19:00:00.000-05:00" => "2026-01-01T00:00:00Z",
                    own => own,
                };
                [vec![5], text(own)].concat()
            }
            ("data", J::String(s)) if s == "AQ==" => [vec![6], number(1), vec![1]].concat(),
            ("dictionary", J::Object(m)) => {
                let members: BTreeMap<_, _> = m.iter().collect();
                let bytes = members.iter().flat_map(|(k, v)| [text(k), constant_bytes(v)].concat()).collect();
                [vec![8], number(m.len()), bytes].concat()
            }
            ("set", J::Array(a)) => {
                let different: HashSet<Vec<u8>> = a.iter().map(constant_bytes).collect();
                let sum = different.iter().fold(0, |sum: u64, item| sum.wrapping_add(fnv(item)));
                [vec![10], number(different.len()), sum.to_le_bytes().to_vec()].concat()
            }
            other => panic!("{other:?}"),
        },
    }
}

// Two constants are equal and have the hashes that spec/foundation/nspredicate/fixtures/node-equality.json says, by the library and by the words of spec/foundation/wire.md.
#[test]
fn sets_are_equal_and_hashed_in_any_order() {
    let pairs: Vec<serde_json::Value> = serde_json::from_str(&common::read("spec/foundation/nspredicate/fixtures/node-equality.json")).unwrap();
    let mut counts = [0, 0];
    for pair in &pairs {
        let equal = pair["equal"].as_bool().unwrap();
        counts[usize::from(equal)] += 1;
        let [a, b] = ["a", "b"].map(|side| {
            let node = constant(Value::from_wire(&pair[side]).unwrap());
            let hash = pair[format!("hash_{side}")].as_str().unwrap();
            assert_eq!(format!("{:016x}", node.strict_hash()), hash, "{}", pair["id"]);
            assert_eq!(format!("{:016x}", fnv(&[vec![0], constant_bytes(&pair[side])].concat())), hash, "{}", pair["id"]);
            node
        });
        assert_eq!((a == b, b == a), (equal, equal), "{}", pair["id"]);
    }
    assert!(counts.iter().all(|n| *n > 15), "{counts:?}");
    // the example of spec/foundation/wire.md
    let example = constant(Value::from_wire(&serde_json::json!({"set": [1, 2]})).unwrap());
    assert!(common::read("spec/foundation/wire.md").contains(&format!("Its hash is `{:016x}`.", example.strict_hash())));
}

/*
Each view in the fixtures is what the text of the line's request or response begins with, and has its hash beside it. It is written back as it is there.

A view of a kind that can't be compiled yet has a hash too, so every kind of node there is has one.
*/
#[test]
fn the_fixtures_have_the_hashes() {
    let (mut views, mut hashes) = (0, HashSet::new());
    let mut kinds = HashSet::new();
    for line in common::read("spec/foundation/nspredicate/fixtures/view.ndjson").lines() {
        let line: serde_json::Value = serde_json::from_str(line).unwrap();
        let Some(hash) = line["hash"].as_str() else { continue };
        let call: serde_json::Value = serde_json::from_str(line["request"].as_str().unwrap()).unwrap();
        let (request, response) = (call["request"].as_str().unwrap(), line["response"].as_str().unwrap());
        let holder = if response.starts_with(r#"{"view":"#) { response } else { request };
        let view = serde_json::from_str::<serde_json::Value>(holder).unwrap()["view"].take();
        for node in view["nodes"].as_array().unwrap() {
            kinds.insert(node.as_object().unwrap().keys().next().unwrap().clone());
        }
        let (text, found) = view::text_and_hash(&view.to_string()).expect("a view");
        assert_eq!(format!("{found:016x}"), hash, "{}", line["id"]);
        assert!(holder.starts_with(&format!(r#"{{"view":{text}"#)), "{}", line["id"]);
        views += 1;
        hashes.insert(found);
    }
    assert!(views > 1200 && hashes.len() > 500, "{views} views, {} hashes", hashes.len());
    assert_eq!(kinds.len(), 16);
    assert_eq!(view::text_and_hash(r#"{"nodes":[],"root":0}"#), None);
    assert!(call_json("view", "{}").contains("error"));
}
