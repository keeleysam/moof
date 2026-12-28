/*!
Predicates made from their parts, for tools/compare-apple: each is a view (spec/foundation/wire.md) and another one to compare it with, which is the same or has one thing changed.

They are of the values that the random formats have (questions.rs), and leave out what those do. Everything in them has a constructor in NSPredicate, so there are no FIRST, LAST and SIZE, and the keys that valueForKeyPath: reads are a constant string, or a subscript whose value is one.
*/

use serde_json::{json, Value as J};

use crate::nested;
use crate::questions::{Gen, Kind, Live};

fn constant(value: J) -> J {
    json!({"constant_value": {"constant_value": value}})
}

fn path(keys: &str) -> J {
    json!({"key_path": {"key_path": keys}})
}

fn function(name: &str, arguments: Vec<J>) -> J {
    json!({"function": {"function": name, "operand": null, "arguments": arguments}})
}

impl Gen {
    fn built_predicate(&mut self) -> J {
        if self.short() {
            return self.built_comparison();
        }
        match self.below(20) {
            0..=6 => {
                let count = [0, 1, 1, 2, 2, 2, 3, 4][self.below(8)];
                let parts: Vec<J> = (0..count).map(|_| self.built_predicate()).collect();
                json!({"compound": {"compound_predicate_type": 1 + self.below(2), "subpredicates": parts}})
            }
            7..=9 => {
                // one of several answers for the first
                let count = [1, 1, 1, 2, 3][self.below(5)];
                let parts: Vec<J> = (0..count).map(|_| self.built_predicate()).collect();
                json!({"compound": {"compound_predicate_type": 0, "subpredicates": parts}})
            }
            10 => json!({"constant": {"value": self.rarely(2)}}),
            _ => self.built_comparison(),
        }
    }

    fn built_comparison(&mut self) -> J {
        let some = self.rarely(6);
        let kind = [Kind::Text, Kind::Text, Kind::Number, Kind::Number, Kind::Truth, Kind::Any, Kind::List][self.below(7)];
        let modifier = if some { 1 + self.below(2) } else { 0 };
        let (operator, left, right) = match self.below(12) {
            0..=2 => ([7, 8, 9, 99][self.below(4)], Kind::Text, self.built(Kind::Text)),
            3 => {
                let pattern = self.one(&["a.*", "[a-z]+", "^b", ".*e", "(a|b)*", "\\d+", ""]);
                (6, Kind::Text, constant(json!(pattern)))
            }
            4 => (10, kind, self.built(Kind::List)),
            5 => {
                let bounds = vec![self.built(kind), self.built(kind)];
                (100, kind, json!({"aggregate": {"collection": bounds}}))
            }
            6 => (99, Kind::List, self.built(kind)),
            _ => (self.below(6), kind, self.built(kind)),
        };
        let left = self.built(if some { Kind::List } else { left });
        let options = if self.rarely(3) { self.below(8) } else { 0 };
        json!({"comparison": {"left_expression": left, "right_expression": right, "comparison_predicate_modifier": modifier, "predicate_operator_type": operator, "options": options}})
    }

    fn built(&mut self, kind: Kind) -> J {
        if self.short() {
            return self.built_leaf(kind);
        }
        match (self.below(16), kind) {
            (0..=2, Kind::Number | Kind::Any) => {
                let name = self.one(&["add:to:", "from:subtract:", "multiply:by:", "divide:by:", "modulus:by:", "raise:toPower:"]);
                let right = if name == "raise:toPower:" {
                    constant(json!([2, 3, 0, -1][self.below(4)]))
                } else {
                    self.built(Kind::Number)
                };
                function(name, vec![self.built(Kind::Number), right])
            }
            (3, Kind::Number) => function(self.one(&["abs:", "ceiling:", "floor:", "trunc:", "sqrt:"]), vec![self.built(Kind::Number)]),
            (3, Kind::Text) => function(self.one(&["uppercase:", "lowercase:"]), vec![self.built(Kind::Text)]),
            (4, Kind::Number) => function(self.one(&["sum:", "count:", "min:", "max:", "average:", "median:"]), vec![self.built(Kind::List)]),
            (5, Kind::Number) => {
                let from = [constant(json!("10")), constant(json!("-2.5")), path("text"), path("whole"), constant(json!(7))][self.below(5)].clone();
                function("castObject:toType:", vec![from, constant(json!("NSNumber"))])
            }
            (5, Kind::Text) => {
                let from = [constant(json!(1)), constant(json!({"real": "-2.5"})), path("whole"), json!({"variable": {"variable": "text"}})][self.below(4)].clone();
                function("castObject:toType:", vec![from, constant(json!("NSString"))])
            }
            (6 | 7, Kind::List) => {
                let collection = self.built_leaf(Kind::List);
                let variable = self.one(&["x", "y"]);
                self.bound.push(variable);
                let predicate = self.built_predicate();
                self.bound.pop();
                json!({"subquery": {"collection": collection, "variable": variable, "predicate": predicate}})
            }
            (8 | 9, Kind::List) => {
                let count = self.below(4);
                let of = [Kind::Number, Kind::Text, Kind::Any][self.below(3)];
                let items: Vec<J> = (0..count).map(|_| self.built(of)).collect();
                json!({"aggregate": {"collection": items}})
            }
            (6..=8, Kind::Text | Kind::Number) => {
                let (operand, keys) = match kind {
                    // the parts can be a set too, so nothing asks them for their description
                    Kind::Text => (self.built(Kind::Text), self.one(&["uppercaseString", "lowercaseString", "self"])),
                    _ => match self.below(3) {
                        0 => (self.built(Kind::List), "@count"),
                        1 => (self.built(Kind::Text), "length"),
                        _ => (self.built_leaf(Kind::Number), self.one(&["intValue", "stringValue.length", "doubleValue"])),
                    },
                };
                json!({"function": {"function": "valueForKeyPath:", "operand": operand, "arguments": [constant(json!(keys))]}})
            }
            (9, Kind::Text | Kind::Number) => {
                let list = if kind == Kind::Text { "texts" } else { "numbers" };
                function("objectFrom:withIndex:", vec![path(list), constant(json!(self.below(6)))])
            }
            (10 | 11, _) => self.built_subscript(),
            (13, Kind::Text | Kind::List) => {
                let (operand, method) = match kind {
                    Kind::Text => (
                        self.built(Kind::Text),
                        self.one(&["uppercaseString", "capitalizedString", "pathExtension", "stringByDeletingPathExtension"]),
                    ),
                    _ => (self.built_leaf(Kind::List), self.one(&["firstObject", "lastObject", "allObjects", "self"])),
                };
                json!({"function": {"function": method, "operand": operand, "arguments": []}})
            }
            (14, Kind::Text) => match self.below(3) {
                0 => function("canonical:", vec![self.built(Kind::Text)]),
                // not SELF, which has a set in it, and the text of one is an error
                1 => {
                    let list = [
                        path("numbers"),
                        path("texts"),
                        path("nulls"),
                        json!({"variable": {"variable": "pairs"}}),
                        constant(json!([1, "a", null])),
                        constant(json!([])),
                    ][self.below(6)]
                    .clone();
                    function("castObject:toType:", vec![list, constant(json!("NSString"))])
                }
                _ => function("add:to:", vec![path("whole.charValue"), constant(json!(1))]),
            },
            (14, Kind::Number) => function("randomn:", vec![constant(json!(1))]),
            // keys with a dot in them are found before the keys of the path
            (12, _) => path(self.one(&["a.b", "a.b.c", "nested.a.b", "nested.c.d.e", "items.@max.a.b", "items.a.b", "b.length", "nested.b.@count", "c.d.e"])),
            _ => self.built_leaf(kind),
        }
    }

    // built_subscript is a subscript of a key path, or of the keys in the argument of a valueForKeyPath:, where NSPredicate reads the keys from the object. That can have other arguments too, which this library doesn't read from the object.
    fn built_subscript(&mut self) -> J {
        let list = path(self.one(&["keys", "nested.keys", "nested.inner.keys", "texts", "missing.keys"]));
        let mut item = function("objectFrom:withIndex:", vec![list, constant(json!(self.below(5)))]);
        if self.rarely(4) {
            item = function("objectFrom:withIndex:", vec![item, constant(json!(self.below(2)))]);
        }
        if self.rarely(2) {
            return item;
        }
        let operand = [path("nested"), path("nested.inner"), json!({"variable": {"variable": "nested"}}), json!({"evaluated_object": {}})][self.below(4)].clone();
        let argument = if self.rarely(12) {
            [path("text"), json!({"variable": {"variable": "text"}})][self.below(2)].clone()
        } else {
            item
        };
        json!({"function": {"function": "valueForKeyPath:", "operand": operand, "arguments": [argument]}})
    }

    fn built_leaf(&mut self, kind: Kind) -> J {
        if !self.bound.is_empty() && self.rarely(3) {
            return json!({"variable": {"variable": self.bound[self.bound.len() - 1]}});
        }
        let kind = if kind == Kind::Any || self.rarely(12) {
            [Kind::Text, Kind::Number, Kind::Truth, Kind::List][self.below(4)]
        } else {
            kind
        };
        // a key path that a format has to have as an argument, or a constant, a key path and a variable
        if self.rarely(8) {
            return path(self.one(&[
                "b c",
                "self",
                "SELF",
                "nested.self",
                "nested.#self",
                "#a",
                "",
                "nested.",
                "l[0]",
                "and",
                "nested.b c",
                "$x",
                "first",
                "nested.LAST",
                "nested.nil",
                "whole.YES",
                "@count",
                "texts.@count",
                "missing.b",
            ]));
        }
        let variable = |name: &str| json!({"variable": {"variable": name}});
        match kind {
            Kind::Text => match self.below(4) {
                0 => variable(self.one(&["text", "missing"])),
                1 => path(self.one(&["text", "nested.text", "text.uppercaseString"])),
                _ => constant(json!(self.one(&["abc", "ABC", "b", "", "Höhe", "é", "10", "a*", "?b*"]))),
            },
            Kind::Number => match self.below(4) {
                0 => variable(self.one(&["whole", "real"])),
                1 => path(self.one(&["whole", "real", "nested.whole"])),
                2 => constant(json!({"real": self.one(&["1", "1.5", "0.1", "-0", "1000", "1e20"])})),
                _ => constant(json!([0, 1, 2, 3, 10, -1, i64::MAX, (1 << 53) + 1][self.below(8)])),
            },
            Kind::Truth => match self.below(6) {
                0 => variable("truth"),
                1 => path(self.one(&["truth", "nothing"])),
                2 => constant(J::Null),
                3 => json!({"evaluated_object": {}}),
                n => constant(json!(n == 4)),
            },
            _ => match self.below(4) {
                0 => variable(self.one(&["numbers", "texts", "nulls", "pairs"])),
                1 => path(self.one(&["numbers", "texts", "nulls", "pairs"])),
                2 => constant([json!([1, 2, 3]), json!(["a", "b"]), json!([1, "a", null]), json!([])][self.below(4)].clone()),
                _ => json!({"aggregate": {"collection": [constant(json!({"real": "0.5"})), constant(json!(2))]}}),
            },
        }
    }

    // change makes one place of a predicate something else, which NSPredicate may still have as equal.
    fn change(&mut self, node: &mut J) {
        let mut places = 0;
        each(node, &mut |_| places += 1);
        let at = self.below(places);
        let how = self.below(4);
        let mut place = 0;
        each(node, &mut |n| {
            if place == at {
                changed(n, how);
            }
            place += 1;
        });
    }
}

// each calls f on every node, those in it first.
fn each(node: &mut J, f: &mut dyn FnMut(&mut J)) {
    let fields = node.as_object_mut().and_then(|o| o.values_mut().next()).and_then(J::as_object_mut).expect("a node");
    for (name, value) in fields.iter_mut() {
        // a constant isn't a node, whatever it is
        match value {
            J::Array(all) if name != "constant_value" => all.iter_mut().for_each(|n| each(n, f)),
            J::Object(_) if name != "constant_value" => each(value, f),
            _ => {}
        }
    }
    f(node);
}

fn changed(node: &mut J, how: usize) {
    let (kind, fields) = node.as_object_mut().and_then(|o| o.iter_mut().next()).expect("a node");
    match kind.as_str() {
        "constant_value" => {
            let value = &mut fields["constant_value"];
            *value = match (how, value.as_i64(), value.as_bool()) {
                (0, Some(i), _) => json!({ "real": i.to_string() }),
                (1, Some(i @ 0..=1), _) => json!(i == 1),
                (_, Some(i), _) => json!(i ^ 1),
                (0, _, Some(b)) => json!(i32::from(b)),
                (_, _, Some(b)) => json!(!b),
                _ if how == 0 => json!([value.clone()]),
                _ => return,
            };
        }
        "comparison" if how > 1 => fields["options"] = json!(fields["options"].as_u64().unwrap() ^ (how as u64 - 1)),
        "compound" if how == 0 && fields["compound_predicate_type"] != 0 => fields["compound_predicate_type"] = json!(3 - fields["compound_predicate_type"].as_u64().unwrap()),
        "comparison" | "compound" | "constant" if how == 1 => *node = json!({"compound": {"compound_predicate_type": 1, "subpredicates": [node.clone()]}}),
        _ => {}
    }
}

/// built is n predicates made from their parts, on the object and variables of random, with a few keys more.
pub fn built(n: usize, seed: u64) -> String {
    let (mut object, variables) = crate::questions::values();
    for (key, value) in [
        ("b c", json!(4)),
        ("self", json!("me")),
        ("SELF", json!(true)),
        ("#a", json!(5)),
        ("", json!("empty")),
        ("l[0]", json!(7)),
        ("and", json!("AND")),
        ("$x", json!(8)),
        ("first", json!(9)),
    ] {
        object[key] = value;
    }
    for (key, value) in [("self", json!("nested me")), ("#self", json!(1)), ("", json!(2)), ("b c", json!("b c")), ("LAST", json!(3))] {
        object["nested"]["dictionary"][key] = value;
    }
    let (live, mut out) = (Live::read(), String::new());
    for i in 0..n {
        let mut g = Gen::new(seed, i, 3 + (i % 10) as i32);
        let one = g.built_predicate();
        let mut other = one.clone();
        if g.below(4) > 0 {
            g.change(&mut other);
        }
        let request = json!({"view": nested::flat(&one), "other": nested::flat(&other), "object": {"dictionary": object}, "variables": variables, "now": crate::NOW});
        out += &live.built(&format!("built:{seed}:{i}"), request, None);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_built_predicates_can_be_made() {
        assert_eq!(built(50, 7), built(50, 7));
        assert_ne!(built(50, 7), built(50, 8));
        let questions = built(2000, 1);
        let made = questions.lines().filter(|l| serde_json::from_str::<J>(l).unwrap()["shown"].is_string()).count();
        assert!(made > 1950, "{made} of 2000");
    }
}
