//! Every predicate and expression of spec/foundation/nspredicate/apple-recordings/ taken apart as each release that was asked for it, against NSPredicate's own, and put together again. What the library has otherwise is in spec/foundation/nspredicate/view-differences.yml, with the reason.

use moof::call_json;
use moof::foundation::view::{self, NSExpression, NSPredicate as View};
use moof::foundation::{CompiledExpression, Date, NSPredicate, PredicateArgument, ReleaseRequest, Value, Variables};

use serde_json::{json, Value as J};
use serde_yaml::Value as Y;
use std::collections::BTreeMap;

mod common;
#[path = "common/nested.rs"]
#[allow(dead_code)]
mod nested;

use common::{answers, constant, has_other_values, json_of as read, place_of, recorded, recordings, Recording};

const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../spec/foundation/nspredicate/");

/// What a question gives a release.
enum Given {
    Format(String),
    /// a view as text
    View(String),
    Expression(String),
}

/// Asked is a question with the trees that releases gave for it. A date outside of the years 0000 to 9999 isn't a value of this library's, so a question with one has nothing here where it is.
struct Asked {
    id: String,
    given: Given,
    arguments: Option<Vec<PredicateArgument>>,
    object: Option<Value>,
    variables: Option<Variables>,
    trees: Vec<(J, Vec<usize>)>,
    /// what predicateWithSubstitutionVariables: gave for them, {"text", "tree"} or {"raises"}
    substituted: Vec<(J, Vec<usize>)>,
}

impl Asked {
    // compiled is the predicate as a release has it, or the code of the error.
    fn compiled(&self, release: &ReleaseRequest) -> Result<NSPredicate, String> {
        let arguments = self.arguments.as_ref().ok_or("a date")?;
        match &self.given {
            Given::Format(format) => NSPredicate::predicate_with_format(format, arguments, release).map_err(|e| e.code.to_string()),
            Given::View(view) => {
                let ReleaseRequest::Named(release) = release else { unreachable!() };
                let made = read(&call_json("compile_view", &format!(r#"{{"view":{view},"release":"{release}"}}"#)));
                let text = made["compiled"].as_str().ok_or_else(|| made["error"]["code"].as_str().unwrap().to_string())?;
                Ok(NSPredicate::decode(text).unwrap())
            }
            Given::Expression(_) => Err("an expression".into()),
        }
    }

    // compared says whether a release's tree is the one here, or what is here instead: the view, or the code of the error.
    fn compared(&self, tree: &J, release: &ReleaseRequest) -> Result<(), (&'static str, String)> {
        let (same, ours) = match &self.given {
            Given::Expression(format) => {
                let made = self
                    .arguments
                    .as_ref()
                    .ok_or("a date")
                    .and_then(|a| CompiledExpression::compile(format, a, release).map_err(|e| e.code));
                let view = made.map_err(|code| ("not read", code.to_string()))?.view();
                (expression(tree, &view), format!("{view:?}"))
            }
            _ => {
                let view = self.compiled(release).map_err(|code| ("not read", code))?.view();
                (predicate(tree, &view), format!("{view:?}"))
            }
        };
        if same {
            Ok(())
        } else {
            Err(("another shape", ours))
        }
    }

    fn written(&self) -> &str {
        match &self.given {
            Given::Format(text) | Given::View(text) | Given::Expression(text) => text,
        }
    }

    // read is the question of a line, or None where a request can't have one of its values.
    fn read(line: &str, releases: &[Recording]) -> Option<Asked> {
        let q = read(line);
        let request = Some(&q["request"]).filter(|r| !has_other_values(r))?;
        let value = |j: &J| Value::from_wire(j).ok();
        let argument = |a: &J| match a["keypath"].as_str() {
            Some(path) => Some(PredicateArgument::KeyPath(path.to_string())),
            None => value(&a["value"]).map(PredicateArgument::Value),
        };
        let answers = |kind: &str| answers(&q, kind, releases);
        Some(Asked {
            id: q["id"].as_str().unwrap().to_string(),
            given: match (&request["format"], &request["expression"]) {
                (J::String(format), _) => Given::Format(format.clone()),
                (_, J::String(format)) => Given::Expression(format.clone()),
                _ => Given::View(nested::by_selectors(request["view"].clone()).to_string()),
            },
            arguments: request["arguments"].as_array().into_iter().flatten().map(argument).collect(),
            object: value(&request["object"]),
            variables: request["variables"].as_object().into_iter().flatten().map(|(name, v)| Some((name.clone(), value(v)?))).collect(),
            trees: answers("tree"),
            substituted: answers("substituted"),
        })
    }
}

// each_asked calls one with every question that has a tree, on a few threads, and gives what it finds. There are 20,000 of them, some too deep for a thread's usual stack in an unoptimized build.
fn each_asked<T: Send>(one: impl Fn(&Asked, &[ReleaseRequest]) -> Vec<T> + Sync) -> Vec<T> {
    let recordings = recordings();
    let releases: Vec<_> = recordings.iter().map(|r| ReleaseRequest::Named(r.release.clone())).collect();
    let lines = std::sync::Mutex::new(recorded());
    let left_out = std::sync::atomic::AtomicUsize::new(0);
    let found = std::thread::scope(|s| {
        let work = || {
            let mut found = Vec::new();
            loop {
                let Some(line) = lines.lock().unwrap().next() else { return found };
                match Asked::read(&line, &recordings) {
                    None => _ = left_out.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                    Some(asked) if !asked.trees.is_empty() => found.append(&mut one(&asked, &releases)),
                    _ => {}
                }
            }
        };
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        let threads: Vec<_> = (0..workers).map(|_| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, work).unwrap()).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    assert_eq!(left_out.into_inner(), 634, "questions with a value that a request can't have, which only record Apple");
    found
}

fn predicate(recorded: &J, ours: &View) -> bool {
    let number = |key: &str| recorded[key].as_u64();
    match ours {
        View::Constant(value) => recorded["class"] == if *value { "NSTruePredicate" } else { "NSFalsePredicate" },
        View::Compound(c) => {
            number("compoundPredicateType") == Some(c.compound_predicate_type.0) && {
                let of = recorded["subpredicates"].as_array().unwrap();
                of.len() == c.subpredicates.len() && of.iter().zip(&c.subpredicates).all(|(r, o)| predicate(r, o))
            }
        }
        View::Comparison(c) => {
            number("predicateOperatorType") == Some(c.predicate_operator_type.0)
                && number("comparisonPredicateModifier") == Some(c.comparison_predicate_modifier.0)
                && number("options") == Some(c.options.0)
                && expression(&recorded["leftExpression"], &c.left_expression)
                && expression(&recorded["rightExpression"], &c.right_expression)
        }
        _ => false,
    }
}

// expression compares an expression. On 10.4 those that have no accessors there say only what they are.
fn expression(recorded: &J, ours: &NSExpression) -> bool {
    let text = |key: &str| recorded[key].as_str().unwrap_or_default();
    let all = |of: &J, ours: &[NSExpression]| {
        let of = of.as_array().unwrap();
        of.len() == ours.len() && of.iter().zip(ours).all(|(r, o)| expression(r, o))
    };
    recorded["type"].as_u64() == Some(ours.expression_type().0)
        && match ours {
            NSExpression::ConstantValue(value) => constant(&recorded["constantValue"], value),
            NSExpression::EvaluatedObject | NSExpression::AnyKey => true,
            NSExpression::Variable(name) => text("variable") == name,
            NSExpression::KeyPath(path) => text("keyPath") == path,
            NSExpression::Function {
                function,
                operand,
                arguments,
                class_name,
            } => {
                let of = &recorded["operand"];
                let by_selector = recorded["class"] == "NSFunctionExpression" && function == "valueForKeyPath:";
                text("function") == function
                    && class_name.is_some() == by_selector
                    && match operand {
                        // what a built-in function is called on
                        None => of["constantValue"]["class"] == "_NSPredicateUtilities",
                        Some(operand) => expression(of, operand),
                    }
                    && all(&recorded["arguments"], arguments)
            }
            NSExpression::Subquery { collection, variable, predicate: of } => {
                text("variable") == variable && (recorded["collection"].is_null() || expression(&recorded["collection"], collection) && predicate(&recorded["predicate"], of))
            }
            NSExpression::UnionSet { left_expression, right_expression }
            | NSExpression::IntersectSet { left_expression, right_expression }
            | NSExpression::MinusSet { left_expression, right_expression } => expression(&recorded["leftExpression"], left_expression) && expression(&recorded["rightExpression"], right_expression),
            NSExpression::Conditional {
                predicate: of,
                true_expression,
                false_expression,
            } => predicate(&recorded["predicate"], of) && expression(&recorded["trueExpression"], true_expression) && expression(&recorded["falseExpression"], false_expression),
            NSExpression::Aggregate(items) => recorded["collection"].is_null() || all(&recorded["collection"], items),
            NSExpression::Unnamed { class_name, text: of, .. } => recorded["class"] == class_name.as_str() && text("text") == of,
            _ => false,
        }
}

fn list(new: &[String]) -> String {
    new.iter().take(20).map(|n| n.chars().take(2000).collect::<String>()).collect::<Vec<_>>().join("\n")
}

/// Found is a question and the place of a release, with what the library has otherwise there: another shape or not read, and the two in full.
type Found = (String, usize, Option<(&'static str, String)>);

// check compares what is found with a list of spec/foundation/nspredicate/view-differences.yml.
fn check(list_name: &str, found: &[Found]) {
    let text = std::fs::read_to_string(format!("{SPEC}view-differences.yml")).unwrap();
    let differences: Y = serde_yaml::from_str(&text).unwrap();
    let releases = recordings();
    let place = |name: &str| place_of(&releases, name);
    let mut listed: BTreeMap<(&str, usize), &str> = BTreeMap::new();
    let mut asked: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (id, at, _) in found {
        asked.entry(id).or_default().push(*at);
    }
    for difference in differences[list_name].as_sequence().unwrap() {
        let (first, last) = (difference["from"].as_str().map_or(0, place), difference["to"].as_str().map_or(usize::MAX, place));
        for id in difference["questions"].as_sequence().unwrap() {
            let id = id.as_str().unwrap();
            for at in asked.get(id).unwrap_or_else(|| panic!("no tree of {id}")).iter().filter(|at| (first..=last).contains(*at)) {
                assert!(listed.insert((id, *at), difference["here"].as_str().unwrap()).is_none(), "{id} is listed twice for release {at}");
            }
        }
    }
    println!("{} pairs of a question and a release, {} listed", found.len(), listed.len());
    let mut new = Vec::new();
    for (id, at, wrong) in found {
        if let Some((here, wrong)) = wrong {
            if listed.remove(&(id.as_str(), *at)) != Some(*here) {
                new.push(wrong.clone());
            }
        }
    }
    if let Ok(path) = std::env::var("NSP_NEW_DIFFERENCES") {
        std::fs::write(format!("{path}.{list_name}"), new.join("\n")).unwrap();
    }
    assert!(new.is_empty(), "{} trees differ, and aren't listed so:\n{}", new.len(), list(&new));
    assert!(listed.is_empty(), "listed, but no longer different: {:?}", listed.keys());
}

#[test]
fn view_is_as_recorded() {
    let found = each_asked(|q, releases| {
        let one = |tree: &J, at: usize| {
            let (here, ours) = q.compared(tree, &releases[at]).err()?;
            Some((here, format!("{} on {:?}: {:?} is\n  {tree} there\n  {ours} here", q.id, releases[at], q.written())))
        };
        q.trees.iter().flat_map(|(tree, places)| places.iter().map(move |&at| (q.id.clone(), at, one(tree, at)))).collect()
    });
    check("trees", &found);
    assert_eq!(found.len(), 758_495, "trees");
}

#[test]
fn a_view_compiles_back() {
    let found = each_asked(|q, releases| {
        let one = |at: usize| {
            let p = q.compiled(&releases[at]).ok()?;
            let view = p.view();
            let wrong = |what: String| Some(Err(format!("{} on {:?}: {:?}: {what}", q.id, releases[at], q.written())));
            let back = match NSPredicate::from_view(&view, &releases[at]) {
                Ok(back) => back,
                // a view has only the text of what is assigned, so the rest is checked of the predicate itself
                Err(e) if e.code == "view-not-modelled" && format!("{view:?}").contains("NSVariableAssignmentExpression") => p.clone(),
                Err(e) => return wrong(e.message),
            };
            // as text, since a NaN isn't equal to itself
            if format!("{:?}", back.view()) != format!("{view:?}") {
                return wrong(format!("the view of the predicate made from {view:?} is {:?}", back.view()));
            }
            let canonical = back.canonical_format();
            // no format has the shape of some views, and the canonical one of those has a warning
            let same = NSPredicate::from_canonical(&canonical.format, &canonical.arguments, &releases[at]).is_ok_and(|p| p.same_tree(&back));
            if !same && (canonical.warnings.is_empty() || matches!(q.given, Given::Format(_))) {
                return wrong(format!("the canonical format is {}", canonical.format));
            }
            let (Some(object), Some(variables)) = (&q.object, &q.variables) else { return Some(Ok(())) };
            // an exception can be worded otherwise, as for CONTAINS and what 10.4 makes of it
            let answer = |p: &NSPredicate| p.evaluate_detailed(object, variables, Some(Date::from_nanoseconds(0))).outcome.ok();
            let (text, made) = (answer(&p), answer(&back));
            // a null argument is a nil in the view
            let null = p.source().is_some_and(|s| s.arguments.contains(&PredicateArgument::Value(Value::Null)));
            if text != made && !null {
                return wrong(format!("{text:?} from the text, {made:?} from the view"));
            }
            Some(Ok(()))
        };
        q.trees.iter().flat_map(|(_, places)| places).filter_map(|at| one(*at)).collect::<Vec<_>>()
    });
    let wrong: Vec<String> = found.iter().filter_map(|w| w.clone().err()).collect();
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), list(&wrong));
    assert_eq!(found.len(), 559_928, "trees that are read here");
}

// lines_fed is the variables as part of the recording of 10.5.8 has them, with a line feed for each carriage return.
fn lines_fed(variables: &Variables) -> Variables {
    let fed = |v: &Value| match v {
        Value::String(s) => Value::String(s.replace("\r\n", "\n").replace('\r', "\n")),
        other => other.clone(),
    };
    variables.iter().map(|(name, v)| (name.clone(), fed(v))).collect()
}

// Every recorded substitution, by the tree it gave. One into a tree that is another to begin with is left to view_is_as_recorded.
#[test]
fn substitution_is_as_recorded() {
    let found = each_asked(|q, releases| {
        let one = |of: &J, at: usize| -> Result<&str, String> {
            let Some(p) = q
                .compiled(&releases[at])
                .ok()
                .filter(|p| q.trees.iter().any(|(tree, places)| places.contains(&at) && predicate(tree, &p.view())))
            else {
                return Ok("another tree to begin with");
            };
            let ReleaseRequest::Named(release) = &releases[at] else { unreachable!() };
            let Some(variables) = &q.variables else { return Ok("a date") };
            let raises = of["raises"].as_str().unwrap_or_default();
            if raises == "Cannot substitute a nil substitution dictionary." {
                return Ok("nil for the variables");
            }
            let equal = |variables: &Variables| {
                let p = p.predicate_with_substitution_variables(variables);
                p.is_ok_and(|p| of["tree"].is_object() && predicate(&of["tree"], &p.view()))
            };
            if equal(variables) || release.starts_with("10.5.8") && equal(&lines_fed(variables)) {
                return Ok("equal");
            }
            match p.predicate_with_substitution_variables(variables) {
                Err(e) if e.code == "variable-not-bound" && raises.starts_with("Can't get value for") => Ok("not bound"),
                // an NSNull that this library doesn't tell from nil
                Err(e) if e.code == "substitution-changes-answer" && release.starts_with("10.4.11") && variables.values().any(|v| *v == Value::Null) => Ok("a null on 10.4"),
                here => Err(format!("{} on {release}: {:?} with {variables:?}: {of} there\n  {:?} here", q.id, q.written(), here.map(|p| p.view()))),
            }
        };
        let found = |of: &J, at: usize| {
            let (what, wrong) = match one(of, at) {
                Ok(what) => (what, None),
                Err(wrong) => ("another shape", Some(("another shape", wrong))),
            };
            (what, (q.id.clone(), at, wrong))
        };
        q.substituted.iter().flat_map(|(of, places)| places.iter().map(move |&at| found(of, at))).collect::<Vec<(_, Found)>>()
    });
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    found.iter().for_each(|(what, _)| *counts.entry(what).or_default() += 1);
    println!("{counts:?}");
    check("substitutions", &found.into_iter().map(|(_, found)| found).collect::<Vec<_>>());
    assert!(counts["equal"] > 252_000 && counts["a null on 10.4"] < 300);
}

fn call(op: &str, request: &J) -> J {
    serde_json::from_str(&call_json(op, &request.to_string())).unwrap()
}

// The text is the example of spec/foundation/wire.md.
#[test]
fn a_view_as_text() {
    let text = r#"{"nodes":[{"key_path":{"key_path":"a.b"}},{"constant_value":{"constant_value":1}},{"comparison":{"left_expression":0,"right_expression":1,"comparison_predicate_modifier":0,"predicate_operator_type":4,"options":0}}],"root":2}"#;
    let parsed = call("compile", &json!({"format": "a.b == 1"}));
    assert_eq!(parsed["derived"]["kind"], "comparison");
    let compiled = parsed["compiled"].as_str().unwrap();
    assert_eq!(call_json("view", &json!({ "compiled": compiled }).to_string()), format!(r#"{{"view":{text}}}"#));
    // the tests that run at the same time can push it out of the cache before it is asked for by its id
    let by_id = (0..100).map(|_| {
        call("compile", &json!({"format": "a.b == 1"}));
        call_json("view", &json!({"compiled": {"id": parsed["derived"]["id"]}}).to_string())
    });
    let mut kept = by_id.skip_while(|answer| answer.contains("compiled-not-cached"));
    assert_eq!(kept.next().unwrap(), format!(r#"{{"view":{text}}}"#));
    let made = call("compile_view", &json!({"view": read(text), "release": "10.9"}));
    let compiled = NSPredicate::decode(made["compiled"].as_str().unwrap()).unwrap();
    assert_eq!((compiled.release().macos, compiled.source()), ("10.9.5", None));
    assert_eq!(made["derived"]["tree_key"], parsed["derived"]["tree_key"]);
    for (format, kind) in [("NONE a == 1", "compound"), ("TRUEPREDICATE", "constant")] {
        assert_eq!(call("compile", &json!({ "format": format }))["derived"]["kind"], kind);
    }
}

// nodes is a view of the nodes, the last one its root.
fn nodes(nodes: &[&str]) -> String {
    format!(r#"{{"nodes":[{}],"root":{}}}"#, nodes.join(","), nodes.len() as i64 - 1)
}

const SELF: &str = r#"{"evaluated_object":{}}"#;
const TRUE: &str = r#"{"constant":{"value":true}}"#;

fn comparison(left: usize, right: usize) -> String {
    format!(r#"{{"comparison":{{"left_expression":{left},"right_expression":{right},"comparison_predicate_modifier":0,"predicate_operator_type":4,"options":0}}}}"#)
}

fn compound(of: u8, subpredicates: &str) -> String {
    format!(r#"{{"compound":{{"compound_predicate_type":{of},"subpredicates":[{subpredicates}]}}}}"#)
}

// refused is the code compile_view gives a view that nothing here wrote.
fn refused(view: &str) -> String {
    let answer = read(&call_json("compile_view", &format!(r#"{{"view":{view}}}"#)));
    answer["error"]["code"].as_str().unwrap_or("no error").to_string()
}

#[test]
fn a_forged_view_is_refused() {
    let constant = |value: &str| nodes(&[SELF, &format!(r#"{{"constant_value":{{"constant_value":{value}}}}}"#), &comparison(0, 1)]);
    assert!(call_json("compile_view", &format!(r#"{{"view":{}}}"#, constant("1"))).starts_with(r#"{"compiled""#));
    for view in [
        // a node that names itself, a later one, one that isn't there, or one that has a parent
        nodes(&[TRUE, &compound(0, "1")]),
        nodes(&[&compound(0, "1"), TRUE]),
        nodes(&[TRUE, &compound(0, "7")]),
        nodes(&[TRUE, &compound(0, "-1")]),
        nodes(&[SELF, &comparison(0, 0)]),
        nodes(&[TRUE, &compound(1, "0,0")]),
        nodes(&[TRUE, &compound(0, "0"), &compound(1, "0,1")]),
        nodes(&[SELF, SELF, &comparison(1, 0)]),
        // a root that isn't the last or isn't a predicate, a node without a parent, and no nodes
        format!(r#"{{"nodes":[{TRUE},{TRUE}],"root":0}}"#),
        format!(r#"{{"nodes":[{TRUE}],"root":1}}"#),
        format!(r#"{{"nodes":[{TRUE}]}}"#),
        nodes(&[TRUE, TRUE]),
        nodes(&[SELF]),
        nodes(&[]),
        "[]".to_string(),
        "1".to_string(),
        // an expression for a predicate and a predicate for an expression
        nodes(&[SELF, &compound(0, "0")]),
        nodes(&[SELF, TRUE, &comparison(0, 1)]),
        // a kind or a field that doesn't exist, isn't there or is there twice
        nodes(&[r#"{"block":{}}"#]),
        nodes(&[r#"{"constant":{}}"#]),
        nodes(&[r#"{"constant":{"value":1}}"#]),
        nodes(&[r#"{"constant":{"value":true,"extra":1}}"#]),
        nodes(&[r#"{"constant":{"value":true,"value":true}}"#]),
        nodes(&[r#"{"constant":{"value":true},"constant":{"value":true}}"#]),
        nodes(&["{}"]),
        format!(r#"{{"nodes":[{TRUE}],"root":0,"root":0}}"#),
        format!(r#"{{"nodes":[{TRUE}],"root":0,"extra":0}}"#),
        nodes(&[TRUE, &compound(3, "0")]),
        // values that aren't, with half a surrogate pair among them
        constant(r#""\ud800""#),
        constant(r#"{"dictionary":{"\udc00":1}}"#),
        constant(r#"{"real":"x"}"#),
        constant(r#"{"dictionary":{"a":1,"a":2}}"#),
        nodes(&[r#"{"key_path":{"key_path":"\ud800"}}"#, SELF, &comparison(0, 1)]),
        constant(&format!("{}{}", "[".repeat(100_000), "]".repeat(100_000))),
    ] {
        assert_eq!(refused(&view), "view-invalid", "{}", &view[..view.len().min(200)]);
    }
    // keys after others are one key path, wherever the first are read from
    let specifier = |path: &str| format!(r#"{{"unnamed":{{"class_name":"NSKeyPathSpecifierExpression","expression_type":10,"text":"{path}"}}}}"#);
    let read = |operand: usize| format!(r#"{{"function":{{"function":"valueForKeyPath:","operand":{operand},"arguments":[{}]}}}}"#, operand + 1);
    let variable = r#"{"variable":{"variable":"v"}}"#;
    assert_eq!(refused(&nodes(&[variable, &specifier("a.b"), &read(0), SELF, &comparison(2, 3)])), "no error");
    assert_eq!(
        refused(&nodes(&[variable, &specifier("a"), &read(0), &specifier("b"), &read(2), SELF, &comparison(4, 5)])),
        "view-invalid"
    );
    let assignment = r#"{"unnamed":{"class_name":"NSVariableAssignmentExpression","expression_type":12,"text":"$x := 1"}}"#;
    assert_eq!(refused(&nodes(&[assignment, SELF, &comparison(0, 1)])), "view-not-modelled");
}

#[test]
fn a_view_that_is_too_large_is_refused() {
    let nots = |levels: usize| {
        let all: Vec<_> = std::iter::once(TRUE.to_string()).chain((0..levels).map(|i| compound(0, &i.to_string()))).collect();
        nodes(&all.iter().map(String::as_str).collect::<Vec<_>>())
    };
    assert!(call_json("compile_view", &format!(r#"{{"view":{}}}"#, nots(256))).starts_with(r#"{"compiled""#));
    for levels in [257, 600, 100_000] {
        assert_eq!(refused(&nots(levels)), "nesting-too-deep", "{levels}");
    }

    // 5,000,000 nodes, by their text alone, and as many as the text has room for
    let many = |count: usize| format!(r#"{{"nodes":[{}{SELF}],"root":{count}}}"#, format!("{SELF},").repeat(count));
    assert_eq!(refused(&many(5_000_000)), "compiled-too-large");
    assert_eq!(refused(&many(600_000)), "view-invalid");

    // views made in Rust
    let deep = (0..600).fold(View::Constant(true), |p, _| {
        View::Compound(view::NSCompoundPredicate {
            compound_predicate_type: view::NSCompoundPredicateType::Not,
            subpredicates: vec![p],
        })
    });
    let one = NSExpression::ConstantValue(Value::String("a".repeat(17 << 20)));
    let large = View::Comparison(view::NSComparisonPredicate {
        left_expression: NSExpression::EvaluatedObject,
        right_expression: one,
        comparison_predicate_modifier: view::NSComparisonPredicateModifier::Direct,
        predicate_operator_type: view::NSPredicateOperatorType::EqualTo,
        options: Default::default(),
    });
    for (view, code) in [(deep, "nesting-too-deep"), (large, "compiled-too-large")] {
        assert_eq!(NSPredicate::from_view(&view, &ReleaseRequest::default()).unwrap_err().code, code);
    }
}

/*
Each valueForKeyPath: has up to 256 keys and is one node, so a small view can make a tree far higher than it is itself. That is refused before anything walks the tree, on a stack that such a tree would run out of.
*/
#[test]
fn the_keys_of_nested_nodes_count_together() {
    let nested = |levels: usize, argument: &str| {
        let mut all = vec![r#"{"variable":{"variable":"v"}}"#.to_string()];
        for _ in 0..levels {
            // a quoted key is apart from those before and after it, which would be one key path otherwise
            for argument in [argument, r#"{"constant_value":{"constant_value":"q"}}"#] {
                let operand = all.len() - 1;
                all.push(argument.to_string());
                all.push(format!(r#"{{"function":{{"function":"valueForKeyPath:","operand":{operand},"arguments":[{}]}}}}"#, all.len() - 1));
            }
        }
        let root = all.len() - 1;
        all.extend([SELF.to_string(), comparison(root, root + 1)]);
        nodes(&all.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let specifier = |keys: usize| {
        let path = vec!["k"; keys].join(".");
        format!(r#"{{"unnamed":{{"class_name":"NSKeyPathSpecifierExpression","expression_type":10,"text":"{path}"}}}}"#)
    };
    let run = move || {
        for (levels, keys) in [(2, 256), (30, 256), (200, 256), (260, 200)] {
            assert_eq!(refused(&nested(levels, &specifier(keys))), "nesting-too-deep", "{levels} of {keys} keys");
        }
        for (levels, code) in [(2, "no error"), (3, "nesting-too-deep")] {
            assert_eq!(refused(&nested(levels, &specifier(120))), code, "{levels} of 120 keys");
        }
    };
    let megabytes = if cfg!(debug_assertions) { 4 } else { 1 };
    std::thread::Builder::new().stack_size(megabytes << 20).spawn(run).unwrap().join().unwrap();
}

// A subscript right after a key is of that key alone, and one after parentheses, or after a %K, is of all of it. The tree, the view and the canonical format all keep which.
#[test]
fn what_a_subscript_is_of() {
    let path = PredicateArgument::KeyPath("b.c".to_string());
    for (format, canonical) in [
        ("a[0]", "a[0]"),
        ("(a)[0]", "a[0]"),
        ("SELF[0]", "SELF[0]"),
        ("a.b[0]", "a.b[0]"),
        ("(a.b[0])", "a.b[0]"),
        ("(a.b)[0]", "(a.b)[0]"),
        ("a.b[0][1]", "a.b[0][1]"),
        ("(a.b)[0][1]", "(a.b)[0][1]"),
        ("((a.b)[0])[1]", "(a.b)[0][1]"),
        ("(a.b[0])[1]", "(a.b[0])[1]"),
        ("a.b[0].c[1]", "a.b[0].c[1]"),
        ("(a.b[0].c)[1]", "(a.b[0].c)[1]"),
        ("(a.b)[0].c[1]", "(a.b)[0].c[1]"),
        ("%K[0]", "(b.c)[0]"),
        ("%K[0][1]", "(b.c)[0][1]"),
        ("a.%K[0]", "a.%K[0]"),
        ("a.%K[0][1]", "a.%K[0][1]"),
        ("(a.%K)[0]", "(a.b.c)[0]"),
        ("(a.%K[0])[1]", "(a.%K[0])[1]"),
        ("$v.b[0]", "$v.b[0]"),
        ("($v.b)[0]", "($v.b)[0]"),
        ("$v.%K[0]", "$v.%K[0]"),
        ("a[0].b[1]", "a[0].b[1]"),
        ("(a[0].b)[1]", "(a[0].b)[1]"),
        ("SELF.b[0]", "SELF.b[0]"),
        ("(SELF.b)[0]", "(SELF.b)[0]"),
        ("a.'k'[0]", "a.\"k\"[0]"),
        ("(a.'k')[0]", "(a.\"k\")[0]"),
        ("a.SELF[0]", "a.SELF[0]"),
        ("(a.SELF)[0]", "(a.SELF)[0]"),
        ("(a + b)[0]", "(a + b)[0]"),
        ("(-a)[0]", "-a[0]"),
        ("-(a.b[0])", "-(a.b[0])"),
        ("-(a.b)[0]", "-(a.b)[0]"),
    ] {
        let of = |format: &str, arguments: &[PredicateArgument]| {
            NSPredicate::predicate_with_format(&format!("{format} == 1"), arguments, &ReleaseRequest::LatestStable).unwrap_or_else(|e| panic!("{format}: {e}"))
        };
        let p = of(format, if format.contains('%') { std::slice::from_ref(&path) } else { &[] });
        let written = p.canonical_format();
        assert_eq!(written.format, format!("{canonical} == 1"), "{format}");
        assert!(of(canonical, &written.arguments).same_tree(&p), "{format}");
        assert!(NSPredicate::decode(&p.encode()).unwrap().same_tree(&p), "{format}");
        let back = NSPredicate::from_view(&p.view(), &ReleaseRequest::LatestStable).unwrap_or_else(|e| panic!("{format}: {e}"));
        assert_eq!(back.view(), p.view(), "{format}");
        assert!(back.is_equal(&p), "{format}");
        assert!(NSPredicate::decode(&back.encode()).unwrap().is_equal(&p), "{format}");
    }
}

// NSPredicate casts a constant while it parses. A view can't have a constant date outside of the years 0000 to 9999, so there the CAST is what it calls, and gives the same answer.
#[test]
fn a_date_without_a_text_stays_a_cast() {
    for (seconds, is_constant) in [
        ("252423993599", true),
        ("252423993600", false),
        ("1700000000000", false),
        ("-63145526400", true),
        ("-63145526401", false),
    ] {
        let p = NSPredicate::predicate_with_format(&format!("d < CAST({seconds}, 'NSDate')"), &[], &ReleaseRequest::LatestStable).unwrap();
        let View::Comparison(c) = p.view() else { panic!("{seconds}") };
        match &c.right_expression {
            NSExpression::ConstantValue(Value::Date(_)) => assert!(is_constant, "{seconds}"),
            NSExpression::Function { function, .. } => assert!(!is_constant && function == "castObject:toType:", "{seconds}"),
            other => panic!("{seconds}: {other:?}"),
        }
        let text = call("view", &json!({"compiled": p.encode()}))["view"].clone();
        let built = call("compile_view", &json!({"view": text}));
        let built = NSPredicate::decode(built["compiled"].as_str().unwrap_or_else(|| panic!("{seconds}: {built}"))).unwrap();
        assert!(built.is_equal(&p));
        let object = Value::Dictionary([("d".to_string(), Value::Date(Date::from_nanoseconds(0)))].into());
        for p in [&p, &built] {
            assert_eq!(p.evaluate_with_object(&object, &Variables::new()).unwrap(), !seconds.starts_with('-'), "{seconds}");
        }
    }
}

// The deepest predicates are taken apart and put together on a 1 MB stack in an optimized build (tools/stack-probe.sh measures how little is enough).
#[cfg(not(debug_assertions))]
#[test]
fn deepest_views_1_mb() {
    let kb: usize = std::env::var("NSP_STACK_KB").ok().and_then(|s| s.parse().ok()).unwrap_or(1024);
    let run = || {
        let mut formats = [common::deepest(), common::deepest_trees()].concat();
        // each level is an OR and an AND, so the view is twice as high as the parentheses are deep
        formats.push(format!("{}a == 1{}", "a == 1 OR b == 2 AND (".repeat(254), ")".repeat(254)));
        for format in &formats {
            for release in ["27.3", "10.9", "10.4.11"] {
                let release = ReleaseRequest::Named(release.to_string());
                let p = match NSPredicate::predicate_with_format(format, &[], &release) {
                    Ok(p) => p,
                    // some of these need syntax that 10.4 doesn't have
                    Err(e) => {
                        assert!(e.code != "nesting-too-deep" && release == ReleaseRequest::Named("10.4.11".to_string()), "{format:.80}: {e}");
                        continue;
                    }
                };
                let view = p.view();
                let back = NSPredicate::from_view(&view, &release);
                // a view has only the text of an assignment
                if format.contains(":=") {
                    assert_eq!(back.unwrap_err().code, "view-not-modelled");
                    continue;
                }
                let back = back.unwrap();
                assert!(back.view() == view && back.view().strict_hash() == view.strict_hash() && back.is_equal(&p));
                let text = call_json("view", &format!(r#"{{"compiled":{}}}"#, p.encode()));
                let made = call_json("compile_view", &format!(r#"{{{},"release":"{}"}}"#, &text[1..text.len() - 1], p.release().macos));
                assert!(made.starts_with(r#"{"compiled""#), "{:.200}", made);
            }
        }
    };
    std::thread::Builder::new().stack_size(kb << 10).spawn(run).unwrap().join().unwrap();
}
