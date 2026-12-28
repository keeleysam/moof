/*!
Predicates made from their parts whose text is all that is asked for, for tools/compare-apple. They have every kind of node that NSPredicate has a constructor for, also those that can't be compiled here yet, with the names and the values that are hard to write.
*/

use serde_json::{json, Map, Value as J};

use crate::nested;
use crate::questions::Gen;

/// FUNCTIONS are names with how many arguments they have.
const FUNCTIONS: [(&str, usize); 24] = [
    ("add:to:", 2),
    ("from:subtract:", 2),
    ("multiply:by:", 2),
    ("divide:by:", 2),
    ("raise:toPower:", 2),
    ("bitwiseAnd:with:", 2),
    ("bitwiseOr:with:", 2),
    ("bitwiseXor:with:", 2),
    ("leftshift:by:", 2),
    ("rightshift:by:", 2),
    ("onesComplement:", 1),
    ("onesComplement:", 1),
    ("objectFrom:withIndex:", 2),
    ("objectFrom:withIndex:", 2),
    ("modulus:by:", 2),
    ("castObject:toType:", 2),
    ("sum:", 1),
    ("count:", 1),
    ("abs:", 1),
    ("lowercase:", 1),
    ("noindex:", 1),
    ("distinct:", 1),
    ("random", 0),
    ("now", 0),
];

const WORDS: [&str; 44] = [
    "a",
    "b",
    "name",
    "self",
    "SELF",
    "Self",
    "in",
    "IN",
    "and",
    "Or",
    "not",
    "nil",
    "NULL",
    "true",
    "no",
    "YES",
    "any",
    "all",
    "none",
    "some",
    "first",
    "LAST",
    "Size",
    "between",
    "like",
    "matches",
    "contains",
    "beginswith",
    "endswith",
    "subquery",
    "cast",
    "ternary",
    "TERNARY",
    "union",
    "intersect",
    "minus",
    "fetch",
    "function",
    "anykey",
    "apply",
    "truepredicate",
    "uti-equals",
    "\u{17f}elf",
    "@count",
];

const ODD: [&str; 14] = ["", " ", "a b", "#in", "$x", "é", "a[0]", "\"", "\\", "it's", "\u{1f600}", "a\nb", "%@", "0"];

const REALS: [&str; 24] = [
    "0",
    "-0",
    "1",
    "0.1",
    "1.5",
    "-2.25",
    "100",
    "1e15",
    "1e16",
    "1e17",
    "123456789012345678",
    "1e300",
    "5e-324",
    "1.7976931348623157e308",
    "0.0001",
    "0.00001",
    "0.3333333333333333",
    "3.141592653589793",
    "NaN",
    "+Inf",
    "-Inf",
    "9007199254740993",
    "0.30000000000000004",
    "1e-7",
];

impl Gen {
    fn text_predicate(&mut self) -> J {
        if self.short() {
            return self.text_comparison();
        }
        match self.below(10) {
            0..=3 => {
                let count = [0, 1, 2, 2, 3][self.below(5)];
                let parts: Vec<J> = (0..count).map(|_| self.text_predicate()).collect();
                json!({"compound": {"compound_predicate_type": 1 + self.below(2), "subpredicates": parts}})
            }
            4 => {
                let count = 1 + self.below(8) / 7;
                let parts: Vec<J> = (0..count).map(|_| self.text_predicate()).collect();
                json!({"compound": {"compound_predicate_type": 0, "subpredicates": parts}})
            }
            5 => json!({"constant": {"value": self.rarely(2)}}),
            _ => self.text_comparison(),
        }
    }

    fn text_comparison(&mut self) -> J {
        let (left, right) = (self.text_expression(), self.text_expression());
        let kind = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 99, 100][self.below(13)];
        // BETWEEN wants two values, and no options
        let right = if kind == 100 { json!({"aggregate": {"collection": [left.clone(), right]}}) } else { right };
        let options = if kind == 100 { 0 } else { self.below(32) };
        json!({"comparison": {"left_expression": left, "right_expression": right, "comparison_predicate_modifier": self.below(5) % 3, "predicate_operator_type": kind, "options": options}})
    }

    fn text_expression(&mut self) -> J {
        if self.short() {
            return self.text_leaf();
        }
        let sides = |g: &mut Gen, kind: &str| json!({kind: {"left_expression": g.text_expression(), "right_expression": g.text_expression()}});
        match self.below(16) {
            0..=6 => {
                let (name, count) = FUNCTIONS[self.below(FUNCTIONS.len())];
                let arguments: Vec<J> = (0..count).map(|_| self.text_expression()).collect();
                let operand = if self.rarely(8) { self.text_expression() } else { J::Null };
                json!({"function": {"function": name, "operand": operand, "arguments": arguments}})
            }
            7 => {
                let arguments: Vec<J> = (0..self.below(3)).map(|_| self.text_expression()).collect();
                let name = ["count", "x:", "x:y:", "\"", "\\", "objectForKey:", "modulus:by:", "castObject:toType:"][self.below(8)];
                json!({"function": {"function": name, "operand": self.text_expression(), "arguments": arguments}})
            }
            8 => {
                let all: Vec<J> = (0..self.below(4)).map(|_| self.text_expression()).collect();
                json!({"aggregate": {"collection": all}})
            }
            9 => json!({"subquery": {"collection": self.text_expression(), "variable": self.name(), "predicate": self.text_predicate()}}),
            10 => sides(self, "union_set"),
            11 => sides(self, "intersect_set"),
            12 => sides(self, "minus_set"),
            13 => json!({"conditional": {"predicate": self.text_predicate(), "true_expression": self.text_expression(), "false_expression": self.text_expression()}}),
            _ => self.text_leaf(),
        }
    }

    fn text_leaf(&mut self) -> J {
        match self.below(10) {
            0 => json!({"evaluated_object": {}}),
            1 => json!({"any_key": {}}),
            2 | 3 => json!({"variable": {"variable": self.name()}}),
            4 | 5 => {
                let keys: Vec<&str> = (0..=self.below(3)).map(|_| self.name()).collect();
                json!({"key_path": {"key_path": keys.join(".")}})
            }
            _ => json!({"constant_value": {"constant_value": self.text_value(2)}}),
        }
    }

    fn name(&mut self) -> &'static str {
        if self.rarely(5) {
            self.one(&ODD)
        } else {
            self.one(&WORDS)
        }
    }

    fn text_value(&mut self, deeper: usize) -> J {
        match self.below(if deeper > 0 { 12 } else { 9 }) {
            0 | 1 => json!([self.name(), self.name(), self.name()][..self.below(4)].concat()),
            2 => json!([0, 1, -1, 42, i64::MAX, i64::MIN, 1 << 53][self.below(7)]),
            3 | 4 => json!({"real": self.one(&REALS)}),
            5 => json!(self.rarely(2)),
            6 => J::Null,
            7 => {
                json!({"date": self.one(&["2001-01-01T00:00:00Z", "2026-12-20T01:02:03.456789Z", "2026-12-20T01:02:03.9996Z", "2001-01-01T00:00:59.9994Z", "1969-12-31T23:59:59.5Z", "0001-01-01T00:00:00Z", "9999-12-31T23:59:59Z", "1582-10-04T00:00:00Z", "2000-02-29T12:00:00.000001Z"])})
            }
            8 => json!({"data": self.one(&["", "AA==", "YWJj", "AAECAwQFBgcICQ==", "AAECAwQFBgcICQoLDA0ODxAREhMUFRYX", "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKiss"])}),
            9 | 10 => (0..self.below(4)).map(|_| self.text_value(deeper - 1)).collect(),
            _ => {
                let items: Map<String, J> = (0..self.below(3)).map(|_| (self.name().to_string(), self.text_value(deeper - 1))).collect();
                json!({ "dictionary": items })
            }
        }
    }
}

/// texts is n predicates to ask the text of.
pub fn texts(n: usize, seed: u64) -> String {
    let one = |i: usize| {
        let mut g = Gen::new(seed, i, 3 + (i % 12) as i32);
        let view = nested::flat(&g.text_predicate());
        let request = json!({"view": view, "only_text": true}).to_string();
        json!({"id": format!("text:{seed}:{i}"), "request": request}).to_string() + "\n"
    };
    (0..n).map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_predicate_has_a_text_here() {
        assert_eq!(texts(50, 7), texts(50, 7));
        assert_ne!(texts(50, 7), texts(50, 8));
        for line in texts(2000, 1).lines() {
            let question: J = serde_json::from_str(line).unwrap();
            let answer = moof::call_json("predicate_format", question["request"].as_str().unwrap());
            assert!(answer.starts_with(r#"{"format":"#), "{line}: {answer}");
        }
    }
}
