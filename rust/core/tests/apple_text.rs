/*!
Every text of spec/foundation/nspredicate/apple-recordings/, which is what predicateFormat gave on each release, against what the library writes there. What is different is in spec/foundation/nspredicate/text-differences.yml, with the reason.

It is asked for in three ways: of the predicate compiled from the question, of that predicate with its variables substituted, and of the tree that was recorded with the text, which doesn't depend on how this library reads a format. A text of the first two that is different has to come with a warning.
*/

use moof::call_json;
use moof::foundation::view::{self, NSExpression, NSPredicate as View};
use moof::foundation::{CompiledExpression, Date, NSPredicate, PredicateArgument, ReleaseRequest, Set, Value, Variables, Warning};

use serde_json::{json, Value as J};
use std::collections::{BTreeMap, HashMap, HashSet};

mod common;
#[path = "common/nested.rs"]
mod nested;

use common::{answers, has_other_values, json_of, place_of, recorded, recordings, str_of, yaml, Recording};

/// Recorded is a question as the releases answered it, each answer with the places of its releases.
struct Recorded {
    id: String,
    request: J,
    /// whether a request of this library's can't have one of its values
    has_other_values: bool,
    texts: Vec<(String, Vec<usize>)>,
    trees: Vec<(J, Vec<usize>)>,
    /// the text and the tree after substituting variables
    substituted: Vec<(J, Vec<usize>)>,
}

impl Recorded {
    fn read(line: &str, releases: &[Recording]) -> Recorded {
        let mut q = json_of(line);
        let request = q["request"].take();
        let answers = |kind: &str| answers(&q, kind, releases);
        Recorded {
            id: q["id"].as_str().unwrap().to_string(),
            has_other_values: has_other_values(&request),
            request,
            // a text that raised isn't one
            texts: answers("text").into_iter().filter_map(|(text, places)| Some((text.as_str()?.to_string(), places))).collect(),
            trees: answers("tree"),
            substituted: answers("substituted"),
        }
    }

    fn arguments(&self) -> Option<Vec<PredicateArgument>> {
        let of = self.request["arguments"].as_array().into_iter().flatten();
        of.map(|a| match a["keypath"].as_str() {
            Some(path) => Some(PredicateArgument::KeyPath(path.to_string())),
            None => Value::from_wire(&a["value"]).ok().map(PredicateArgument::Value),
        })
        .collect()
    }

    // compiled is the predicate that the question asks for, of its format or of its view.
    fn compiled(&self, release: &ReleaseRequest) -> Option<NSPredicate> {
        if let Some(view) = self.view() {
            let made = json_of(&call_json("compile_view", &json!({"view": view, "release": name(release)}).to_string()));
            return NSPredicate::decode(made["compiled"].as_str()?).ok();
        }
        NSPredicate::predicate_with_format(self.request["format"].as_str()?, &self.arguments()?, release).ok()
    }

    fn view(&self) -> Option<J> {
        let view = [&self.request["view"], &self.request["expression"]].into_iter().find(|v| v.is_object())?;
        Some(if view["nodes"].is_array() { nested::by_selectors(view.clone()) } else { nested::flat(view) })
    }

    // ours is the text of what the question asks for, as a release has it, or None where the library doesn't read it.
    fn ours(&self, release: &ReleaseRequest) -> Option<Text> {
        if self.request["format"].is_string() {
            return self.compiled(release).map(|p| Text::of(&p));
        }
        if let Some(format) = self.request["expression"].as_str() {
            let e = CompiledExpression::compile(format, &self.arguments()?, release).ok()?;
            return Some(Text {
                text: e.description(),
                warnings: told(&e.description_warnings()),
            });
        }
        let answer = json_of(&call_json("predicate_format", &json!({"view": self.view()?, "release": name(release)}).to_string()));
        let text = answer["format"].as_str()?.to_string();
        // one that can be compiled has the same text then
        if let Some(p) = self.compiled(release) {
            assert_eq!(p.predicate_format(), text, "{} on {}", self.id, name(release));
        }
        Some(Text {
            text,
            warnings: answer["warnings"].as_array().unwrap().iter().map(|w| (str_at(w, "code"), str_at(w, "message"))).collect(),
        })
    }

    // ours_substituted is ours with the question's variables filled in, or why there is none.
    fn ours_substituted(&self, release: &ReleaseRequest) -> Result<Text, &'static str> {
        let compiled = self.compiled(release).ok_or("a format or a view that isn't read here")?;
        let variables = self.request["variables"].as_object().into_iter().flatten();
        let variables: Option<Variables> = variables.map(|(name, v)| Some((name.clone(), Value::from_wire(v).ok()?))).collect();
        match compiled.predicate_with_substitution_variables(&variables.ok_or("a variable that isn't a value here")?) {
            Ok(p) => Ok(Text::of(&p)),
            Err(e) if e.code == "substitution-changes-answer" => Err("a null that 10.4 tells from nil, which isn't filled in here"),
            Err(e) if e.code == "assigned-variable-has-value" => Err("a variable that := assigns, which isn't filled in from 10.7"),
            Err(e) => panic!("{}: {e:?}", self.id),
        }
    }
}

/// Told is the code and the message of a warning.
type Told = (String, String);

/// Text is a text of this library's and its warnings.
struct Text {
    text: String,
    warnings: Vec<Told>,
}

impl Text {
    fn of(p: &NSPredicate) -> Text {
        Text {
            text: p.predicate_format(),
            warnings: told(&p.predicate_format_warnings()),
        }
    }
}

fn codes_of(warnings: &[Warning]) -> Vec<&str> {
    warnings.iter().map(|w| w.code).collect()
}

fn told(warnings: &[Warning]) -> Vec<Told> {
    warnings.iter().map(|w| (w.code.to_string(), w.message.clone())).collect()
}

fn name(release: &ReleaseRequest) -> &str {
    match release {
        ReleaseRequest::Named(name) => name,
        ReleaseRequest::LatestStable => unreachable!("each recording has a name"),
    }
}

fn releases() -> Vec<ReleaseRequest> {
    recordings().into_iter().map(|r| ReleaseRequest::Named(r.release)).collect()
}

// each calls one with every question, on a few threads, and gives what it finds. Some questions are too deep for a thread's usual stack in an unoptimized build.
fn each<T: Send>(one: impl Fn(&Recorded, &[ReleaseRequest]) -> Vec<T> + Sync) -> Vec<T> {
    let (recordings, releases) = (recordings(), releases());
    let lines = std::sync::Mutex::new(recorded());
    std::thread::scope(|s| {
        let work = || {
            let mut found = Vec::new();
            loop {
                let Some(line) = lines.lock().unwrap().next() else { return found };
                found.append(&mut one(&Recorded::read(&line, &recordings), &releases));
            }
        };
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        let threads: Vec<_> = (0..workers).map(|_| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, work).unwrap()).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    })
}

/// Shown is what a recorded tree is as a view.
enum Shown {
    Predicate(View),
    Expression(NSExpression),
}

impl Shown {
    // text is None for a tree that nests more than the library lets one, or that has a number that isn't one of Apple's.
    fn text(&self, release: &ReleaseRequest) -> Option<Text> {
        let text = match self {
            Shown::Predicate(p) => p.predicate_format(release),
            Shown::Expression(e) => e.description(release),
        };
        match text {
            Err(e) if matches!(e.code, "nesting-too-deep" | "operator-type-unknown" | "modifier-unknown" | "options-not-modelled" | "view-invalid") => None,
            text => Some(Text {
                text: text.unwrap().text,
                warnings: Vec::new(),
            }),
        }
    }
}

/// Left is why a recorded tree can't be a view.
type Left = &'static str;

const LEFT_OUT: Left = "a tree that the recording has only in part";

// shown is a recorded tree as a view, or what it has that a view can't have.
fn shown(tree: &J) -> Result<Shown, Left> {
    match tree["class"].as_str() {
        Some(class) if class.ends_with("Predicate") => predicate(tree).map(Shown::Predicate),
        _ => expression(tree).map(Shown::Expression),
    }
}

fn number_of(of: &J) -> Result<u64, Left> {
    of.as_u64().ok_or(LEFT_OUT)
}

fn all_of<T>(of: &J, one: impl Fn(&J) -> Result<T, Left>) -> Result<Vec<T>, Left> {
    of.as_array().ok_or(LEFT_OUT)?.iter().map(one).collect()
}

fn predicate(tree: &J) -> Result<View, Left> {
    Ok(match tree["class"].as_str().ok_or(LEFT_OUT)? {
        "NSTruePredicate" => View::Constant(true),
        "NSFalsePredicate" => View::Constant(false),
        "NSCompoundPredicate" => View::Compound(view::NSCompoundPredicate {
            compound_predicate_type: view::NSCompoundPredicateType(number_of(&tree["compoundPredicateType"])?),
            subpredicates: all_of(&tree["subpredicates"], predicate)?,
        }),
        "NSComparisonPredicate" => View::Comparison(view::NSComparisonPredicate {
            left_expression: expression(&tree["leftExpression"])?,
            right_expression: expression(&tree["rightExpression"])?,
            comparison_predicate_modifier: view::NSComparisonPredicateModifier(number_of(&tree["comparisonPredicateModifier"])?),
            predicate_operator_type: view::NSPredicateOperatorType(number_of(&tree["predicateOperatorType"])?),
            options: view::NSComparisonPredicateOptions(number_of(&tree["options"])?),
        }),
        _ => return Err("a predicate of another class"),
    })
}

fn expression(tree: &J) -> Result<NSExpression, Left> {
    let text = |key: &str| tree[key].as_str().map(str::to_string).ok_or(LEFT_OUT);
    let one = |key: &str| expression(&tree[key]).map(Box::new);
    let all = |key: &str| all_of(&tree[key], expression);
    Ok(match tree["class"].as_str().ok_or(LEFT_OUT)? {
        "NSConstantValueExpression" => match far_date(&tree["constantValue"]) {
            // nanoseconds can't count to it, so it is what the library has for the CAST, which is one still if no text has the date
            Some(seconds) => CompiledExpression::compile("CAST(%@, 'NSDate')", &[PredicateArgument::Value(Value::Real(seconds))], &ReleaseRequest::Named(NEWEST.into()))
                .unwrap()
                .view(),
            None => NSExpression::ConstantValue(constant(&tree["constantValue"], false)?),
        },
        "NSSelfExpression" => NSExpression::EvaluatedObject,
        "NSVariableExpression" => NSExpression::Variable(text("variable")?),
        "NSKeyPathExpression" if tree["type"] == 3 => NSExpression::KeyPath(text("keyPath")?),
        "NSKeyPathExpression" | "NSFunctionExpression" => NSExpression::Function {
            function: text("function")?,
            operand: if tree["operand"]["constantValue"]["class"] == "_NSPredicateUtilities" {
                None
            } else {
                Some(one("operand")?)
            },
            arguments: all("arguments")?,
            class_name: (tree["class"] == "NSFunctionExpression" && tree["function"] == "valueForKeyPath:").then(|| "NSFunctionExpression".to_string()),
        },
        "NSSubqueryExpression" => NSExpression::Subquery {
            collection: one("collection")?,
            variable: text("variable")?,
            predicate: Box::new(predicate(&tree["predicate"])?),
        },
        "NSAggregateExpression" => NSExpression::Aggregate(all("collection")?),
        "NSAnyKeyExpression" => NSExpression::AnyKey,
        "NSSetExpression" => {
            let (left_expression, right_expression) = (one("leftExpression")?, one("rightExpression")?);
            match number_of(&tree["type"])? {
                5 => NSExpression::UnionSet { left_expression, right_expression },
                6 => NSExpression::IntersectSet { left_expression, right_expression },
                _ => NSExpression::MinusSet { left_expression, right_expression },
            }
        }
        "NSTernaryExpression" => NSExpression::Conditional {
            predicate: Box::new(predicate(&tree["predicate"])?),
            true_expression: one("trueExpression")?,
            false_expression: one("falseExpression")?,
        },
        class @ ("NSKeyPathSpecifierExpression" | "NSSymbolicExpression") => NSExpression::Unnamed {
            class_name: class.to_string(),
            expression_type: view::NSExpressionType(number_of(&tree["type"])?),
            text: text("text")?,
        },
        // 10.4 has a SUBQUERY in this, of which only the variable was recorded
        "NSSubexpression" => return Err(LEFT_OUT),
        "NSVariableAssignmentExpression" => return Err("an assignment"),
        class => panic!("{class}"),
    })
}

fn far_date(value: &J) -> Option<f64> {
    let seconds: f64 = value["value"].as_str().filter(|_| value["family"] == "date")?.parse().ok()?;
    (seconds.is_nan() || seconds.abs() >= 9e9).then_some(seconds)
}

// constant is a recorded value. In a collection NSNull is the only nil, and elsewhere it isn't one that a view tells from nil.
fn constant(value: &J, in_collection: bool) -> Result<Value, Left> {
    let text = value["value"].as_str().unwrap_or_default();
    let real = || text.parse::<f64>().map_err(|_| "a number that isn't one");
    Ok(match (value["family"].as_str().ok_or(LEFT_OUT)?, value["type"].as_str().unwrap_or_default()) {
        ("nil", _) => Value::Null,
        ("null", _) if in_collection => Value::Null,
        ("null", _) => return Err("an NSNull that isn't in a collection"),
        ("boolean", _) => Value::Bool(text == "1"),
        ("number", _) if value["class"].as_str().is_some_and(|c| c.ends_with("NSDecimalNumber")) => return Err("a decimal number"),
        ("number", "d") => Value::Real(real()?),
        ("number", "i" | "q") => Value::Int(text.parse().map_err(|_| "a whole number past 64 bits")?),
        ("number", "Q") => return Err("an unsigned number"),
        ("string", _) => Value::String(text.to_string()),
        ("date", _) => {
            let seconds = Some(real()?).filter(|s| s.abs() < 9e9).ok_or("a date in a collection that nanoseconds can't have")?;
            Value::Date(Date::from_nanoseconds((seconds * 1e9).round() as i64))
        }
        ("data", _) => Value::Data((0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()),
        ("array", _) => Value::Array(all_of(&value["value"], |v| constant(v, true))?),
        ("dictionary", _) => {
            let items = value["value"].as_object().ok_or(LEFT_OUT)?.iter();
            Value::Dictionary(items.map(|(key, v)| Ok((key.clone(), constant(v, true)?))).collect::<Result<_, Left>>()?)
        }
        ("set", _) => Value::Set(Set::new(all_of(&value["value"], |v| constant(v, true))?)),
        _ => return Err("a value of another class"),
    })
}

/// Found is what a text of this library's was, compared with a recorded one.
struct Found {
    id: String,
    /// the place of the release
    at: usize,
    /// what is different, as spec/foundation/nspredicate/text-differences.yml says it, and in full
    wrong: Option<(&'static str, String)>,
    warnings: Vec<Told>,
}

fn str_at(of: &J, key: &str) -> String {
    of[key].as_str().unwrap().to_string()
}

// without_addresses is a text as the recordings have it: they leave out the digits of what looks like an address, which is 6 to 16 of them, and the bytes of data do.
fn without_addresses(text: &str) -> String {
    let mut parts = text.split("0x");
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |text, part| {
        let digits = part.bytes().take(16).take_while(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c)).count();
        text + "0x" + if digits < 6 { part } else { &part[digits..] }
    })
}

fn found(q: &Recorded, at: usize, release: &ReleaseRequest, there: &str, here: Option<Text>) -> Found {
    let (here, mut warnings) = here.map_or((None, Vec::new()), |t| (Some(t.text), t.warnings));
    let of_a_set = |(_, message): &(String, String)| message.ends_with("the items of a set");
    let has_a_set = q.request.to_string().contains("\"set\":");
    let codes: Vec<&str> = warnings.iter().map(|(code, _)| code.as_str()).collect();
    let sorted = |text: &str| {
        let mut all: Vec<char> = text.chars().collect();
        all.sort_unstable();
        all
    };
    let null = |text: &str| text.replace("nil", "<null>");
    let wrong = match here {
        Some(here) if here == there || without_addresses(&here) == there => None,
        // a set is in an order of its own, which can be the same by chance
        Some(here) if has_a_set && sorted(&here) == sorted(there) => None,
        // these two have nothing else that is different
        Some(here) if sorted(&here) == sorted(there) => Some(("another order", here)),
        Some(here) if null(&here) == null(there) || has_a_set && sorted(&null(&here)) == sorted(&null(there)) => Some(("nil for <null>", here)),
        Some(here) => Some(("another text", here)),
        None => Some(("not read", String::new())),
    };
    let short = |text: &str| text.chars().take(600).collect::<String>();
    let wrong = wrong.map(|(what, here)| {
        let (question, there, here) = (short(&q.request.to_string()), short(there), short(&here));
        (what, format!("{} on {}, {what}: {question}\n  {there:?} there\n  {here:?} here, with {codes:?}", q.id, name(release)))
    });
    if wrong.is_none() {
        warnings.retain(|w| !of_a_set(w));
    }
    Found {
        id: q.id.clone(),
        at,
        wrong,
        warnings,
    }
}

/*
check compares what is found with a list of spec/foundation/nspredicate/text-differences.yml. There have to be that many texts at least, and that share of them has to be the same.

Where the text is of a predicate of this library's, one that is different has to have a warning, unless the list says that there is none, and one with text-differs has to be different. A warning also needs a text on its release that is different, unless no text there has what it is about.
*/
fn check(list: &str, found: &[Found], own: bool, least: usize, share: f64) {
    let releases = recordings();
    let place = |of: &str| place_of(&releases, of);
    let mut asked: HashMap<&str, Vec<usize>> = HashMap::new();
    found.iter().for_each(|f| asked.entry(&f.id).or_default().push(f.at));
    let mut listed: BTreeMap<(String, usize), String> = BTreeMap::new();
    let mut without_warning: HashSet<(String, usize)> = HashSet::new();
    let file = yaml("spec/foundation/nspredicate/text-differences.yml");
    for difference in file[list].as_sequence().into_iter().flatten() {
        assert!(!str_of(difference, "about").is_empty());
        let (from, to) = (str_of(difference, "from"), str_of(difference, "to"));
        let first = if from.is_empty() { 0 } else { place(&from) };
        let last = if to.is_empty() { releases.len() } else { place(&to) };
        for id in difference["questions"].as_sequence().unwrap() {
            let id = id.as_str().unwrap();
            for at in asked.get(id).unwrap_or_else(|| panic!("no text of {id}")).iter().filter(|at| (first..=last).contains(*at)) {
                if str_of(difference, "warning") == "none" {
                    without_warning.insert((id.to_string(), *at));
                }
                assert!(listed.insert((id.to_string(), *at), str_of(difference, "here")).is_none(), "{id} is listed twice for release {at}");
            }
        }
    }
    let same = found.iter().filter(|f| f.wrong.is_none()).count();
    println!("{list}: {} texts, {same} the same, {} listed", found.len(), listed.len());
    let mut new = Vec::new();
    for f in found {
        if let Some((what, wrong)) = &f.wrong {
            if listed.remove(&(f.id.clone(), f.at)).as_deref() != Some(*what) {
                new.push(wrong.as_str());
            }
        }
    }
    if let Ok(path) = std::env::var("TEXT_FAILURES") {
        std::fs::write(format!("{path}.{list}"), new.join("\n")).unwrap();
    }
    if own {
        let differs = |f: &&Found| f.warnings.iter().any(|(code, _)| code == "text-differs");
        let silent = |f: &&Found| f.warnings.is_empty() && f.wrong.as_ref().is_some_and(|w| w.0 != "not read");
        let (excused, silent): (Vec<_>, Vec<_>) = found.iter().filter(silent).partition(|f| without_warning.contains(&(f.id.clone(), f.at)));
        assert_eq!(excused.len(), without_warning.len(), "listed as without a warning");
        let silent: Vec<_> = silent.iter().map(|f| f.wrong.as_ref().unwrap().1.as_str()).collect();
        let false_alarms: Vec<_> = found.iter().filter(|f| f.wrong.is_none()).filter(differs).map(|f| (&f.id, f.at)).collect();
        println!("{list}: {} differ without a warning and are listed so", excused.len());
        // the message has the release
        let mut seen: BTreeMap<&str, [usize; 2]> = BTreeMap::new();
        for f in found {
            for (_, message) in &f.warnings {
                seen.entry(message).or_default()[usize::from(f.wrong.is_some())] += 1;
            }
        }
        let settled: Vec<_> = seen.iter().filter(|(_, [same, different])| *same > 0 && *different == 0).collect();
        assert!(settled.is_empty(), "warnings about what was recorded, and is the same: {settled:?}");
        assert!(silent.is_empty(), "{} texts differ without a warning:\n{}", silent.len(), silent[..silent.len().min(20)].join("\n"));
        assert!(false_alarms.is_empty(), "text-differs, but the same: {false_alarms:?}");
    }
    assert!(new.is_empty(), "{} texts differ, and aren't listed so:\n{}", new.len(), new[..new.len().min(20)].join("\n"));
    assert!(listed.is_empty(), "listed, but no longer different: {:?}", listed.keys());
    assert!(found.len() > least && same as f64 > share * found.len() as f64, "{list}: {same} of {} are the same", found.len());
}

// check_left compares what was left out, by its reason, with the most of it that there can be. A reason that isn't there has none.
fn check_left(list: &str, left: &[Left], most: &[(Left, usize)]) {
    let mut count: BTreeMap<Left, usize> = BTreeMap::new();
    left.iter().for_each(|why| *count.entry(why).or_default() += 1);
    println!("{list}: {} left out, {count:?}", left.len());
    let most: BTreeMap<Left, usize> = most.iter().copied().collect();
    assert_eq!(count, most, "what is left out of {list}");
}

fn split(all: Vec<Result<Found, Left>>) -> (Vec<Found>, Vec<Left>) {
    let (found, left): (Vec<_>, Vec<_>) = all.into_iter().partition(|r| r.is_ok());
    (found.into_iter().filter_map(Result::ok).collect(), left.into_iter().filter_map(Result::err).collect())
}

#[test]
fn texts_are_as_recorded() {
    let all = each(|q, releases| {
        let mut all = Vec::new();
        for (text, places) in &q.texts {
            for &at in places {
                // what the library doesn't read has a tree in the recording
                if q.has_other_values {
                    all.push(Err("a value that a request can't have"));
                    continue;
                }
                let tree = || q.trees.iter().find(|(_, places)| places.contains(&at)).and_then(|(tree, _)| shown(tree).ok());
                let here = q.ours(&releases[at]).or_else(|| tree()?.text(&releases[at]));
                all.push(Ok(found(q, at, &releases[at], text, here)));
            }
        }
        all
    });
    let (found, left) = split(all);
    check_left("texts", &left, &[("a value that a request can't have", 11096)]);
    check("texts", &found, true, 430_000, 0.97);
}

#[test]
fn recorded_trees_have_the_text() {
    let all = each(|q, releases| {
        let mut all = Vec::new();
        for (text, places) in &q.texts {
            for &at in places {
                let tree = q.trees.iter().find(|(_, places)| places.contains(&at)).ok_or("a text that was recorded without a tree");
                all.push(tree.and_then(|(tree, _)| shown(tree)).map(|tree| found(q, at, &releases[at], text, tree.text(&releases[at]))));
            }
        }
        all
    });
    let (found, left) = split(all);
    let most = [
        ("a tree that the recording has only in part", 2790),
        ("a decimal number", 4379),
        ("a value of another class", 1394),
        ("a date in a collection that nanoseconds can't have", 216),
        ("an NSNull that isn't in a collection", 179),
        ("an assignment", 1476),
        ("an unsigned number", 45),
    ];
    check_left("trees", &left, &most);
    check("trees", &found, false, 430_000, 0.97);
}

// What a predicate is after substituting: the recorded tree, and what this library makes of the question.
#[test]
fn substituted_predicates_have_the_text() {
    let all = each(|q, releases| {
        let mut all = Vec::new();
        for (of, places) in &q.substituted {
            let Some(text) = of["text"].as_str() else { continue };
            let tree = shown(&of["tree"]);
            for &at in places {
                let release = &releases[at];
                let theirs = tree.as_ref().map(|tree| found(q, at, release, text, tree.text(release))).map_err(|why| *why);
                all.push((theirs, q.ours_substituted(release).map(|here| found(q, at, release, text, Some(here)))));
            }
        }
        all
    });
    let (trees, ours): (Vec<_>, Vec<_>) = all.into_iter().unzip();
    let (found, left) = split(trees);
    let (own, own_left) = split(ours);
    let most = [
        ("a decimal number", 2752),
        ("a value of another class", 2752),
        ("an NSNull that isn't in a collection", 1534),
        ("a tree that the recording has only in part", 783),
        ("an assignment", 893),
        ("an unsigned number", 9),
    ];
    check_left("substitutions", &left, &most);
    let most = [
        ("a format or a view that isn't read here", 312),
        ("a null that 10.4 tells from nil, which isn't filled in here", 273),
        ("a variable that := assigns, which isn't filled in from 10.7", 60),
        ("a variable that isn't a value here", 5508),
    ];
    check_left("own_substitutions", &own_left, &most);
    check("substitutions", &found, false, 260_000, 0.97);
    check("own_substitutions", &own, true, 260_000, 0.97);
}

// Each difference between the releases that is about the text, on every release that answered.
#[test]
fn releases_print_as_their_differences_say() {
    let releases = releases();
    let mut seen = Vec::new();
    for difference in yaml("spec/foundation/nspredicate/apple-version-differences.yml")["differences"].as_sequence().unwrap() {
        let id = str_of(difference, "id");
        let difference: J = serde_json::to_value(difference).unwrap();
        if difference["printed"].is_null() && difference["view"].is_null() {
            continue;
        }
        let q = Recorded {
            id: id.clone(),
            request: json!({"format": difference["printed"], "arguments": difference["arguments"], "view": difference["view"]}),
            has_other_values: false,
            texts: Vec::new(),
            trees: Vec::new(),
            substituted: Vec::new(),
        };
        let builds: Vec<&str> = difference["builds"][0].as_str().unwrap().split(" to ").collect();
        let place = |build: &str| releases.iter().position(|r| name(r) == build).unwrap();
        let builds = place(builds[0])..=place(builds[builds.len() - 1]);
        let mut count = 0;
        for (at, release) in releases.iter().enumerate() {
            let differs = builds.contains(&at);
            // options on == came with 10.6
            let Some(here) = q.ours(release) else { continue };
            // where 10.5 has every function over lines, up to 10.5 the comparing operators have no options, and up to 10.14 data has the older description
            let otherwise = match id.as_str() {
                "text-long-arguments-over-lines-on-10-4" => name(release).starts_with("10.5"),
                "text-option-w-without-a-letter-up-to-10-8" => at < 2,
                "description-of-data-with-a-space-at-the-end-on-10-4" => at < place("10.15.8-19H2036"),
                "dates-before-1582-from-10-8-to-10-13" => at < 3,
                _ => false,
            };
            if differs || !otherwise {
                assert_eq!(here.text, difference[if differs { "answer" } else { "reference" }], "{id} on {}", name(release));
                count += 1;
            }
        }
        seen.push(count);
    }
    seen.sort_unstable();
    assert_eq!(seen, [8, 15, 16, 16, 17, 18, 18, 18, 18, 18, 18]);
}

// Where a text that a release printed is also a format that it was asked to read, reading it here gives the tree it has there, but for what spec/foundation/nspredicate/view-differences.yml lists.
#[test]
fn texts_read_back_as_they_do_there() {
    let known = yaml("spec/foundation/nspredicate/view-differences.yml");
    let known = known["trees"].as_sequence().unwrap().iter().flat_map(|d| d["questions"].as_sequence().unwrap());
    let known: HashSet<String> = known.map(|id| id.as_str().unwrap().to_string()).collect();
    let printed: HashSet<(String, usize)> = each(|q, _| q.texts.iter().flat_map(|(text, places)| places.iter().map(|&at| (text.clone(), at))).collect())
        .into_iter()
        .collect();
    let read = each(|q, releases| {
        let plain = q.request["format"]
            .as_str()
            .filter(|_| q.request["arguments"].is_null() && !q.has_other_values && !known.contains(&q.id));
        let mut read = Vec::new();
        for (tree, places) in plain.map(|_| &q.trees[..]).unwrap_or_default() {
            let format = plain.unwrap();
            for &at in places.iter().filter(|at| printed.contains(&(format.to_string(), **at))) {
                let of = || format!("{} on {}: {format}", q.id, name(&releases[at]));
                match (NSPredicate::predicate_with_format(format, &[], &releases[at]), shown(tree)) {
                    // recorded-differences.yml has these
                    (Err(e), _) if e.code == "function-argument-count" => {}
                    (Err(e), _) => read.push(Err(format!("{} ({})", of(), e.code))),
                    (Ok(here), Ok(Shown::Predicate(there))) => read.push((here.view() == there).then_some(()).ok_or_else(of)),
                    _ => {}
                }
            }
        }
        read
    });
    let wrong: Vec<_> = read.iter().filter_map(|r| r.as_ref().err()).collect();
    println!("{} texts read back, {} otherwise", read.len(), wrong.len());
    assert!(wrong.is_empty() && read.len() > 1000, "{:#?}", &wrong[..wrong.len().min(20)]);
}

const NEWEST: &str = "27.3";

fn printed(format: &str, arguments: &[PredicateArgument], release: &str) -> String {
    let release = ReleaseRequest::Named(release.to_string());
    NSPredicate::predicate_with_format(format, arguments, &release)
        .unwrap_or_else(|e| panic!("{format}: {e:?}"))
        .predicate_format()
}

// call is predicate_format of a view that is written as in spec/foundation/nspredicate/built.yml.
fn call(view: &J, release: &str) -> J {
    json_of(&call_json("predicate_format", &json!({"view": nested::flat(view), "release": release}).to_string()))
}

fn codes(answer: &J) -> Vec<&str> {
    answer["warnings"].as_array().unwrap().iter().map(|w| w["code"].as_str().unwrap()).collect()
}

// What NSPredicate printed on 27.3 for these, none of which is a recorded question.
#[test]
fn values_print_as_on_27_3() {
    let value = |v: Value| printed("a == %@", &[PredicateArgument::Value(v)], NEWEST);
    for (text, expected) in [
        ("q\"b\\e", r#"a == "q\"b\\e""#),
        ("\u{7}\u{8}\t\n\r\u{7f}\u{1}\0", "a == \"\u{7}\u{8}\t\n\r\u{7f}\u{1}\0\""),
        ("\u{1f600}é\u{2028}\u{a0}'", "a == \"\u{1f600}é\u{2028}\u{a0}'\""),
        ("%@ %K $x", r#"a == "%@ %K $x""#),
        ("", r#"a == """#),
    ] {
        assert_eq!(value(Value::String(text.into())), expected);
    }
    for (real, expected) in [
        (1.0, "1"),
        (1e300, "1e+300"),
        (0.1, "0.1"),
        (-0.0, "-0"),
        (f64::NAN, "nan"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
        (1e15, "1000000000000000"),
        (1e16, "1e+16"),
        (123456789012345678.0, "1.234567890123457e+17"),
        (5e-324, "4.940656458412465e-324"),
        (1.0 / 3.0, "0.3333333333333333"),
    ] {
        assert_eq!(value(Value::Real(real)), format!("a == {expected}"));
    }
    for (path, expected) in [("true", "#true"), ("nil.nil", "#nil.#nil"), ("first.true", "#first.#true"), ("a.Size", "a.#Size"), ("self", "#self")] {
        let p = NSPredicate::predicate_with_format("%K == 1", &[PredicateArgument::KeyPath(path.into())], &ReleaseRequest::Named(NEWEST.into())).unwrap();
        assert_eq!((p.predicate_format(), p.predicate_format_warnings()), (format!("{expected} == 1"), vec![]));
        assert_eq!(NSPredicate::from_view(&p.view(), &ReleaseRequest::Named(NEWEST.into())).unwrap().view(), p.view());
    }
    assert_eq!(value(Value::Int(i64::MIN)), "a == -9223372036854775808");
    assert_eq!(value(Value::Date(Date::from_nanoseconds(123_456_789))), "a == CAST(0.123457, \"NSDate\")");
    let mixed = json!([{"real": "1"}, {"real": "NaN"}, true, null, "x\"", {"dictionary": {"k\"": [1]}}, {"data": "YWJj"}, {"date": "2001-01-01T00:00:00.5Z"}]);
    assert_eq!(
        value(Value::from_wire(&mixed).unwrap()),
        r#"a == {1, nan, 1, <null>, "x\"", {"k\"" = {1}}, {length = 3, bytes = 0x616263}, 2001-01-01 00:00:00 +0000}"#
    );
}

#[test]
fn formats_print_as_on_27_3() {
    for (format, expected) in [
        ("(a==1 OR b==2) AND c==3", "(a == 1 OR b == 2) AND c == 3"),
        ("a==1 AND (b==2 OR (c==3 AND d==4))", "a == 1 AND (b == 2 OR (c == 3 AND d == 4))"),
        ("NOT (a==1 AND b==2)", "NOT (a == 1 AND b == 2)"),
        ("NOT NOT a==1", "a == 1"),
        ("(a==1 AND b==2) AND c==3", "a == 1 AND b == 2 AND c == 3"),
        ("NOT (NOT (a==1 OR b==2))", "a == 1 OR b == 2"),
        ("a == - -1", "a == 1"),
        ("a == -(-b)", "a == 0 - (0 - b)"),
        ("a == 2**3**2", "a == (2 ** 3) ** 2"),
        ("a == 1-(2-3)", "a == 1 - (2 - 3)"),
        ("a == 1-2-3", "a == (1 - 2) - 3"),
        ("a == -b**2", "a == (0 - b) ** 2"),
        ("a == (b+1)[0]", "a == (b + 1)[0]"),
        ("a == b*(c+1)", "a == b * (c + 1)"),
        ("a.#in.#self.SELF == $#not", "a.#in.#self.SELF == $#not"),
        ("a == s MINUS (r UNION {2})", "a == s MINUS r UNION {2}"),
        ("a == (s minus r) UNION {2}", "a == s MINUS r UNION {2}"),
        ("a == (b + s) INTERSECT r + 1", "a == b + s INTERSECT r + 1"),
        ("a == p.@distinctUnionOfObjects.k", "a == p.@distinctUnionOfObjects.k"),
        ("a == distinct:(p)", "a == distinct:(p)"),
        ("SELF.a == 1", "a == 1"),
        ("a BETWEEN {1,2}", "a BETWEEN {1, 2}"),
        ("a IN {}", "a IN {}"),
        ("a ==[cdnl] 'x'", "a ==[cdln] \"x\""),
        ("NONE a == 1", "NOT ANY a == 1"),
        ("SOME a == 1", "ANY a == 1"),
    ] {
        assert_eq!(printed(format, &[], NEWEST), expected, "{format}");
    }
}

// These are of trees that no format makes, also as NSPredicate printed them on 27.3.
#[test]
fn built_trees_print_as_on_27_3() {
    let a = json!({"key_path": {"key_path": "a"}});
    let one = json!({"constant_value": {"constant_value": 1}});
    let c = json!({"comparison": {"left_expression": a, "right_expression": one}});
    let of = |kind: usize, all: &[&J]| json!({"compound": {"compound_predicate_type": kind, "subpredicates": all}});
    let call_of = |name: &str, all: &[&J]| json!({"function": {"function": name, "operand": null, "arguments": all}});
    let sides = |kind: &str, left: &J, right: &J| json!({kind: {"left_expression": left, "right_expression": right}});
    let plus = call_of("add:to:", &[&a, &one]);
    let operand_of = |name: &str, all: &[&J]| json!({"function": {"function": name, "operand": a, "arguments": all}});
    let with_options = |options: u64| json!({"comparison": {"left_expression": a, "right_expression": one, "options": options}});
    let ordered = |options: u64| json!({"comparison": {"left_expression": a, "right_expression": one, "predicate_operator_type": 0, "options": options}});
    let dates = |date: &str| json!({"constant_value": {"constant_value": [{"date": date}]}});
    let not_plus = call_of("onesComplement:", &[&plus]);
    for (view, expected) in [
        (of(0, &[&of(0, &[&c])]), "NOT (NOT a == 1)"),
        (of(1, &[&of(1, &[&c]), &c]), "(a == 1) AND a == 1"),
        (of(1, &[&of(1, &[]), &of(2, &[])]), "(TRUEPREDICATE) AND (FALSEPREDICATE)"),
        (of(2, &[&of(1, &[&c])]), "a == 1"),
        (of(0, &[&of(1, &[&c, &c]), &c]), "(a == 1 AND a == 1) NOT a == 1"),
        (not_plus.clone(), "(~a + 1)"),
        (call_of("onesComplement:", &[&not_plus]), "~(~a + 1)"),
        (call_of("multiply:by:", &[&not_plus, &one]), "(~a + 1) * 1"),
        (call_of("add:to:", &[&plus, &call_of("raise:toPower:", &[&a, &one])]), "(a + 1) + (a ** 1)"),
        (call_of("objectFrom:withIndex:", &[&call_of("objectFrom:withIndex:", &[&a, &one]), &plus]), "a[1][a + 1]"),
        (sides("union_set", &sides("union_set", &a, &one), &sides("minus_set", &a, &one)), "a UNION 1 UNION a MINUS 1"),
        (call_of("add:to:", &[&sides("intersect_set", &a, &one), &one]), "a INTERSECT 1 + 1"),
        (
            json!({"conditional": {"predicate": of(2, &[&c, &c]), "true_expression": a, "false_expression": call_of("now", &[])}}),
            "TERNARY(a == 1 OR a == 1, a, now())",
        ),
        (json!({"function": {"function": "x\"y:", "operand": a, "arguments": [one, plus]}}), "FUNCTION(a, \"x\"y:\" , 1, a + 1)"),
        (
            json!({"subquery": {"collection": {"aggregate": {"collection": [a, one]}}, "variable": "in", "predicate": c}}),
            "SUBQUERY({a, 1}, $#in, a == 1)",
        ),
        (
            json!({"key_path": {"key_path": "a.self.IN.Size.first.@count.ternary.\u{17f}elf"}}),
            "a.#self.#IN.#Size.#first.@count.ternary.#\u{17f}elf",
        ),
        // an operator leaves out its operand
        (operand_of("add:to:", &[&one, &plus]), "1 + (a + 1)"),
        (operand_of("onesComplement:", &[&one, &a]), "~1"),
        (operand_of("objectFrom:withIndex:", &[&a, &one]), "a[1]"),
        (call_of("multiply:by:", &[&operand_of("bitwiseAnd:with:", &[&a, &one]), &one]), "(a & 1) * 1"),
        (operand_of("modulus:by:", &[&a, &one]), "FUNCTION(a, \"modulus:by:\" , a, 1)"),
        (with_options(16), "a ==[w] 1"),
        (with_options(31), "a ==[cdlnw] 1"),
        (ordered(17), "a <[c] 1"),
        (ordered(16), "a <[] 1"),
        (dates("2001-01-01T00:00:00.9994999Z"), "{2001-01-01 00:00:00 +0000}"),
        (dates("2001-01-01T00:00:00.9995Z"), "{2001-01-01 00:00:01 +0000}"),
        (dates("2000-12-31T23:59:59.9995Z"), "{2001-01-01 00:00:00 +0000}"),
        (json!({"any_key": {}}), "ANYKEY"),
        (json!({"constant_value": {"constant_value": [[], {"dictionary": {"a": null}}]}}), "{{}, {\"a\" = <null>}}"),
        (json!({"constant_value": {"constant_value": null}}), "nil"),
    ] {
        assert_eq!(call(&view, NEWEST), json!({"format": expected, "warnings": []}), "{view}");
    }
}

// As 10.4 printed them for predicates whose variables had been substituted.
#[test]
fn arguments_over_lines_on_10_4_have_a_space_after_the_comma() {
    let past = [PredicateArgument::Value(Value::Date(Date::from_rfc3339("0001-01-01T00:00:00Z").unwrap()))];
    let format = "CAST(castObject:toType:(castObject:toType:(%@, 'NSNumber') + $day, 'NSDate'), 'NSString') == '0001-01-04 00:00:00 +0000'";
    let release = ReleaseRequest::Named("10.4.11".into());
    let day = Variables::from([("day".to_string(), Value::Int(86400))]);
    let p = NSPredicate::predicate_with_format(format, &past, &release).unwrap();
    let nested = "CAST(CAST(CAST(-63113904000.000000, \"NSDate\"), \"NSNumber\") + 86400, \"NSDate\")";
    assert_eq!(
        p.predicate_with_substitution_variables(&day).unwrap().predicate_format(),
        format!("CAST(\n    {nested}, \n    \"NSString\"\n) == \"0001-01-04 00:00:00 +0000\"")
    );
    let long = "a_key_that_makes_the_arguments_too_long";
    let three = format!("FUNCTION_of:a:b:({long}, {long}, 1)").replace("FUNCTION_of:a:b:", "modulus:by:").replace(", 1)", ")");
    assert_eq!(printed(&format!("{three} == 1"), &[], "10.4.11"), format!("modulus:by:(\n    {long}, \n    {long}\n) == 1"));
}

/// CASES are what a word that is a symbol or a constant prints as, and as NSPredicate printed it on 27.3.
const WORDS: [(&str, &str); 26] = [
    ("first == 1", "FIRST == 1"),
    ("first.a == size", "FIRST.a == SIZE"),
    ("first[0] == last[1]", "FIRST[0] == LAST[1]"),
    ("a.first == 1", "a.FIRST == 1"),
    ("a.b.first.c.d == 1", "a.b.FIRST.c.d == 1"),
    ("a.first.last == 1", "a.FIRST.LAST == 1"),
    ("a.first[0] == 1", "a.FIRST[0] == 1"),
    ("a.first[size].b == 1", "a.FIRST[SIZE].b == 1"),
    ("SELF.first == SELF.true", "SELF.FIRST == SELF.1"),
    ("first.SELF == a.first.SELF", "FIRST.SELF == a.FIRST.SELF"),
    ("a.first.'q' == 1", "a.FIRST.\"q\" == 1"),
    ("$x.first == {1, 2}.last", "$x.FIRST == {1, 2}.LAST"),
    ("(a.b).first == 1", "a.b.FIRST == 1"),
    ("a.true == 1", "a.1 == 1"),
    ("a.true.b == a.false[0]", "a.1.b == a.0[0]"),
    ("a.nil.b == a.nil", "a.nil.b == a.nil"),
    ("a[true] == a[NO]", "a[1] == a[0]"),
    ("a[YES].c == a[nil]", "a[1].c == a[nil]"),
    ("a[NULL] == a[FALSE]", "a[nil] == a[0]"),
    ("a[#self] == a[SELF]", "a[#self] == a[SELF]"),
    ("a[#first] == a[#true]", "a[#first] == a[#true]"),
    ("#first == a.#last", "#first == a.#last"),
    ("First == a.LAST", "FIRST == a.LAST"),
    ("a.YES == a.No", "a.1 == a.0"),
    ("a.NULL.b == a.Nil", "a.nil.b == a.nil"),
    ("a.FALSE[Size] == SIZE.b", "a.0[SIZE] == SIZE.b"),
];

#[test]
fn symbols_and_constants_print_and_read_back() {
    let release = ReleaseRequest::Named(NEWEST.into());
    let object = json!({"dictionary": {
        "first": {"dictionary": {"a": 1, "SELF": 2}}, "last": [1, 1], "size": 1, "q": 5, "i": "first",
        "a": {"dictionary": {"first": 1, "last": 2, "true": 1, "false": 0, "nil": {"dictionary": {"b": 1}}, "b": {"dictionary": {"first": 1}}}},
    }});
    let object = Value::from_wire(&object).unwrap();
    for (format, expected) in WORDS {
        let p = NSPredicate::predicate_with_format(format, &[], &release).unwrap();
        assert_eq!((p.predicate_format().as_str(), p.predicate_format_warnings()), (expected, vec![]), "{format}");
        let view = p.view();
        let back = NSPredicate::from_view(&view, &release).unwrap_or_else(|e| panic!("{format}: {e:?}"));
        assert_eq!(back.view(), view, "{format}");
        let answer = |p: &NSPredicate| p.evaluate_with_object(&object, &Variables::new()).map_err(|e| e.code);
        assert_eq!(answer(&back), answer(&p), "{format}");
        assert!(back.is_equal(&p), "{format}");
        let canonical = p.canonical_format();
        let again = NSPredicate::from_canonical(&canonical.format, &canonical.arguments, &release).unwrap();
        assert_eq!(again.view(), view, "{format} as {}", canonical.format);
        assert_eq!(NSPredicate::decode(&p.encode()).unwrap().view(), view, "{format}");
    }
}

// What the view can't show is different on a release, and the text comes with a warning that says what.
#[test]
fn a_text_that_is_known_to_be_different_has_a_warning() {
    let null = [PredicateArgument::Value(Value::Null)];
    for (format, arguments, release, what) in [
        ("a == %@", &null[..], NEWEST, Some("an NSNull for a null")),
        ("a == {1, %@}", &null, NEWEST, Some("an NSNull for a null")),
        ("a[%@] == 1", &null, NEWEST, Some("an NSNull for a null")),
        ("x.a[1][%@] == 1", &null, NEWEST, Some("an NSNull for a null")),
        ("a[nil] == 1 AND a[NULL] == 1", &[], NEWEST, None),
        ("a == nil AND '%@' == a", &[], NEWEST, None),
        ("a == 100000000000000000000", &[], NEWEST, Some("a whole number past 64 bits")),
        ("a == -9223372036854775809", &[], NEWEST, Some("a whole number past 64 bits")),
        ("a == 0x8000000000000000", &[], NEWEST, Some("a whole number past 64 bits")),
        ("a == 0x10000000000000000", &[], "10.12.6", Some("a whole number past 64 bits")),
        ("a == 0x10000000000000000", &[], NEWEST, None),
        ("a == 9223372036854775808.0", &[], NEWEST, None),
        ("a == 1e20 AND b == 0b11", &[], NEWEST, None),
        ("a == -9223372036854775808", &[], NEWEST, None),
        ("a == -(-9223372036854775808)", &[], NEWEST, None),
        ("a.FIRST == Size AND a.NULL == a.yes", &[], NEWEST, None),
        ("a.self == a.#NULL AND a.'NULL' == #SIZE", &[], NEWEST, None),
        ("a == CAST('2001-01-02', 'NSDate')", &[], NEWEST, Some("another constant for a CAST")),
        ("a == CAST(CAST(1, 'NSDate'), 'NSDecimalNumber')", &[], NEWEST, None),
        ("a == CAST(CAST(1, 'NSDate'), 'NSDecimalNumber')", &[], "10.6.8", Some("another constant for a CAST")),
        ("a == CAST(CAST(9e6, 'NSDate'), 'NSDecimalNumber')", &[], "10.6.8", None),
        ("a == CAST(CAST(1, 'NSDate'), 'NSString')", &[], NEWEST, None),
        ("a == CAST(CAST(1, 'NSDate'), 'NSString')", &[], "10.6.8", Some("another constant for a CAST")),
        ("a == CAST(CAST(0.9996, 'NSDate'), 'NSString')", &[], NEWEST, None),
        ("a == CAST(CAST(-1e11, 'NSDate'), 'NSString')", &[], "10.13.6", None),
        ("a == CAST(CAST(-1e11, 'NSDate'), 'NSString')", &[], "10.9.5", None),
        ("a == CAST(CAST(1e15, 'NSDate'), 'NSString')", &[], "10.8.5", Some("another constant for a CAST")),
        ("a == CAST(CAST(1e15, 'NSDate'), 'NSString')", &[], "10.9.5", None),
        ("a == CAST(1e12, 'NSDate')", &[], NEWEST, None),
        ("a == CAST(CAST('NSString', 'Class'), 'NSString')", &[], NEWEST, None),
        ("a LIKE[cW] 'x'", &[], NEWEST, Some("the option w")),
        ("a LIKE[w] 'x'", &[], "10.7.5", Some("the option w")),
        ("a LIKE[w] 'x'", &[], "10.6.8", None),
        ("FUNCTION(a, 'valueForKeyPath:', 'b') == 1", &[], NEWEST, None),
        ("FUNCTION(a, 'valueForKeyPath:', b.c) == a.'b'", &[], NEWEST, None),
        ("a ==[w] 'x' OR a <[w] 'x' OR a LIKE[z] 'x'", &[], NEWEST, None),
        ("a == -18446744073709551616", &[], NEWEST, None),
        ("a == -18446744073709551616", &[], "10.12.6", Some("a whole number past 64 bits")),
        ("a == CAST('1e19', 'NSNumber')", &[], NEWEST, Some("another constant for a CAST")),
        ("a == CAST('0x10', 'NSDecimalNumber') OR a == CAST('12.5x', 'NSDecimalNumber')", &[], NEWEST, None),
        ("a == CAST('0x10', 'NSNumber') OR a == CAST('1.5', 'NSDecimalNumber')", &[], NEWEST, None),
        ("a == CAST('0.1000000000000000055', 'NSDecimalNumber')", &[], NEWEST, Some("another constant for a CAST")),
        ("a == CAST('0.1000000000000000055', 'NSNumber')", &[], NEWEST, None),
        ("a == CAST('0.1234567890123456789 ', 'NSNumber')", &[], NEWEST, Some("another constant for a CAST")),
        ("a == CAST(9007199254740993, 'NSDecimalNumber')", &[], NEWEST, Some("another constant for a CAST")),
        (
            "a == CAST('-0', 'NSDecimalNumber') OR a == CAST('0.10 ', 'NSNumber') OR a == CAST(%@, 'NSDecimalNumber')",
            &[PredicateArgument::Value(Value::Real(f64::NEG_INFINITY))],
            NEWEST,
            None,
        ),
        ("a == CAST(%@, 'NSDate')", &[PredicateArgument::Value(Value::Real(f64::NAN))], NEWEST, None),
        ("a == -644185534578688646841", &[], NEWEST, None),
        ("a == CAST(CAST(1e12, 'NSDate'), 'NSDate')", &[], NEWEST, Some("another constant for a CAST")),
    ] {
        let p = NSPredicate::predicate_with_format(format, arguments, &ReleaseRequest::Named(release.into())).unwrap_or_else(|e| panic!("{format}: {e:?}"));
        let warnings = p.predicate_format_warnings();
        match what {
            None => assert_eq!(warnings, [], "{format}"),
            Some(what) => assert!(
                warnings.len() == 1 && warnings[0].code == "text-differs" && warnings[0].message.contains(what),
                "{format}: {warnings:?}"
            ),
        }
        let view = json_of(&call_json("view", &json!({"compiled": p.encode()}).to_string()));
        let expected: Vec<_> = warnings.iter().map(|w| json!({"code": w.code, "message": w.message})).collect();
        assert_eq!(view["text_warnings"].as_array().cloned().unwrap_or_default(), expected, "{format}");
        assert_eq!(view["text_warnings"].is_null(), expected.is_empty());
    }
    let expression = json_of(&call_json("expression", r#"{"format": "a + %@", "arguments": [{"value": null}], "release": "27.3"}"#));
    assert_eq!(expression["text_warnings"][0]["code"], "text-differs");
    let e = CompiledExpression::compile("a + %@", &null, &ReleaseRequest::Named(NEWEST.into())).unwrap();
    assert_eq!(codes_of(&e.description_warnings()), ["text-differs"]);
}

// A view has the nil and the real of the library, so the warnings about them are only in what the view came from. Those that the view does show come with its text.
#[test]
fn the_text_of_a_view_has_its_warnings() {
    let release = ReleaseRequest::Named("26.0".into());
    let p = NSPredicate::predicate_with_format("a == %@", &[PredicateArgument::Value(Value::Null)], &release).unwrap();
    let text = p.view().predicate_format(&release).unwrap();
    assert_eq!((text.text.as_str(), text.warnings), ("a == nil", vec![]));
    assert_eq!(codes_of(&p.predicate_format_warnings()), ["text-differs"]);

    let date = NSExpression::ConstantValue(Value::from_wire(&json!([{"date": "2001-01-01T00:00:00.9996Z"}])).unwrap());
    let text = date.description(&release).unwrap();
    assert_eq!(text.text, "{2001-01-01 00:00:01 +0000}");
    assert_eq!(codes_of(&text.warnings), ["text-unconfirmed"]);
    let equal = View::Comparison(view::NSComparisonPredicate {
        left_expression: date.clone(),
        right_expression: date,
        comparison_predicate_modifier: view::NSComparisonPredicateModifier::Direct,
        predicate_operator_type: view::NSPredicateOperatorType::EqualTo,
        options: view::NSComparisonPredicateOptions(0),
    });
    let text = equal.predicate_format(&release).unwrap();
    let made = NSPredicate::from_view(&equal, &release).unwrap();
    assert_eq!((&text.text, &text.warnings), (&made.predicate_format(), &made.predicate_format_warnings()));
    assert_eq!(codes_of(&text.warnings), ["text-unconfirmed"]);
}

// Printing one gives Apple's text, as description does there. The canonical format has to be asked for.
#[test]
fn a_predicate_and_an_expression_print_as_apples_text() {
    let release = ReleaseRequest::Named(NEWEST.into());
    let p = NSPredicate::predicate_with_format("a==1.0&&NOT b == %@", &[PredicateArgument::Value(Value::Data(vec![1]))], &release).unwrap();
    assert_eq!(p.to_string(), "a == 1 AND (NOT b == {length = 1, bytes = 0x01})");
    assert_eq!(p.to_string(), p.predicate_format());
    assert_eq!(p.canonical_format().format, "a == 1.0 AND NOT b == %@");
    let e = CompiledExpression::compile("a+1.0", &[], &release).unwrap();
    assert_eq!((e.to_string(), e.description()), ("a + 1".into(), "a + 1".into()));
    assert_eq!(e.view().description(&release).unwrap().to_string(), "a + 1");
}

#[test]
fn long_numbers_and_far_dates_print_as_on_27_3() {
    let real = |f| [PredicateArgument::Value(Value::Real(f))];
    for (format, arguments, expected) in [
        ("a == -644185534578688646841", &[][..], "a == -6.441855345786885e+20"),
        ("a == CAST('0x1F', 'NSDecimalNumber')", &[], "a == 0"),
        ("a == CAST('12.5x', 'NSDecimalNumber')", &[], "a == 12.5"),
        ("a == CAST(%@, 'NSDecimalNumber')", &real(f64::NEG_INFINITY), "a == 0"),
        ("a == CAST(%@, 'NSDate')", &real(f64::NAN), "a == CAST(nan, \"NSDate\")"),
        ("a == CAST(%@, 'NSDate')", &real(f64::INFINITY), "a == CAST(inf, \"NSDate\")"),
        ("a == CAST(%@, 'NSDate')", &real(f64::NEG_INFINITY), "a == CAST(-inf, \"NSDate\")"),
        ("a == CAST(-1e19, 'NSDate')", &[], "a == CAST(-10000000000000000000.000000, \"NSDate\")"),
        ("a == CAST(CAST(1e19, 'NSDate'), 'NSNumber')", &[], "a == 1e+19"),
    ] {
        assert_eq!(printed(format, arguments, NEWEST), expected);
    }
}

#[test]
fn a_between_that_10_4_keeps_has_a_warning() {
    let nested = |levels: usize| (0..levels).fold("{1, 2}".to_string(), |e, _| format!("{{1, SUBQUERY(a, $x, $x BETWEEN {e}).@count}}"));
    let p = |levels| NSPredicate::predicate_with_format(&format!("a BETWEEN {}", nested(levels)), &[], &ReleaseRequest::Named("10.4.11".into())).unwrap();
    assert_eq!(p(1).predicate_format_warnings(), []);
    let deep = p(3);
    assert!(deep.predicate_format().contains("BETWEEN"));
    assert_eq!(codes_of(&deep.predicate_format_warnings()), ["text-differs", "text-unconfirmed"]);
}

#[test]
fn the_least_integer_is_one() {
    let least = |format: &str, release: &str| {
        let p = NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::Named(release.into())).unwrap();
        assert_eq!(NSPredicate::decode(&p.encode()).unwrap().predicate_format(), p.predicate_format());
        p.predicate_format()
    };
    for format in ["a == -9223372036854775808", "a == -(9223372036854775808)", "a == -09223372036854775808"] {
        assert_eq!(least(format, NEWEST), "a == -9223372036854775808", "{format}");
        assert_eq!(least(format, "10.12.6"), "a == -9223372036854775807", "{format}");
        assert_eq!(least(format, "10.4.11"), "a == -9223372036854775807", "{format}");
    }
    assert_eq!(least("a == - -9223372036854775808", NEWEST), "a == -9223372036854775808");
    let argument = [PredicateArgument::Value(Value::Int(i64::MIN))];
    assert_eq!(
        printed("a == %@ AND a == -%@", &[argument.clone(), argument].concat(), "10.12.6"),
        "a == -9223372036854775808 AND a == -9223372036854775808"
    );
}

// A key path of a format and one that was made with the selector valueForKeyPath: are equal, and each has its own text, also in a predicate made from its view.
#[test]
fn a_key_path_has_the_text_of_how_it_was_made() {
    let release = ReleaseRequest::Named(NEWEST.into());
    let compile = |format: &str| NSPredicate::predicate_with_format(format, &[], &release).unwrap();
    let both = |of: &[&NSPredicate]| {
        let and = View::Compound(view::NSCompoundPredicate {
            compound_predicate_type: view::NSCompoundPredicateType::And,
            subpredicates: of.iter().map(|p| p.view()).collect(),
        });
        let p = NSPredicate::from_view(&and, &release).unwrap();
        assert_eq!(p.predicate_format(), and.predicate_format(&release).unwrap().text);
        assert_eq!(NSPredicate::decode(&p.encode()).unwrap().predicate_format(), p.predicate_format());
        assert_eq!(p.predicate_format_warnings(), []);
        p.predicate_format()
    };
    let item = compile("a.b[0] == 1");
    assert_eq!((item.predicate_format(), item.predicate_format_warnings()), ("a.b[0] == 1".into(), vec![]));
    assert_eq!(both(&[&item, &compile("$v.k == SELF.x.'y'")]), r#"a.b[0] == 1 AND $v.k == x."y""#);

    let made = |view: &J| {
        let made = json_of(&call_json("compile_view", &json!({"view": view, "release": NEWEST}).to_string()));
        NSPredicate::decode(made["compiled"].as_str().unwrap()).unwrap()
    };
    let constant = |of: J| json!({"constant_value": {"constant_value": of}});
    let read = json!({"function": {"function": "valueForKeyPath:", "operand": {"key_path": {"key_path": "a"}}, "arguments": [constant(json!("b"))]}});
    let view = nested::flat(&json!({"comparison": {"left_expression": read, "right_expression": constant(json!(1))}}));
    let (by_selector, parsed) = (made(&view), compile("a.'b' == 1"));
    assert_eq!(by_selector.predicate_format(), r#"FUNCTION(a, "valueForKeyPath:" , "b") == 1"#);
    assert_eq!(parsed.predicate_format(), r#"a."b" == 1"#);
    assert_eq!(both(&[&by_selector, &parsed]), r#"FUNCTION(a, "valueForKeyPath:" , "b") == 1 AND a."b" == 1"#);
    assert_eq!(json_of(&call_json("view", &json!({"compiled": by_selector.encode()}).to_string()))["view"], view);
    // its text read again is the same call, and answers as the key path does
    let called = compile(&by_selector.predicate_format());
    assert!(called.same_tree(&by_selector) && called.is_equal(&by_selector));
    assert_eq!(called.predicate_format(), by_selector.predicate_format());
    assert_eq!(both(&[&called, &parsed]), both(&[&by_selector, &parsed]));

    assert!(by_selector.is_equal(&parsed) && !by_selector.same_tree(&parsed));
    assert!(by_selector.view() == parsed.view() && by_selector.view().strict_hash() == parsed.view().strict_hash());
    assert_eq!(by_selector.canonical_format().format, r#"FUNCTION(a, "valueForKeyPath:", "b") == 1"#);
    for object in [json!({"dictionary": {"a": {"dictionary": {"b": 1}}}}), json!({"dictionary": {"a": null}}), json!(null)] {
        let object = Value::from_wire(&object).unwrap();
        let answer = |p: &NSPredicate| p.evaluate_detailed(&object, &Default::default(), None).outcome.map_err(|e| e.code);
        assert_eq!(answer(&by_selector), answer(&parsed), "{object:?}");
        assert_eq!(answer(&called), answer(&parsed), "{object:?}");
    }

    // a view from before it said so is that of a key path, and one that says it of anything else is none of NSPredicate's
    let with = |field: &str, value: Option<J>| {
        let mut other = view.clone();
        let nodes = other["nodes"].as_array_mut().unwrap();
        let function = nodes.iter_mut().find_map(|n| n.get_mut("function")).unwrap().as_object_mut().unwrap();
        function.remove(field);
        function.extend(value.map(|v| (field.to_string(), v)));
        other
    };
    assert_eq!(both(&[&made(&with("class_name", None))]), r#"a."b" == 1"#);
    for (field, value) in [
        ("class_name", json!("NSKeyPathExpression")),
        ("class_name", json!(null)),
        ("operand", json!(null)),
        ("function", json!("valueForKey:")),
    ] {
        let other = with(field, Some(value));
        for op in ["compile_view", "predicate_format"] {
            let answer = json_of(&call_json(op, &json!({"view": other, "release": NEWEST}).to_string()));
            assert_eq!(answer["error"]["code"], "view-invalid", "{op} with {other}");
        }
    }
}

#[test]
fn what_no_release_was_seen_to_print_has_a_warning() {
    let two_keys = json!({"constant_value": {"constant_value": {"dictionary": {"b": 1, "a": {"dictionary": {"d": 2, "c": 3}}}}}});
    let answer = call(&two_keys, NEWEST);
    assert_eq!(answer["format"], r#"{"a" = {"c" = 3, "d" = 2}, "b" = 1}"#);
    assert_eq!(codes(&answer), ["text-unconfirmed"]);
    assert_eq!(
        answer["warnings"][0]["message"],
        "predicateFormat may be different on macOS 27.3-26C60 in the order of the keys of a dictionary"
    );

    let empty = json!({"compound": {"compound_predicate_type": 1, "subpredicates": []}});
    assert_eq!(codes(&call(&empty, "12.7.6")), [""; 0]);
    let a = json!({"key_path": {"key_path": "a"}});
    let sides = |kind: &str| json!({kind: {"left_expression": a, "right_expression": a}});
    let between = json!({"comparison": {"left_expression": a, "right_expression": a, "predicate_operator_type": 100}});
    let conditional = json!({"conditional": {"predicate": {"constant": {"value": true}}, "true_expression": a, "false_expression": a}});
    let added = json!({"function": {"function": "add:to:", "operand": a, "arguments": [a, a]}});
    let date = json!({"constant_value": {"constant_value": [{"date": "2001-01-01T00:00:00.9996Z"}]}});
    for (view, unconfirmed, seen) in [
        (sides("union_set"), "10.4.11", "10.5.8"),
        (sides("intersect_set"), "10.4.11", "10.5.8"),
        (sides("minus_set"), "10.4.11", "10.5.8"),
        (conditional, "10.5.8", "10.6.8"),
        (between, "10.4.11", "10.5.8"),
        (added, "26.0", "27.3"),
        (date, "26.0", "27.3"),
        (empty, "10.4.11", "10.5.8"),
    ] {
        assert_eq!(codes(&call(&view, unconfirmed)), ["text-unconfirmed"], "{view} on {unconfirmed}");
        assert_eq!(codes(&call(&view, seen)), [""; 0], "{view} on {seen}");
    }

    // a release that wasn't recorded prints as the nearest, and has no warning for that
    assert_eq!(call(&json!({"any_key": {}}), "14.5"), json!({"format": "ANYKEY", "warnings": []}));

    let release = ReleaseRequest::Named(NEWEST.into());
    let arguments = [PredicateArgument::Value(Value::from_wire(&json!({"dictionary": {"b": 1, "a": 2}})).unwrap())];
    let p = NSPredicate::predicate_with_format("x == %@", &arguments, &release).unwrap();
    assert_eq!(p.predicate_format(), r#"x == {"a" = 2, "b" = 1}"#);
    assert_eq!(p.predicate_format_warnings().iter().map(|w| w.code).collect::<Vec<_>>(), ["text-unconfirmed"]);
    assert!(NSPredicate::predicate_with_format("x == 1", &[], &release).unwrap().predicate_format_warnings().is_empty());
}

fn number(n: i64) -> NSExpression {
    NSExpression::ConstantValue(Value::Int(n))
}

fn function(name: &str, arguments: Vec<NSExpression>) -> NSExpression {
    NSExpression::Function {
        function: name.to_string(),
        operand: None,
        arguments,
        class_name: None,
    }
}

// The time goes with the length of the text, also on 10.4, where the length of arguments decides whether they are on one line, and those around them have to know it too.
#[test]
fn a_long_text_takes_no_longer_than_it_has_to() {
    let nested = |levels: usize| (0..levels).fold(number(1), |e, _| function("max:", vec![e, NSExpression::KeyPath("a_key_of_a_few_characters".into())]));
    let start = std::time::Instant::now();
    let wide = NSExpression::Aggregate((0..500).map(|_| nested(200)).collect());
    let text = wide.description(&ReleaseRequest::Named("10.4.11".into())).unwrap().text;
    assert!(text.len() > 3_000_000 && text.starts_with("{max:(\n    max:(\n"), "{}", text.len());
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}

#[test]
fn only_a_call_limits_how_long_a_text_is() {
    // each key has a # more in the text, which makes it longer than 16 MiB where the view isn't
    let keys = "in.".repeat(4_400_000);
    let text = NSExpression::KeyPath(keys.clone()).description(&ReleaseRequest::Named(NEWEST.into())).unwrap().text;
    assert_eq!(text.len(), 4 * 4_400_000);
    let view = json!({"key_path": {"key_path": keys}});
    assert_eq!(call(&view, NEWEST)["error"]["code"], "text-too-long");
    // on 10.4 it is also what is tried for one line
    assert_eq!(
        call(&json!({"function": {"function": "abs:", "operand": null, "arguments": [view]}}), "10.4.11")["error"]["code"],
        "text-too-long"
    );
}

#[test]
fn what_isnt_a_predicate_has_no_text() {
    let one = json!({"constant_value": {"constant_value": 1}});
    let comparison = |fields: J| {
        let mut c = json!({"left_expression": one, "right_expression": one});
        c.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        json!({ "comparison": c })
    };
    for (view, code) in [
        (comparison(json!({"predicate_operator_type": 11})), "operator-type-unknown"),
        (comparison(json!({"comparison_predicate_modifier": 3})), "modifier-unknown"),
        (json!({"compound": {"compound_predicate_type": 0, "subpredicates": []}}), "not-without-predicate"),
        ((0..600).fold(one.clone(), |e, _| json!({"aggregate": {"collection": [e]}})), "nesting-too-deep"),
    ] {
        assert_eq!(call(&view, NEWEST)["error"]["code"], code);
    }
    let answer = json_of(&call_json("predicate_format", r#"{"release": "27.3"}"#));
    assert_eq!(answer["error"]["code"], "request-invalid", "{answer}");
    assert_eq!(
        json_of(&call_json("predicate_format", r#"{"view": {"nodes": [{"any_key": {}}], "root": 0}, "release": "9.9"}"#))["error"]["phase"],
        "release"
    );
}

// The highest trees are written on a 1 MB stack in an optimized build (tools/stack-probe.sh measures how little is enough).
#[cfg(not(debug_assertions))]
#[test]
fn deepest_texts_1_mb() {
    let kb: usize = std::env::var("NSP_STACK_KB").ok().and_then(|s| s.parse().ok()).unwrap_or(1024);
    let run = || {
        // each level is an OR and an AND, so the tree is twice as high as the parentheses are deep. For a nil the format is compiled again.
        let formats = [
            common::deepest(),
            common::deepest_trees(),
            vec![format!("{}a == nil{}", "a == 1 OR b == 2 AND (".repeat(254), ")".repeat(254))],
        ]
        .concat();
        // as high as a view can be, in each of the ways that take the most
        let highest = 520;
        let a = json!({"key_path": {"key_path": "a"}});
        let views = [
            (0..highest).fold(a.clone(), |e, _| json!({"function": {"function": "abs:", "operand": null, "arguments": [e]}})),
            (0..highest).fold(a.clone(), |e, _| json!({"function": {"function": "add:to:", "operand": null, "arguments": [e, a]}})),
            (0..highest).fold(a.clone(), |e, _| json!({"function": {"function": "count", "operand": e, "arguments": []}})),
            (0..highest / 2).fold(
                a.clone(),
                |e, _| json!({"subquery": {"collection": a, "variable": "x", "predicate": {"comparison": {"left_expression": e, "right_expression": a}}}}),
            ),
        ];
        for release in [NEWEST, "10.9", "10.5.8", "10.4.11"] {
            for format in &formats {
                // some of these need syntax that 10.4 and 10.5 don't have
                let Ok(p) = NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::Named(release.to_string())) else {
                    assert!(release.starts_with("10.4") || release.starts_with("10.5"), "{format:.80}");
                    continue;
                };
                let answer = call_json("predicate_format", &format!(r#"{{"compiled":{}}}"#, p.encode()));
                assert_eq!(json_of(&answer)["format"], p.predicate_format());
            }
            for view in &views {
                assert!(call(view, release)["format"].is_string());
            }
        }
    };
    std::thread::Builder::new().stack_size(kb << 10).spawn(run).unwrap().join().unwrap();
}
