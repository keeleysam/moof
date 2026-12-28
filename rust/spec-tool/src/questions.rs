/*!
`spec-tool questions` writes questions for tools/compare-apple, which puts each to NSPredicate and to this library: a line of JSON with an id, the request (spec/foundation/wire.md, without a release) and, for a difference that is known, where it is listed. One of the text alone is "listed text" instead.

They are those of the fixtures, each once, or with `--random N` predicates made by a grammar, or with `--patterns N` regular expressions for MATCHES, each with a text. A seed gives the same ones each time. With `--timing` they are predicates to measure.
*/

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value as J};
use serde_yaml::Value as Y;

use moof::call_json;
use moof::foundation::evaluate_predicate_json;

use crate::{nested, plain_wire, read, spec_wire, yaml, NOW};

#[path = "../../uregex/examples/compare/grammar.rs"]
pub mod grammar;

const LIVE: &str = "spec/foundation/nspredicate/live-differences.yml";
const TEXTS: &str = "spec/foundation/nspredicate/text-differences.yml";

/// Live is spec/foundation/nspredicate/live-differences.yml: the codes, the parts of expressions, the numbers that arithmetic takes as others, and the ids and formats of single questions. And the ids of questions of which only the text differs, which it has too, and spec/foundation/nspredicate/text-differences.yml for the newest release.
pub struct Live {
    texts: HashSet<String>,
    parts: HashSet<String>,
    arithmetic: Vec<(String, String)>,
    codes: HashSet<String>,
    questions: HashSet<String>,
}

impl Live {
    pub fn read() -> Live {
        let y = yaml(LIVE);
        let all = |list: &str, fields: &[&str]| -> HashSet<String> {
            let entries = y[list].as_sequence().expect("a list");
            entries
                .iter()
                .map(|e| fields.iter().find_map(|f| e.get(f)).and_then(Y::as_str).expect("an entry names its question").to_string())
                .collect()
        };
        let texts = yaml(TEXTS)["texts"].as_sequence().expect("a list").clone();
        let newest = texts.iter().filter(|d| d.get("to").is_none()).flat_map(|d| d["questions"].as_sequence().expect("questions"));
        Live {
            texts: newest.map(|id| id.as_str().expect("an id").to_string()).chain(all("texts", &["id"])).collect(),
            parts: all("parts", &["part"]),
            arithmetic: (y["arithmetic"].as_sequence().expect("a list").iter())
                .map(|e| (e["part"].as_str().expect("a part").to_string(), e["taken_as"].as_str().expect("a number").to_string()))
                .collect(),
            codes: all("codes", &["code"]),
            questions: all("questions", &["id", "format"]),
        }
    }

    // wrapped is the answer that NSPredicate has instead of this one, where a number that is added or subtracted counts as another one there and the answer here changes with it.
    fn wrapped(&self, request: &J, answer: &J) -> Option<bool> {
        let format = request["format"].as_str().expect("a format");
        let taken = self.arithmetic.iter().fold(format.to_string(), |format, (part, number)| {
            let (mut out, mut from) = (String::new(), 0);
            for (at, _) in format.match_indices(part.as_str()) {
                let (before, after) = (&format[..at], &format[at + part.len()..]);
                let operand = before.trim_end().ends_with(['+', '-']) || after.trim_start().starts_with('+');
                out += &format[from..at];
                out += if operand { number } else { part };
                from = at + part.len();
            }
            out + &format[from..]
        });
        if taken == format {
            return None;
        }
        let mut request = request.clone();
        request["format"] = json!(taken);
        let other: J = serde_json::from_str(&evaluate_predicate_json(&request.to_string())).expect("an answer is JSON");
        other["result"].as_bool().filter(|&other| answer["result"].as_bool() == Some(!other))
    }

    // line is the question, or None when it isn't a predicate and an object but a request that can't be read.
    fn line(&self, id: &str, request: &J, listed: Option<&String>) -> Option<String> {
        let request_text = request.to_string();
        let mut asked = request.clone();
        asked.as_object_mut().expect("an object").remove("large");
        let answer: J = serde_json::from_str(&evaluate_predicate_json(&asked.to_string())).expect("an answer is JSON");
        let error = &answer["error"];
        if error["phase"] == "request" {
            return None;
        }
        let live = [id, request["format"].as_str().expect("a format")].iter().any(|q| self.questions.contains(*q)) || error["code"].as_str().is_some_and(|c| self.codes.contains(c));
        let mut q = json!({"id": id, "request": request_text});
        if let Some(l) = listed.map(String::as_str).or(live.then_some(LIVE)) {
            q["listed"] = json!(l);
        }
        if self.texts.contains(id) {
            q["listed text"] = json!(true);
        }
        if let Some(other) = self.wrapped(request, &answer) {
            q["listed answer"] = json!(other.to_string());
        }
        Some(format!("{q}\n"))
    }
}

// built is the question of a predicate made from a view, which is shown as its canonical format.
impl Live {
    pub fn built(&self, id: &str, request: J, listed: Option<&str>) -> String {
        let compiled: J = serde_json::from_str(&call_json("compile_view", &json!({"view": request["view"]}).to_string())).expect("an answer is JSON");
        let live = self.questions.contains(id) || compiled["error"]["code"].as_str().is_some_and(|c| self.codes.contains(c));
        let mut q = json!({"id": id, "request": request.to_string(), "shown": compiled["derived"]["canonical"]["format"]});
        if let Some(l) = listed.or(live.then_some(LIVE)) {
            q["listed"] = json!(l);
        }
        format!("{q}\n")
    }

    // expression is the question of what an expression's value is.
    fn expression(&self, id: &str, request: J, listed: Option<&str>) -> String {
        let ask = |op: &str, request: J| -> J { serde_json::from_str(&call_json(op, &request.to_string())).expect("an answer is JSON") };
        let made = ask("expression", json!({"format": request["expression"], "arguments": request["arguments"]}));
        let answer = if made["view"].is_null() {
            made
        } else {
            ask(
                "expression_value",
                json!({"view": made["view"], "object": request["object"], "variables": request["variables"], "now": NOW}),
            )
        };
        let text = request["expression"].as_str().expect("a format");
        let live = self.questions.contains(text) || self.parts.iter().any(|p| text.contains(p.as_str())) || answer["error"]["code"].as_str().is_some_and(|c| self.codes.contains(c));
        let mut q = json!({"id": id, "request": request.to_string()});
        if let Some(l) = listed.or(live.then_some(LIVE)) {
            q["listed"] = json!(l);
        }
        format!("{q}\n")
    }
}

// key is what a question is known by: its format, and its variables as JSON text.
fn key(format: &str, variables: Option<&J>) -> (String, String) {
    let variables = variables.filter(|v| v.as_object().is_some_and(|m| !m.is_empty()));
    (format.to_string(), variables.map(J::to_string).unwrap_or_default())
}

// listed is where each known difference is listed that the newest recordings have, as in rust/core/tests/recordings.rs.
fn listed() -> HashMap<(String, String), String> {
    let text = |y: &Y| y.as_str().expect("a string").to_string();
    let variables = |y: &Y| y.get("variables").map(|v| serde_json::to_value(v).expect("YAML as JSON"));
    let reference = text(&yaml("spec/foundation/nspredicate/apple-version-differences.yml")["reference"]);
    let mut out = HashMap::new();
    for d in yaml("spec/foundation/nspredicate/recording-differences.yml")["differences"].as_sequence().expect("differences") {
        if d["recordings"].as_sequence().expect("recordings").iter().any(|r| r.as_str() == Some(&reference)) {
            out.insert(key(&text(&d["format"]), variables(d).as_ref()), "spec/foundation/nspredicate/recording-differences.yml".to_string());
        }
    }
    for c in yaml("spec/foundation/nspredicate/eval.yml")["cases"].as_sequence().expect("cases") {
        if c.get("known_difference").is_some() {
            out.insert(key(&text(&c["format"]), variables(c).as_ref()), format!("spec/foundation/nspredicate/eval.yml {}", text(&c["id"])));
        }
    }
    for c in yaml("spec/foundation/nspredicate/parse.yml")["fails"].as_sequence().expect("fails") {
        // the field that says NSPredicate parses it is found by its value, since its name is one a rename of this project would change
        if c.as_mapping().is_some_and(|m| m.values().any(|v| v.as_str() == Some("parses"))) {
            out.insert(key(&text(&c["predicate"]), None), "spec/foundation/nspredicate/parse.yml".to_string());
        }
    }
    out
}

/// fixtures is each question of the fixtures once.
pub fn fixtures() -> String {
    let (listed, live) = (listed(), Live::read());
    let (mut seen, mut out) = (HashSet::new(), String::new());
    for file in ["parse", "eval", "examples", "recordings"] {
        for l in read(&format!("spec/foundation/nspredicate/fixtures/{file}.ndjson")).lines() {
            let fixture: J = serde_json::from_str(l).expect("a fixture is JSON");
            let request = fixture["request"].as_str().expect("a request");
            // some fixtures are requests that can't be read
            let Ok(J::Object(mut request)) = serde_json::from_str(request) else { continue };
            let Some(format) = request.get("format").and_then(J::as_str).map(str::to_string) else { continue };
            request.remove("release");
            // nobody can give a Mac the seed of its random numbers, so what depends on one can't be asked
            if request.remove("random").is_some() && fixture["id"].as_str().is_some_and(|id| id.starts_with("eval:random-")) {
                continue;
            }
            request.insert("now".into(), json!(NOW));
            for (name, empty) in [("object", json!(null)), ("variables", json!({}))] {
                if request.get(name) == Some(&empty) {
                    request.remove(name);
                }
            }
            let known = listed
                .get(&key(&format, request.get("variables")))
                .or_else(|| listed.get(&key(&format, None)).filter(|l| *l == "spec/foundation/nspredicate/parse.yml"));
            let request = J::Object(request);
            if seen.insert(request.to_string()) {
                out += &live.line(fixture["id"].as_str().expect("an id"), &request, known).unwrap_or_default();
            }
        }
    }
    // a case for one release is a question for all of them, and some of those are the same but for the release
    for c in yaml("spec/foundation/nspredicate/built.yml")["cases"].as_sequence().expect("cases") {
        let field = |name: &str| c.get(name).map_or(J::Null, spec_wire);
        let mut request = json!({"view": nested::flat(&field("view")), "object": field("object"), "variables": field("variables"), "now": NOW});
        for name in ["equal_to", "isnt_equal_to"] {
            if c.get(name).is_some() {
                request["other_format"] = field(name);
            }
        }
        if seen.insert(request.to_string()) {
            out += &live.built(
                &format!("built.yml:{}", field("id").as_str().expect("an id")),
                request,
                c.get("apple").map(|_| "spec/foundation/nspredicate/built.yml"),
            );
        }
    }
    for c in yaml("spec/foundation/nspredicate/expressions.yml")["cases"].as_sequence().expect("cases") {
        let field = |name: &str| c.get(name).map_or(J::Null, spec_wire);
        let mut request = json!({"expression": field("format"), "object": field("object"), "now": NOW});
        for name in ["arguments", "variables"] {
            if c.get(name).is_some() {
                request[name] = field(name);
            }
        }
        if seen.insert(request.to_string()) {
            out += &live.expression(
                &format!("expressions.yml:{}", field("id").as_str().expect("an id")),
                request,
                c.get("apple").map(|_| "spec/foundation/nspredicate/expressions.yml"),
            );
        }
    }
    out
}

/// TIMED is how many of the fixtures are measured.
const TIMED: usize = 200;

/// timing is the predicates that are measured: the cases of the benchmarks and some more, which have a name, and TIMED of the fixtures, spread evenly over those that are true or false. None has a time, so that the library reads the clock as it does for most callers.
pub fn timing() -> String {
    let mut out = String::new();
    for file in ["tools/bench/cases.json", "tools/compare-apple/timing.json"] {
        // JSON is YAML too
        for case in yaml(file).as_sequence().expect("cases") {
            let request = json!({"format": spec_wire(&case["format"]), "object": plain_wire(&case["object"])});
            out += &format!("{}\n", json!({"id": spec_wire(&case["name"]), "named": true, "request": request.to_string()}));
        }
    }
    let all: Vec<J> = fixtures()
        .lines()
        .filter_map(|l| {
            let mut q: J = serde_json::from_str(l).expect("a question is JSON");
            let mut request: J = serde_json::from_str(q["request"].as_str().expect("a request")).expect("a request is JSON");
            request.as_object_mut().expect("an object").remove("now");
            let text = request.to_string();
            let answered = request["format"].is_string() && serde_json::from_str::<J>(&evaluate_predicate_json(&text)).expect("an answer is JSON")["result"].is_boolean();
            q["request"] = json!(text);
            (answered && q["listed"].is_null()).then_some(q)
        })
        .collect();
    for i in 0..TIMED {
        out += &format!("{}\n", all[i * all.len() / TIMED]);
    }
    out
}

/// Kind is what an expression is mostly made to be, so that the two sides of a comparison often fit together.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Any,
    Text,
    Number,
    Truth,
    List,
}

/// Gen makes predicates from a stream of numbers (splitmix64). It leaves out what is known to differ (eval.yml): [l], the exponents of ** that aren't numbers, casts of text that isn't a number and of sets, arithmetic with numbers past the signed 64 bits, and @sum.self and the like of an empty collection.
pub struct Gen {
    state: u64,
    /// nodes left before only the shortest are chosen
    budget: i32,
    /// the variables of the SUBQUERYs around
    pub bound: Vec<&'static str>,
    /// whether half of the lists are sets
    sets: bool,
    /// whether to assign variables, which only a format can do: a view has just the text of it
    pub assigns: bool,
    /// whether there are null arguments, which are a nil in a view
    nulls: bool,
}

impl Gen {
    /// new makes the question of a number, of about that many nodes.
    pub fn new(seed: u64, number: usize, budget: i32) -> Gen {
        Gen {
            state: seed.wrapping_mul(1 << 32).wrapping_add(number as u64).wrapping_mul(0x2545_f491_4f6c_dd1d),
            budget,
            bound: Vec::new(),
            sets: false,
            assigns: false,
            nulls: false,
        }
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }

    pub fn one(&mut self, of: &[&'static str]) -> &'static str {
        of[self.below(of.len())]
    }

    // rarely is true one time in n.
    pub fn rarely(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    // arguments are the key paths for the %K that are in a format, and for the %@ sets or nulls.
    fn arguments(&mut self, format: &str) -> Vec<J> {
        let paths = ["keys", "nested.keys", "inner.keys", "a.b", "text"];
        let sets = [json!([1, 2, {"real": "2.5"}]), json!(["a", "abc"]), json!([5]), json!([]), json!([null, 1, "a"]), json!([1, true])];
        let mut at = format.match_indices('%').filter_map(|(i, _)| format[i + 1..].chars().next());
        std::iter::from_fn(|| at.next())
            .filter_map(|kind| match kind {
                'K' => Some(json!({"keypath": paths[self.below(5)]})),
                '@' if !self.nulls || self.sets && !self.rarely(6) => Some(json!({"value": sorted(&json!({"set": sets[self.below(6)]}))})),
                '@' => Some(json!({ "value": null })),
                _ => None,
            })
            .collect()
    }

    // colliding is a value of a few numbers, of which many are one item of a set, in lists, dictionaries and, unless there are to be none, sets of up to so many levels.
    fn colliding(&mut self, numbers: &[J], levels: usize, sets: bool) -> J {
        let kind = if levels == 0 { 0 } else { self.below(8) };
        if kind < 3 {
            return numbers[self.below(numbers.len())].clone();
        }
        let items: Vec<J> = (0..1 + self.below(4)).map(|_| self.colliding(numbers, levels - 1, sets)).collect();
        match kind {
            3 => json!(items),
            4 => json!({"dictionary": J::Object(["k", "l", "m", "n"].into_iter().zip(items).map(|(k, v)| (k.to_string(), v)).collect())}),
            _ if !sets => json!(items),
            _ => json!({ "set": items }),
        }
    }

    /*
    nested is a predicate about two sets of such values, and the two as its arguments. The second one is often the first one in another order, with an item more or less.

    The items are in the order they were made in, and the library hasn't been asked to write them, so that NSPredicate gets the ones that it would leave out.
    */
    fn nested(&mut self) -> (String, Vec<J>) {
        let real = |text: &str| json!({ "real": text });
        let numbers = [
            vec![json!(1), real("1"), json!(true), json!(0), real("0"), real("-0"), json!(false), real("NaN")],
            [0, 1, 2].map(|i| json!((1_i64 << 62) + i)).into(),
            [0, 1, 2].map(|i| json!((1_i64 << 53) + i)).into(),
            vec![json!(1_700_000_000_000_000_000_i64), real("1700000000000000000"), json!(1), json!(2)],
            vec![json!(1_i64 << 53), json!((1_i64 << 53) + 1), real("9007199254740992")],
        ];
        let pool = self.below(5);
        let numbers = &numbers[pool];
        // A real which is one item with two integers that aren't one is only in lists here. Where it is in sets, and where two sets with it are compared, the answer on a Mac depends on their order, and docs/limits.md says that it can be another one.
        let ordered = pool == 4;
        let levels = if ordered { 1 } else { 1 + self.below(3) };
        let mut items: Vec<J> = (0..1 + self.below(6)).map(|_| self.colliding(numbers, levels, !ordered)).collect();
        let first = json!({ "set": items });
        let second = match self.below(5) {
            0 => json!({"set": (0..1 + self.below(4)).map(|_| self.colliding(numbers, levels, !ordered)).collect::<Vec<_>>()}),
            1 => items[self.below(items.len())].clone(),
            other => {
                items.reverse();
                let by = self.below(items.len());
                items.rotate_left(by);
                match other {
                    2 => _ = items.pop(),
                    3 => items.push(self.colliding(numbers, levels, !ordered)),
                    _ => items.push(items[0].clone()),
                }
                json!({ "set": items })
            }
        };
        let count = self.below(5);
        let format = match if ordered { 2 + self.below(4) } else { self.below(6) } {
            0 | 1 => "%@ == %@".to_string(),
            2 => "%@ IN %@".to_string(),
            3 => format!("count:(%@) == {count} OR count:(%@) == {}", count + 1),
            4 => "ANY %@ == %@".to_string(),
            _ => format!("SUBQUERY(%@, $x, $x IN %@).@count == {count}"),
        };
        // what is looked for comes first
        let sides = if format.contains("IN %@") && !format.contains("$x") {
            vec![second, first]
        } else {
            vec![first, second]
        };
        (format, sides.into_iter().map(|v| json!({ "value": v })).collect())
    }

    pub fn short(&mut self) -> bool {
        self.budget -= 1;
        self.budget < 0
    }

    fn predicate(&mut self) -> String {
        if self.short() {
            return self.comparison();
        }
        match self.below(20) {
            0..=2 => format!("{} {} {}", self.clause(), self.one(&["AND", "and", "&&"]), self.clause()),
            3..=5 => format!("{} {} {}", self.clause(), self.one(&["OR", "or", "||"]), self.clause()),
            6 => format!("NOT {}", self.clause()),
            7 => format!("!({})", self.predicate()),
            8 => self.one(&["TRUEPREDICATE", "FALSEPREDICATE", "truepredicate"]).to_string(),
            _ => self.comparison(),
        }
    }

    fn clause(&mut self) -> String {
        match self.below(3) {
            0 => self.predicate(),
            _ => format!("({})", self.predicate()),
        }
    }

    fn options(&mut self) -> &'static str {
        match self.below(3) {
            0 => self.one(&["[c]", "[d]", "[cd]", "[dc]", "[n]", "[CD]"]),
            _ => "",
        }
    }

    // records compares two of the dictionaries that have as many keys, but not the same ones, or that differ in a null.
    fn records(&mut self) -> String {
        let one = |g: &mut Gen| format!("{}[{}]", g.one(&["records", "$records"]), g.below(6));
        let (a, b, c) = (one(self), one(self), one(self));
        let all = self.one(&["records", "$records"]);
        match self.below(6) {
            0 | 1 => format!("{a} {} {b}", self.one(&["==", "!="])),
            2 => format!("{a} IN {{{b}, {c}}}"),
            3 => format!("{{{a}, 1}} == {{{b}, 1}}"),
            4 => format!("{} {all} {} {a}", self.one(&["ANY", "ALL", "NONE"]), self.one(&["==", "!="])),
            _ => format!("SUBQUERY({all}, $r, $r == {a}).@count {} {}", self.one(&["==", ">"]), self.below(4)),
        }
    }

    fn comparison(&mut self) -> String {
        if self.rarely(16) {
            return self.records();
        }
        if self.rarely(24) {
            return format!("{} {} {}", self.expression(Kind::Text), self.one(&["UTI-EQUALS", "uti-equals"]), self.expression(Kind::Text));
        }
        let some = self.rarely(6);
        let kind = [Kind::Text, Kind::Text, Kind::Number, Kind::Number, Kind::Truth, Kind::Any, Kind::List][self.below(7)];
        let left = if some { Kind::List } else { kind };
        let any = if some { self.one(&["ANY ", "ALL ", "NONE ", "SOME ", "any "]) } else { "" };
        let options = self.options();
        match self.below(12) {
            0..=2 => {
                let op = self.one(&["BEGINSWITH", "ENDSWITH", "CONTAINS", "LIKE", "contains"]);
                let left = if some { Kind::List } else { Kind::Text };
                format!("{any}{} {op}{options} {}", self.expression(left), self.expression(Kind::Text))
            }
            3 => {
                let pattern = self.one(&["'a.*'", "'[a-z]+'", "'^b'", "'.*e'", "'(a|b)*'", "'\\\\d+'", "''"]);
                format!("{any}{} MATCHES{options} {pattern}", self.expression(Kind::Text))
            }
            4 => format!("{any}{} IN{options} {}", self.expression(kind), self.expression(Kind::List)),
            5 => format!("{any}{} BETWEEN {{{}, {}}}", self.expression(kind), self.expression(kind), self.expression(kind)),
            6 => format!("{} CONTAINS{options} {}", self.expression(Kind::List), self.expression(kind)),
            7 if self.short() => {
                let op = self.one(&["==", "<", "IN", "LIKE[c]", "BETWEEN", "==[c]", "+"]);
                format!("{any}ANYKEY {op} {}", self.expression(kind))
            }
            _ => {
                let op = self.one(&["==", "=", "!=", "<>", "<", "<=", "=<", ">", ">=", "=>"]);
                format!("{any}{} {op}{options} {}", self.expression(left), self.expression(kind))
            }
        }
    }

    fn expression(&mut self, kind: Kind) -> String {
        if self.short() {
            return self.leaf(kind);
        }
        match self.below(29) {
            0..=2 if kind == Kind::Number || kind == Kind::Any => {
                let op = self.one(&["+", "-", "*", "/", "**"]);
                let right = if op == "**" {
                    self.one(&["2", "3", "0", "-1", "0.5", "whole", "$real"]).to_string()
                } else {
                    self.expression(Kind::Number)
                };
                format!("{} {op} {right}", self.expression(Kind::Number))
            }
            24 | 25 if kind == Kind::Number || kind == Kind::Any => {
                let number = self.expression(Kind::Number);
                match self.below(6) {
                    0 => format!("~{number}"),
                    1 | 2 => format!("{number}{}{}", self.one(&[" << ", ">>", " >>", "<<"]), self.leaf(Kind::Number)),
                    _ => format!("{number}{}{}", self.one(&[" & ", " | ", " ^ ", "&", "|", "^"]), self.expression(Kind::Number)),
                }
            }
            3 => format!("({})", self.expression(kind)),
            4 => format!("-{}", self.leaf(Kind::Number)),
            5 | 6 => self.function(kind),
            7 => {
                let name = self.one(&["x", "y"]);
                let list = self.leaf(Kind::List);
                self.bound.push(name);
                let predicate = self.predicate();
                self.bound.pop();
                format!("SUBQUERY({list}, ${name}, {predicate}){}", if kind == Kind::Number { ".@count" } else { "" })
            }
            8 => {
                let list = self.leaf(Kind::List);
                // a dictionary has no first and last item here
                let of: &[&str] = if list.contains("pairs") {
                    &["0", "'b'", "SIZE"]
                } else {
                    &["0", "1", "FIRST", "LAST", "SIZE", "7"]
                };
                format!("{list}[{}]", self.one(of))
            }
            22 | 23 => {
                let list = self.leaf(Kind::List);
                let kind = if list.contains("pairs") { Kind::Text } else { Kind::Number };
                format!("{list}[{}]", self.expression(kind))
            }
            9 => self.aggregate(),
            10 | 11 => self.property(kind),
            12 | 13 => self.subscript(),
            14 => match self.below(2) {
                0 => self.dotted(),
                _ => self.read(kind),
            },
            15 | 16 if kind != Kind::Text => self.union(),
            17..=19 if self.sets && kind != Kind::Text => self.union(),
            26 if self.assigns => format!("(${} := {})", self.one(&["set", "new", "x"]), self.expression(kind)),
            27 => self.called(kind),
            20 | 21 => format!("TERNARY({}, {}, {})", self.predicate(), self.expression(kind), self.expression(kind)),
            _ => self.leaf(kind),
        }
    }

    // called is what calls a method, gives a text or an item of a collection, or is random where that makes no difference. A dictionary has one key where it matters in which order they are.
    fn called(&mut self, kind: Kind) -> String {
        // with sets, the lists are sets of several items, whose text is an error here
        let lists: &[&'static str] = if self.sets {
            &["{}", "{1, {'a \"b\"', nil}}", "rows[0].l", "rows[1].d", "none", "keys", "$bytes"]
        } else {
            &[
                "numbers",
                "$texts",
                "nulls",
                "pairs",
                "nested",
                "keys",
                "items",
                "{}",
                "{1, {'a \"b\"', nil}}",
                "$bytes",
                "when",
                "{when, $bytes}",
                "records",
            ]
        };
        // what has a first item, or keys that are in the same order on a Mac
        let items: &[&'static str] = if self.sets {
            &["{}", "{2, 'a'}", "rows[0].l", "rows[0].d", "one", "$bytes", "missing"]
        } else {
            &["numbers", "texts", "nulls", "{}", "rows[0].d", "$bytes", "missing", "nil", "when"]
        };
        match self.below(9) {
            // an expression can be a set too, so only the ones above are asked for their description
            0 | 1 => {
                let (target, method) = match self.below(4) {
                    0 => (
                        self.expression(Kind::Text),
                        self.one(&[
                            "uppercaseString",
                            "lowercaseString",
                            "capitalizedString",
                            "lastPathComponent",
                            "pathExtension",
                            "pathComponents",
                            "self",
                        ]),
                    ),
                    1 => (
                        self.expression(Kind::Text),
                        self.one(&["stringByDeletingLastPathComponent", "stringByDeletingPathExtension", "stringByRemovingPercentEncoding", "stringValue"]),
                    ),
                    2 => (self.expression(Kind::Number), self.one(&["stringValue", "self", "uppercaseString"])),
                    _ => (
                        self.one(items).to_string(),
                        // with sets, some of them have one in them
                        self.one(&[
                            "firstObject",
                            "lastObject",
                            "anyObject",
                            "allObjects",
                            "allKeys",
                            "allValues",
                            "base64Encoding",
                            if self.sets { "self" } else { "description" },
                            "self",
                        ]),
                    ),
                };
                format!("FUNCTION({target}, '{method}')")
            }
            2 => format!("{}({})", self.one(&["canonical:", "canonical", "canonical :"]), self.expression(Kind::Text)),
            3 => {
                let of = self.one(lists);
                format!("CAST({of}, 'NSString')")
            }
            4 => {
                let date = match self.below(3) {
                    0 => self.one(&["when", "$when", "now()"]).to_string(),
                    _ => format!("CAST({}, 'NSDate')", self.one(&["0", "-1", "1e9", "-4e10", "whole", "-62167219200", "whole ** 20"])),
                };
                format!("CAST({date}, 'NSDecimalNumber')")
            }
            5 => format!(
                "({}).{} {} {}",
                self.leaf(Kind::Number),
                self.one(&["charValue", "boolValue", "shortValue"]),
                self.one(&["+", "*", "&"]),
                self.leaf(Kind::Number)
            ),
            6 => {
                let of = self.one(&["rows[0].d", "rows[1].d", "{}", "rows[0].l", "rows[1].l", "missing"]);
                format!("{of}{}", self.one(&["[FIRST]", "[LAST]", ".@allKeys", ".@allValues", ".@allObjects", ".@anyObject", ".@description"]))
            }
            7 => self
                .one(&["randomn:(1)", "randomn:(whole / 3)", "floor:(random())", "(random() * 0)", "count:({random(), random()})"])
                .to_string(),
            _ => {
                let of = self.expression(if kind == Kind::Text { Kind::Text } else { Kind::Number });
                match kind {
                    Kind::Text => format!("{}({of})", self.one(&["uppercase :", "#lowercase:", "lowercase: "])),
                    _ => format!("{}({of}, {})", self.one(&["add : to :", "from :subtract: ", "#multiply:by:"]), self.leaf(Kind::Number)),
                }
            }
        }
    }

    // aggregate is a collection operator that adds or orders the values of a key, and often the text of what it gives, which has all digits of an NSDecimalNumber.
    fn aggregate(&mut self) -> String {
        let operator = self.one(&["@count", "@sum", "@sum", "@avg", "@avg", "@max", "@min", "@unionOfObjects"]);
        let of = if self.rarely(3) {
            let of = self.one(&["rows", "$rows", "crowd", "records", "items", "pairs"]);
            format!("{of}.{operator}.{}", self.one(&["n", "n", "k", "missing", "of.n", "l.@count"]))
        } else {
            let of = match self.below(4) {
                0 => format!("{{{}, {}}}", self.leaf(Kind::Number), self.leaf(Kind::Number)),
                2 => format!("{{'{}', {}}}", self.number_text(), self.leaf(Kind::Number)),
                1 => format!("{{{}, {}, {}}}", self.leaf(Kind::Number), self.leaf(Kind::Number), self.leaf(Kind::Any)),
                _ => self
                    .one(&[
                        "{1, 2, 3}",
                        "{'a', 'b'}",
                        "{1, 'a', nil}",
                        "numbers",
                        "texts",
                        "$numbers",
                        "$texts",
                        "{0.1, 0.2}",
                        "{'1.5', 2}",
                        "{nil}",
                        "nulls",
                        "nothing",
                        "text",
                        "rows.n",
                    ])
                    .to_string(),
            };
            format!("{of}.{operator}.{}", self.one(&["self", "#self", "#self"]))
        };
        if self.rarely(4) {
            let sum = format!("{{'{}'}}.@sum.#self", self.number_text());
            return format!("{}({{{of}, {sum}, {}}})", self.one(&["max:", "min:"]), self.leaf(Kind::Number));
        }
        if self.rarely(6) {
            // from a list, since a constant is only a double once an expression was taken apart
            return format!("CAST({{'{}'}}[0], '{}')", self.number_text(), self.one(&["NSDecimalNumber", "NSNumber"]));
        }
        // the text of a list can have a set in it, which is an error here
        if operator == "@unionOfObjects" || self.rarely(2) {
            return of;
        }
        format!("CAST({of}, 'NSString')")
    }

    // number_text is text that starts more or less as a number, which NSDecimalNumber reads in its own way: often without digits, or with an exponent that is too large for it.
    fn number_text(&mut self) -> String {
        let sign = self.one(&["", "", "-", "+", " "]);
        let digits = self.one(&["", "", "0", "5", "300", "007", "12345678901234567890123456789012345678901"]);
        let fraction = self.one(&["", "", ".", ".0", ".25"]);
        let exponent = self.one(&["", "e", "E", "e+", "e-", "e5", "e100", "E127", "e128", "e-128", "e-129", "E4851", "e99999999999999999999"]);
        format!("{sign}{digits}{fraction}{exponent}{}", self.one(&["", "", "", " ", "x", "e", ".", "-"]))
    }

    // union is a set expression, or an operator that joins the values of a key. What a distinct one makes of a list is in no order on a Mac, so it is only looked into or counted.
    fn union(&mut self) -> String {
        if self.rarely(2) {
            let mut all = self.side();
            for _ in 0..1 + self.below(3) / 2 {
                all += &format!(" {} {}", self.one(&["UNION", "INTERSECT", "MINUS", "union"]), self.side());
            }
            return match self.below(6) {
                0 => all,
                1 => format!("({all}).@count"),
                2 => format!("({all})[{}]", self.one(&["1", "'a'", "SIZE", "whole"])),
                _ => format!("({all})"),
            };
        }
        let of = self.one(&[
            "rows", "rows", "$rows", "crowd", "crowd", "$crowd", "records", "items", "numbers", "nulls", "{}", "pairs", "nothing", "text",
        ]);
        let operator = self.one(&["@unionOfObjects", "@unionOfArrays", "@unionOfSets"]);
        // most of the values are what the operator takes
        let keys: &[&str] = match operator {
            _ if self.rarely(8) => &["n", "l", "s", "d", "self", "missing", "k.z"],
            "@unionOfObjects" => &["n", "n", "l", "s", "k", "of.n", "a.b", "o", "self", "missing", "l.@count", "of"],
            "@unionOfArrays" => &["l", "l", "of.l", "s", "ll", "d"],
            _ => &["s", "s", "of.s", "l", "d"],
        };
        let key = self.one(keys);
        if of != "crowd" && of != "$crowd" && self.rarely(2) {
            return format!("{of}.{operator}.{key}");
        }
        let path = format!("{of}.{}.{key}", operator.replace("@union", "@distinctUnion"));
        match self.below(4) {
            0 => format!("count:({path})"),
            1 => format!("({path} {} {})", self.one(&["UNION", "MINUS", "INTERSECT"]), self.side()),
            2 => format!("({} {} {path})", self.side(), self.one(&["UNION", "MINUS", "INTERSECT"])),
            _ => format!("SUBQUERY({path}, $u, $u == {}).@count", self.leaf(Kind::Any)),
        }
    }

    // side is what a set expression has on one side, which most often is a set or a list.
    fn side(&mut self) -> String {
        match self.below(12) {
            0 => self.leaf(Kind::Any),
            1 => self.one(&["pairs", "$pairs", "nothing", "$missing", "nil", "nested.inner"]).to_string(),
            2 => self
                .one(&["rows.n", "crowd.n", "rows.s", "crowd.l", "rows.@unionOfArrays.l", "crowd.@distinctUnionOfSets.s"])
                .to_string(),
            3 if !self.short() => format!("({} {} {})", self.side(), self.one(&["UNION", "INTERSECT", "MINUS"]), self.side()),
            _ => self.leaf(Kind::List),
        }
    }

    // subscript is a subscript of a key path. Right after a key it is of that key alone: keys[0] is read from the object, and is itself a key path.
    fn subscript(&mut self) -> String {
        let of = self.one(&["nested", "nested.inner", "$nested", "SELF", "SELF.nested", "missing", "text", "nested.'inner'"]);
        let key = self.one(&["keys", "keys", "texts", "nothing", "%K", "'keys'"]);
        let (first, second) = (self.below(5), self.one(&["", "", "[0]", "[1]", ".text", ".@count"]));
        match self.below(4) {
            0 => format!("({of}.{key})[{first}]{second}"),
            1 => format!("({of}.{key}[{first}]){second}"),
            2 => format!("%K[{first}]{second}"),
            _ => format!("{of}.{key}[{first}]{second}"),
        }
    }

    // dotted is a key path through dictionaries that have keys with a dot in them.
    fn dotted(&mut self) -> String {
        let of = self.one(&["", "", "nested.", "$nested.", "SELF.", "(nested).", "items.", "items.@max.", "items.@sum.", "nested.inner.", "a.b."]);
        let path = self.one(&["a.b", "a.b.c", "a.c", "b.@count", "b.length", "c.d.e", "a.missing", "%K", "a.'b'", "b.self"]);
        let after = self.one(&["", "", "", ".length", ".@count", "[0]"]);
        if self.rarely(3) {
            return format!("({of}{path}){after}");
        }
        format!("{of}{path}{after}")
    }

    // read is an expression after a dot, whose value is the keys to read from what is before it, or a subscript by its own name.
    fn read(&mut self, kind: Kind) -> String {
        let of = self.one(&[
            "nested",
            "nested",
            "$nested",
            "SELF",
            "(nested)",
            "nested.inner",
            "items",
            "rows",
            "missing",
            "nil",
            "text",
            "$text",
            "1",
            "2.5",
            "{1, 2}",
            "a.b",
            "(1 + 1)",
        ]);
        // a word, a dictionary's name or a number is seldom a key, so most of these are
        let keys = self.one(&[
            "'text'",
            "'whole'",
            "'inner'",
            "'keys'",
            "'inner.text'",
            "'a.b'",
            "keys[0]",
            "keys[1]",
            "(keys)[0]",
            "nested.keys[0]",
            "$text",
            "text",
            "'@count'",
            "'n'",
        ]);
        let path = match self.below(16) {
            0..=2 => format!("({keys})"),
            3 => self.one(&["$text", "$whole", "$nested", "$missing", "$nothing", "$text[0]", "$nested['text']"]).to_string(),
            4 => format!("lowercase({keys})"),
            5 => format!("{}({keys})", self.one(&["noindex", "noindex:", "uppercase"])),
            6 => format!("CAST({keys}, 'NSString')"),
            7 => format!("TERNARY({}, {keys}, 'whole')", self.one(&["whole > 1", "text == nil", "TRUEPREDICATE"])),
            8 => format!("{{{keys}, 'whole'}}[{}]", self.below(3)),
            9 => self.one(&["-1", "-whole", "~1", "~whole[0]", " 5", ".5", "--1", "-nested.whole", "5", "- 1"]).to_string(),
            10 => format!(
                "objectFrom:withIndex:({}, {})",
                self.one(&["keys", "texts", "nested", "nested.keys"]),
                // a dictionary with several keys has no first one that is the same on a Mac
                self.one(&["0", "1", "SIZE", "'text'", "keys[0]"])
            ),
            11 => format!(
                "({})",
                self.one(&[
                    "text",
                    "nested.text",
                    "$nested.text",
                    "SELF.text",
                    "SELF",
                    "size",
                    "nil",
                    "YES",
                    "nested.inner.text",
                    "#size",
                    "@count",
                    "missing.@count",
                    "keys[0].text",
                    "'a'.length"
                ])
            ),
            12 => format!("({})", self.expression(Kind::Text)),
            13 => format!("({})", self.expression(kind)),
            14 => format!("SUBQUERY(keys, $k, $k != nil)[{}]", self.below(3)),
            _ => format!("({keys}).({})", self.one(&["'length'", "'text'", "length", "$text"])),
        };
        let after = self.one(&["", "", "", "", ".length", ".@count", "[0]", ".text", "['text']", ".$text", " + 1"]);
        match self.below(6) {
            0 => format!("({of}.{path}){after}"),
            1 => format!("-{of}.{path}"),
            2 => format!("objectFrom:withIndex:({of}.{path}, {})", self.one(&["0", "'text'", "SIZE", "keys[0]", "nil", "-1"])),
            3 if self.rarely(2) => format!("{of}. {path}{after}"),
            _ => format!("{of}.{path}{after}"),
        }
    }

    // property is a value's own property, such as the length of a string, sometimes one it doesn't have.
    fn property(&mut self, kind: Kind) -> String {
        let of_text = [
            "length",
            "intValue",
            "integerValue",
            "longLongValue",
            "floatValue",
            "doubleValue",
            "boolValue",
            "uppercaseString",
            "lowercaseString",
            "capitalizedString",
            "description",
            "lastPathComponent",
            "pathExtension",
            "stringByDeletingLastPathComponent",
            "stringByDeletingPathExtension",
            "pathComponents",
            "isAbsolutePath",
            "absolutePath",
            "stringByRemovingPercentEncoding",
        ];
        let of_number = [
            "charValue",
            "unsignedCharValue",
            "shortValue",
            "unsignedShortValue",
            "intValue",
            "unsignedIntValue",
            "longValue",
            "unsignedLongValue",
            "longLongValue",
            "unsignedLongLongValue",
            "integerValue",
            "unsignedIntegerValue",
            "floatValue",
            "doubleValue",
            "boolValue",
            "stringValue",
            "description",
        ];
        // the first or last item of a list, which is one of its methods too
        if self.rarely(12) {
            let list = self.one(&["texts", "numbers", "rows", "rows.n", "crowd", "nulls", "{}", "nested", "text", "missing", "$texts", "{1, 'a/b'}"]);
            let after = if self.rarely(6) { ".length" } else { "" };
            return format!("{list}.{}{after}", self.one(&["@firstObject", "@lastObject"]));
        }
        // text that is a path, more or less
        if self.rarely(5) {
            let path: String = (0..1 + self.below(6)).map(|_| self.one(&["/", "/", "a", "b", ".", "tar", " ", "~", "%41", "%"])).collect();
            let name = of_text[11 + self.below(8)];
            return format!("'{path}'.{name}{}", self.one(&["", "", "", ".length", ".pathExtension", ".@count"]));
        }
        let (base, name) = match self.below(8) {
            0 => ("when".to_string(), self.one(&["timeIntervalSinceReferenceDate", "timeIntervalSince1970", "description"])),
            1 => ("$bytes".to_string(), self.one(&["length", "description", "base64Encoding"])),
            2..=4 => (self.leaf(Kind::Number), self.one(&of_number)),
            5 => (self.leaf(kind), self.one(&["length", "description", "intValue", "nonsense"])),
            _ => (self.leaf(Kind::Text), self.one(&of_text)),
        };
        // of a negative number these are past the signed range
        let name = match name {
            "unsignedLongValue" | "unsignedLongLongValue" | "unsignedIntegerValue" if base.starts_with('-') => "unsignedIntValue",
            _ => name,
        };
        let then = if self.rarely(4) {
            self.one(&[".description", ".length", ".intValue", ".@count", ".stringValue"])
        } else {
            ""
        };
        format!("{base}.{name}{then}")
    }

    fn function(&mut self, kind: Kind) -> String {
        match (kind, self.below(4)) {
            (Kind::Text, 0) => format!(
                "CAST({}, 'NSString')",
                self.one(&["1", "-2.5", "0.1", "1e3", "whole", "$real", "whole / 2", "truth", "$text", "$missing"])
            ),
            (Kind::Text, _) => format!("{}({})", self.one(&["uppercase:", "lowercase:"]), self.expression(Kind::Text)),
            (Kind::Number, 0) => {
                let name = self.one(&["add:to:", "from:subtract:", "multiply:by:", "divide:by:", "modulus:by:"]);
                format!("{name}({}, {})", self.expression(Kind::Number), self.expression(Kind::Number))
            }
            (Kind::Number, 1) => format!(
                "CAST({}, 'NSNumber')",
                self.one(&["'10'", "'-2.5'", "text", "$text", "whole", "$missing", "uppercase:('a')", "texts[0]"])
            ),
            (Kind::Number, 2) => format!("{}({})", self.one(&["abs:", "ceiling:", "floor:", "trunc:", "sqrt:"]), self.expression(Kind::Number)),
            _ => format!("{}({})", self.one(&["sum:", "count:", "min:", "max:", "average:", "median:"]), self.expression(Kind::List)),
        }
    }

    fn leaf(&mut self, kind: Kind) -> String {
        if self.assigns && self.rarely(20) {
            return self.one(&["$set", "$new"]).to_string();
        }
        if !self.bound.is_empty() && self.rarely(3) {
            return format!("${}", self.bound[self.bound.len() - 1]);
        }
        let kind = if kind == Kind::Any || self.rarely(12) {
            [Kind::Text, Kind::Number, Kind::Truth, Kind::List][self.below(4)]
        } else {
            kind
        };
        if self.nulls && !self.sets && self.rarely(30) {
            return "%@".to_string();
        }
        match kind {
            Kind::Text => self.one(&["'abc'", "'ABC'", "\"b\"", "''", "'Höhe'", "'é'", "'10'", "'a*'", "'?b*'", "text", "$text", "nested.text", "$missing"]),
            Kind::Number => self.one(&[
                "0",
                "1",
                "2",
                "3",
                "10",
                "-1",
                "1.5",
                "0.1",
                "1e3",
                "0x1F",
                "whole",
                "real",
                "$whole",
                "$real",
                "nested.whole",
                "9223372036854775807",
            ]),
            Kind::Truth => self.one(&["YES", "NO", "TRUE", "false", "truth", "$truth", "nil", "NULL", "nothing"]),
            _ if self.sets && self.rarely(2) => self.one(&[
                "%@",
                "%@",
                "one",
                "$one",
                "none",
                "same",
                "$same",
                "sets",
                "$sets",
                "maps",
                "maps.k",
                "maps.m",
                "maps.t",
                "$maps.k",
                "maps.k.@count",
                "holder.set",
                "in",
                "SELF.numbers",
                "sets.@count",
            ]),
            _ => self.one(&[
                "{1, 2, 3}",
                "{'a', 'b'}",
                "{}",
                "{1, 'a', nil}",
                "numbers",
                "texts",
                "$numbers",
                "$texts",
                "{0.5, 2}",
                "nulls",
                "$nulls",
                "pairs",
                "$pairs",
            ]),
        }
        .to_string()
    }
}

/// values is the object that random questions are about, and the variables they have.
pub fn values() -> (J, J) {
    let mut values = json!({
        "text": "abc", "whole": 3, "real": {"real": "2.5"}, "truth": true, "numbers": [1, 2, {"real": "2.5"}, 3], "texts": ["a", "B", "\u{e9}", "abc"],
        "when": {"date": "2026-12-20T01:02:03.5Z"}, "bytes": {"data": "YWJj"},
        "nulls": [1, null, "abc"], "pairs": {"dictionary": {"b": 1, "c": null, "d": "abc"}},
        "records": [
            {"dictionary": {"k": 1, "z": null}}, {"dictionary": {"k": 1, "y": 2}}, {"dictionary": {"k": 1, "y": null}},
            {"dictionary": {"k": true, "z": null}}, {"dictionary": {"k": null, "z": 1}}, {"dictionary": {"k": {"dictionary": {"z": null}}, "y": null}},
        ],
    });
    // rows are for the operators that join: a number, a list, a set and an object for each, and one row that has some of them missing
    let rows = json!([
        {"dictionary": {"n": 1, "l": [1, 2], "ll": [[1], [2, 1]], "s": {"set": [1, 2]}, "d": {"dictionary": {"k": 1}}, "of": {"dictionary": {"n": 3, "l": ["a"], "s": {"set": [1, "a"]}}}, "o": 1}},
        {"dictionary": {"n": {"real": "2.5"}, "l": [2, "a", 2], "ll": [], "s": {"set": [2, "a"]}, "d": {"dictionary": {"o": "a"}}, "of": {"dictionary": {"n": 1, "l": [], "s": {"set": []}}}, "o": null}},
        {"dictionary": {"n": 1, "l": [], "ll": [[1]], "s": {"set": []}, "of": {"dictionary": {"n": "a", "l": [1, 1], "s": {"set": [1]}}}}},
    ]);
    values["crowd"] = json!({ "set": rows });
    values["rows"] = rows;
    let mut object = values.clone();
    // the keys with a dot are for dotted, and the texts of keys are key paths for subscript
    let inner = json!({"dictionary": {"keys": ["nested", "text", 1, null], "text": "abc", "a.b": 2, "a": {"dictionary": {"b": 5, "c": "x"}}}});
    let nested = json!({"dictionary": {"text": "H\u{f6}he", "whole": 10, "keys": ["whole", 7, "text"], "inner": inner, "a.b": "dotted", "b.@count": 4, "c.d": {"dictionary": {"e": 1}}, "c": {"dictionary": {"d.e": 2}}}});
    object["nested"] = nested.clone();
    object["keys"] = json!(["whole", "inner.text", "text", "a.b", 1]);
    object["a.b"] = json!({"dictionary": {"a.b": 6, "c": 7}});
    object["a"] = json!({"dictionary": {"b": {"dictionary": {"c": 8}}, "b.c": 9}});
    object["b.length"] = json!(10);
    object["b"] = json!("four");
    object["c.d.e"] = J::Null;
    object["items"] = json!([{"dictionary": {"a.b": 1, "a": {"dictionary": {"b": 2, "c": 3}}}}, {"dictionary": {"a.b": 4, "a": {"dictionary": {"b": 1, "c": 3}}}}]);
    let mut variables = values;
    variables["nested"] = nested;
    variables["missing"] = J::Null;
    (object, variables)
}

/// random is n questions of the grammar, on one object and with the same values as variables.
pub fn random(n: usize, seed: u64) -> String {
    let (object, variables) = values();
    let (live, mut out) = (Live::read(), String::new());
    for i in 0..n {
        let mut g = Gen::new(seed, i, 3 + (i % 12) as i32);
        (g.assigns, g.nulls) = (true, true);
        let format = g.predicate();
        let request = json!({"arguments": g.arguments(&format), "format": format, "object": {"dictionary": object}, "variables": variables, "now": NOW});
        out += &live.line(&format!("random:{seed}:{i}"), &request, None).expect("a request that can be read");
    }
    out
}

/// sorted is a value with the items of its sets in the order that the library gives them.
fn sorted(value: &J) -> J {
    moof::foundation::Value::from_wire(value).expect("a value").to_wire()
}

/**
sets is n questions of the grammar with sets in place of the lists of random, in the object, the variables and the arguments. Three of four are predicates, each evaluated on that object, on a large one and on the first again, and the others are expressions. One of five questions is about two sets of values that collide instead (nested).
*/
pub fn sets(n: usize, seed: u64) -> String {
    let (mut object, mut variables) = values();
    for of in [&mut object, &mut variables] {
        for name in ["numbers", "texts", "nulls"] {
            of[name] = json!({"set": of[name]});
        }
        of["one"] = json!({"set": [5]});
        of["none"] = json!({"set": []});
        of["same"] = json!({"set": [1, {"real": "1"}, true, 0, {"real": "-0"}, false]});
        of["sets"] = json!({"set": [{"set": [1, 2]}, {"set": [{"real": "3"}]}, [1, 2], [3, null], {"dictionary": {"b": 1}}, {"dictionary": {"b": null}}, {"dictionary": {"c": null}}]});
        of["maps"] = json!({"set": [
            {"dictionary": {"k": 1, "m": 2, "t": "a"}}, {"dictionary": {"k": 1, "m": 2, "t": "b"}}, {"dictionary": {"k": 3}}, {"dictionary": {"k": null, "t": "abc"}},
        ]});
        of["holder"] = json!({"dictionary": {"set": {"set": ["a", "abc"]}}});
    }
    let mut large = object.clone();
    large["numbers"] = json!({"set": (0..300).map(|i| if i % 3 == 0 { json!({"real": format!("{}.5", i)}) } else { json!(i) }).collect::<Vec<_>>()});
    large["texts"] = json!({"set": (0..300).map(|i| json!(format!("a{i}"))).collect::<Vec<_>>()});
    large["one"] = json!({"set": (0..100).map(|i| json!({"date": format!("2026-12-20T01:02:{:02}.{:03}Z", i % 60, i)})).collect::<Vec<_>>()});
    large["maps"] = json!({"set": (0..200).map(|i| json!({"dictionary": {"k": i % 7, "m": i, "t": format!("t{}", i % 11)}})).collect::<Vec<_>>()});
    let [object, large, variables] = [object, large, variables].map(|of| sorted(&json!({"dictionary": of})));
    // it is there once, as it is far longer than all else
    let (live, mut out) = (Live::read(), format!("{}\n", json!({"large": large})));
    for i in 0..n {
        let mut g = Gen::new(seed, i, 2 + (i % 10) as i32);
        g.sets = true;
        let id = format!("sets:{seed}:{i}");
        if i % 5 == 4 {
            let (format, arguments) = g.nested();
            let request = json!({"arguments": arguments, "format": format, "object": null, "now": NOW});
            out += &live.line(&id, &request, None).expect("a request that can be read");
            continue;
        }
        let mut request = json!({"object": object, "variables": variables["dictionary"], "now": NOW});
        if i % 4 == 3 {
            let kind = [Kind::Number, Kind::List, Kind::List, Kind::Any][g.below(4)];
            let expression = if g.rarely(2) { g.union() } else { g.expression(kind) };
            request["arguments"] = json!(g.arguments(&expression));
            request["expression"] = json!(expression);
            out += &live.expression(&id, request, None);
        } else {
            g.nulls = true;
            let format = g.predicate();
            request["arguments"] = json!(g.arguments(&format));
            request["format"] = json!(format);
            request["large"] = json!(true);
            out += &live.line(&id, &request, None).expect("a request that can be read");
        }
    }
    out
}

/// expressions is n expressions of the grammar, on the object and variables of random.
pub fn expressions(n: usize, seed: u64) -> String {
    let (object, variables) = values();
    let (live, mut out) = (Live::read(), String::new());
    for i in 0..n {
        let mut g = Gen::new(seed, i, 3 + (i % 12) as i32);
        let kind = [Kind::Number, Kind::Number, Kind::Text, Kind::List, Kind::Truth, Kind::Any][g.below(6)];
        let expression = g.expression(kind);
        let request = json!({"arguments": g.arguments(&expression), "expression": expression, "object": {"dictionary": object}, "variables": variables, "now": NOW});
        out += &live.expression(&format!("expressions:{seed}:{i}"), request, None);
    }
    out
}

/**
folded is a string and one to compare it with, of characters that [c], [d] and compatibility composition change, or that are operators of a pattern. Neither begins with a mark, which NSPredicate compares in its own way.
*/
fn folded(r: &mut grammar::Random) -> (String, String) {
    const LETTERS: [&str; 41] = [
        "a", "b", "A", "1", " ", ".", "+", "(", ")", "[", "|", "$", "\\\\", "\n", "é", "e\u{301}", "ß", "ss", "İ", "ﬁ", "fi", "²", "2", "…", "Ａ", "ａ", "＋", "＊", "？", "（", "．", "ｶ", "カ", "ガ",
        "क", "が", "ก", "한", "😀", "𐐀", "𐐨",
    ];
    const AFTER: [&str; 13] = ["", "", "", "", "", "", "\u{301}", "\u{94d}", "\u{e31}", "\u{93c}\u{301}", "\u{20dd}", "ﾞ", "\u{200d}"];
    let (mut text, mut pattern) = (String::new(), String::new());
    for _ in 0..1 + r.below(4) {
        let letter = r.pick(&LETTERS).to_string() + r.pick(&AFTER);
        text += &letter;
        pattern += match r.below(6) {
            0 => r.pick(&["*", "?", "\\*", "\\?"]),
            1 => r.pick(&LETTERS),
            _ => &letter,
        };
    }
    (text, pattern)
}

/// patterns is n questions about MATCHES, and in between about how LIKE and the comparisons see strings.
pub fn patterns(n: usize, seed: u64) -> String {
    let (live, mut out) = (Live::read(), String::new());
    let mut r = grammar::Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    for i in 0..n {
        let (operator, pattern, text) = if i % 3 == 2 {
            let (text, pattern) = folded(&mut r);
            (r.pick(&["LIKE", "LIKE", "MATCHES", "==", "<="]), pattern, text)
        } else {
            let (pattern, text) = grammar::pattern_and_text(&mut r);
            ("MATCHES", pattern, text)
        };
        let options = r.pick(&["", "", "", "", "[c]", "[d]", "[cd]", "[n]"]);
        // without options, a mark of another script after é is ordered in a way of its own
        let operator = if operator == "<=" && options.is_empty() { "==" } else { operator };
        let request = json!({"format": format!("$text {operator}{options} $pattern"), "variables": {"text": text, "pattern": pattern}, "now": NOW});
        out += &live.line(&format!("patterns:{seed}:{i}"), &request, None).expect("a request that can be read");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_gives_the_same_questions() {
        assert_eq!(random(50, 7), random(50, 7));
        assert_ne!(random(50, 7), random(50, 8));
    }

    // most of what the grammar makes has to parse, or it asks little of the evaluation
    #[test]
    fn most_random_predicates_parse() {
        let questions = random(2000, 1);
        let parsed = questions
            .lines()
            .filter(|l| moof::foundation::parse_predicate_json(serde_json::from_str::<J>(l).unwrap()["request"].as_str().unwrap()).starts_with(r#"{"ok":true,"#))
            .count();
        assert!(parsed > 1600, "{parsed} of 2000 parse");
    }

    // on a 16 MB stack, for the deepest predicates in an unoptimized build
    #[test]
    fn fixture_questions_are_distinct_and_the_known_differences_are_marked() {
        std::thread::Builder::new().stack_size(16 << 20).spawn(fixture_questions).unwrap().join().unwrap();
    }

    fn fixture_questions() {
        let questions: Vec<J> = fixtures().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let requests: HashSet<_> = questions.iter().map(|q| q["request"].as_str().unwrap()).collect();
        assert_eq!(requests.len(), questions.len());
        assert!(questions.len() > 2000, "{}", questions.len());
        for file in [
            "spec/foundation/nspredicate/eval.yml",
            "spec/foundation/nspredicate/parse.yml",
            "spec/foundation/nspredicate/recording-differences.yml",
            LIVE,
        ] {
            assert!(questions.iter().any(|q| q["listed"].as_str().is_some_and(|l| l.starts_with(file))), "{file}");
        }
        // every single question of the list is one of these
        for single in Live::read().questions {
            let asked = |q: &J| q["id"] == *single || serde_json::from_str::<J>(q["request"].as_str().unwrap()).unwrap()["format"] == *single;
            assert!(questions.iter().any(asked), "{single}");
        }
    }
}
