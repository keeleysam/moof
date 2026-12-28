// A view as spec/foundation/nspredicate/built.yml has it, with the nodes in one another, and as spec/foundation/wire.md has it, one after the other.

use serde_json::{json, Value as J};

/// flat is a view as compile_view takes it. A node names its own as the fields of spec/foundation/nspredicate/view.yml do, and a comparison can leave out its modifier, operator and options, which are then no modifier, == and none.
pub fn flat(nested: &J) -> J {
    let mut nodes = Vec::new();
    let root = add(nested, &mut nodes);
    by_selectors(json!({ "nodes": nodes, "root": root }))
}

/// by_selectors is a view with the class_name of each valueForKeyPath: in it that has an operand, for one that says what to call the constructors with, as these views and those of the recorded questions do.
pub fn by_selectors(mut view: J) -> J {
    for node in view["nodes"].as_array_mut().expect("a view has nodes") {
        let Some(function) = node.get_mut("function") else { continue };
        if function["function"] == "valueForKeyPath:" && !function["operand"].is_null() {
            function["class_name"] = "NSFunctionExpression".into();
        }
    }
    view
}

fn add(node: &J, nodes: &mut Vec<J>) -> usize {
    let (kind, fields) = node.as_object().and_then(|o| o.iter().next()).expect("a node is an object with its kind");
    let index = |of: &J, nodes: &mut Vec<J>| match of {
        J::Null => J::Null,
        J::Array(all) => all.iter().map(|n| add(n, nodes)).collect::<Vec<_>>().into(),
        one => add(one, nodes).into(),
    };
    // each field that names nodes, in the order of view.yml, which the nodes have to be in
    let names: &[&str] = match kind.as_str() {
        "comparison" | "union_set" | "intersect_set" | "minus_set" => &["left_expression", "right_expression"],
        "compound" => &["subpredicates"],
        "function" => &["operand", "arguments"],
        "subquery" => &["collection", "predicate"],
        "aggregate" => &["collection"],
        "conditional" => &["predicate", "true_expression", "false_expression"],
        _ => &[],
    };
    let mut made = fields.clone();
    for name in names {
        made[*name] = index(&fields[*name], nodes);
    }
    if kind == "comparison" {
        for (name, value) in [("comparison_predicate_modifier", 0), ("predicate_operator_type", 4), ("options", 0)] {
            if made[name].is_null() {
                made[name] = value.into();
            }
        }
    }
    nodes.push(json!({ kind: made }));
    nodes.len() - 1
}
