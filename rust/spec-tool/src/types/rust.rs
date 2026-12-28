//! rust/core/src/foundation/view/types.rs: the types, and what reads, writes, compares and hashes them.

use super::{pascal, snake, Field, Kind, View, GENERATED};

impl Field {
    fn rust_type(&self) -> &str {
        match self.kind.as_str() {
            "expression" => "Box<NSExpression>",
            "expression?" => "Option<Box<NSExpression>>",
            "expressions" => "Vec<NSExpression>",
            "predicate" => "Box<NSPredicate>",
            "predicates" => "Vec<NSPredicate>",
            "value" => "Value",
            "text" => "String",
            "text?" => "Option<String>",
            "bool" => "bool",
            number => number,
        }
    }

    // written is Rust that writes the field, whose name is a reference to it, or for nodes to what writing them gave.
    fn written(&self) -> String {
        let name = snake(&self.name);
        let write = match self.kind.as_str() {
            "expression" | "predicate" => "index",
            "expression?" => "index_or_none",
            "expressions" | "predicates" => "indexes",
            "value" => "value",
            "text" => "text",
            "text?" => "text_if_any",
            "bool" => "flag",
            _ => return format!("w.number(\"{name}\", {name}.0);"),
        };
        format!("w.{write}(\"{name}\", {name});")
    }

    // hashed is Rust that adds the field to a hash.
    fn hashed(&self) -> String {
        let name = snake(&self.name);
        let one = if self.kind.starts_with("expression") { "NSExpression" } else { "NSPredicate" };
        match self.kind.as_str() {
            "expression" | "predicate" => format!("h.node({name}.strict_hash());"),
            "expression?" => format!("h.node({name}.as_ref().map_or(0, |n| n.strict_hash()));"),
            "expressions" | "predicates" => format!("h.nodes({name}.iter().map({one}::strict_hash));"),
            "value" => format!("h.value({name});"),
            "text" => format!("h.text({name});"),
            "bool" => format!("h.flag(*{name});"),
            _ => format!("h.number({name}.0);"),
        }
    }

    // reads is Rust that reads the field.
    fn reads(&self) -> String {
        let name = snake(&self.name);
        let read = match self.kind.as_str() {
            "expression" => "expression",
            "expression?" => "expression_or_none",
            "expressions" => "expressions",
            "predicate" => "predicate",
            "predicates" => "predicates",
            "value" => "value",
            "text" => "text",
            "text?" => "text_if_any",
            "bool" => "flag",
            number => return format!("{number}(r.number(\"{name}\")?)"),
        };
        format!("r.{read}(\"{name}\")?")
    }
}

// rust_fields are the lines of a node's fields, each with before in front.
fn rust_fields(k: &Kind, before: &str) -> String {
    k.fields.iter().map(|f| format!("{before}{}: {},\n", snake(&f.name), f.rust_type())).collect()
}

// rust_variant is the variant of a kind: a node with one field holds it alone.
fn rust_variant(k: &Kind) -> String {
    let name = pascal(&k.name);
    match &k.fields[..] {
        [] => format!("    {name},\n"),
        [one] => format!("    {name}({}),\n", one.rust_type()),
        _ => format!("    {name} {{\n{}    }},\n", rust_fields(k, "        ")),
    }
}

fn names(k: &Kind) -> String {
    k.fields.iter().map(|f| snake(&f.name)).collect::<Vec<_>>().join(", ")
}

// rust_writes is the arm that writes a node: the nodes it has first, in the order of its fields, then itself.
fn rust_writes(k: &Kind, pattern: &str) -> String {
    let (kind, mut body) = (snake(&k.name), String::new());
    for f in k.fields.iter().filter(|f| f.is_node()) {
        let name = snake(&f.name);
        body += &match f.kind.trim_end_matches('?') {
            many @ ("expressions" | "predicates") => {
                let one = &many[..many.len() - 1];
                format!("                let {name} = &{name}.iter().map(|n| w.{one}(n)).collect::<Vec<_>>();\n")
            }
            one if f.kind.ends_with('?') => format!("                let {name} = {name}.as_ref().map(|n| w.{one}(n));\n"),
            one => format!("                let {name} = w.{one}({name});\n"),
        };
    }
    body += &format!("                w.open(\"{kind}\");\n");
    for f in &k.fields {
        body += &format!("                {}\n", f.written());
    }
    format!("            {pattern} => {{\n{body}            }}\n")
}

// rust_reads is the arm that reads a node. Its nodes are the last that have been read, so they are taken from the last back.
fn rust_reads(k: &Kind, made: &str) -> String {
    let mut body = String::new();
    for f in k.fields.iter().rev() {
        body += &format!("            let {} = {};\n", snake(&f.name), f.reads());
    }
    format!("        \"{}\" => {{\n{body}            {made}\n        }}\n", snake(&k.name))
}

// hash_arm is the arm that hashes a node: the number of its kind, then its fields.
fn hash_arm(k: &Kind, pattern: &str) -> String {
    let fields: String = k.fields.iter().filter(|f| f.is_compared()).map(|f| format!("                {}\n", f.hashed())).collect();
    format!("            {pattern} => {{\n                h.kind({});\n{fields}            }}\n", k.number)
}

// predicate_pattern is the pattern of a node, with its fields by their names, which also makes one.
fn predicate_pattern(k: &Kind) -> String {
    if k.fields.len() > 1 {
        format!("NSPredicate::{}({} {{ {} }})", pascal(&k.name), class(k), names(k))
    } else {
        format!("NSPredicate::{}({})", pascal(&k.name), names(k))
    }
}

// compared_pattern is expression_pattern without the names of the fields that aren't compared.
fn compared_pattern(k: &Kind) -> String {
    let left_out = k.fields.iter().filter(|f| !f.is_compared()).map(|f| snake(&f.name));
    left_out.fold(expression_pattern(k), |pattern, name| pattern.replace(&name, &format!("{name}: _")))
}

fn expression_pattern(k: &Kind) -> String {
    let (name, fields) = (pascal(&k.name), names(k));
    match k.fields.len() {
        0 => format!("NSExpression::{name}"),
        1 => format!("NSExpression::{name}({fields})"),
        _ => format!("NSExpression::{name} {{ {fields} }}"),
    }
}

// compared is the arm that compares two nodes of one kind. The fields of the second have other_ before their names.
fn compared(k: &Kind) -> String {
    let name = pascal(&k.name);
    let fields: Vec<String> = k.fields.iter().filter(|f| f.is_compared()).map(|f| snake(&f.name)).collect();
    let rest = if fields.len() < k.fields.len() { ", .." } else { "" };
    let (second, equal) = match &fields[..] {
        [] => (format!("NSExpression::{name}"), "true".to_string()),
        [one] if k.fields[0].kind == "value" => (format!("NSExpression::{name}(other_{one})"), format!("same({one}, other_{one})")),
        [one] => (format!("NSExpression::{name}(other_{one})"), format!("{one} == other_{one}")),
        many => {
            let each = |one: &dyn Fn(&String) -> String, between: &str| many.iter().map(one).collect::<Vec<_>>().join(between);
            let second = each(&|f| format!("{f}: other_{f}"), ", ");
            (format!("NSExpression::{name} {{ {second}{rest} }}"), each(&|f| format!("{f} == other_{f}"), " && "))
        }
    };
    format!("            ({}, {second}) => {equal},\n", compared_pattern(k))
}

fn class(k: &Kind) -> String {
    format!("NS{}Predicate", pascal(&k.name))
}

fn types(view: &View) -> String {
    let mut out = format!("// {GENERATED}\n\nuse super::identity::{{same, Fnv}};\nuse super::wire::{{Node, Reader, Writer}};\nuse crate::foundation::Value;\n");
    for e in &view.enums {
        let values: String = e.values.iter().map(|(name, v)| format!("    pub const {name}: Self = Self({v});\n")).collect();
        let doc = if e.flags {
            "Apple's, as its bits, to be joined with |. It can have bits without a name here."
        } else {
            "Apple's, as its number. It can be one that has no name here."
        };
        out += &format!(
            "\n/// {0} is {doc}\n#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]\npub struct {0}(pub u64);\n\n#[allow(non_upper_case_globals)]\nimpl {0} {{\n{values}}}\n",
            e.name
        );
        if e.flags {
            out += &format!(
                "\nimpl std::ops::BitOr for {0} {{\n    type Output = Self;\n\n    fn bitor(self, other: Self) -> Self {{\n        Self(self.0 | other.0)\n    }}\n}}\n",
                e.name
            );
        }
    }
    let structs = view.predicates.iter().filter(|k| k.fields.len() > 1);
    out += "\n/// NSPredicate is a predicate as Apple's classes show it.\n#[derive(Clone, Debug, PartialEq, Eq, Hash)]\n#[non_exhaustive]\npub enum NSPredicate {\n";
    for k in &view.predicates {
        let holds = if k.fields.len() > 1 { class(k) } else { k.fields[0].rust_type().to_string() };
        out += &format!("    {}({holds}),\n", pascal(&k.name));
    }
    out += "}\n";
    for k in structs {
        // only an expression in an expression needs a box
        let fields = rust_fields(k, "    pub ").replace("Box<NSExpression>", "NSExpression");
        out += &format!("\n#[derive(Clone, Debug, PartialEq, Eq, Hash)]\npub struct {} {{\n{fields}}}\n", class(k));
    }
    out += "\n/// NSExpression is an expression as Apple's class shows it. One that is Unnamed has a class of its own there, which isn't in Apple's headers.\n#[derive(Clone, Debug)]\n#[non_exhaustive]\npub enum NSExpression {\n";
    out.extend(view.expressions.iter().map(rust_variant));
    out += "}\n\nimpl NSExpression {\n    /// expression_type is expressionType, which says what the expression is.\n    pub fn expression_type(&self) -> NSExpressionType {\n        match self {\n";
    for k in &view.expressions {
        let name = pascal(&k.name);
        out += &match (k.raw, k.fields.len()) {
            (Some(_), 0) => format!("            NSExpression::{name} => NSExpressionType::{name},\n"),
            (Some(_), 1) => format!("            NSExpression::{name}(_) => NSExpressionType::{name},\n"),
            (Some(_), _) => format!("            NSExpression::{name} {{ .. }} => NSExpressionType::{name},\n"),
            _ => format!("            NSExpression::{name} {{ expression_type, .. }} => *expression_type,\n"),
        };
    }
    out += "        }\n    }\n}\n\n// Its own because of a constant, whose reals are compared by their bits.\nimpl PartialEq for NSExpression {\n    fn eq(&self, other: &NSExpression) -> bool {\n        match (self, other) {\n";
    out.extend(view.expressions.iter().map(compared));
    out += "            _ => false,\n        }\n    }\n}\n\nimpl Eq for NSExpression {}\n\nimpl std::hash::Hash for NSExpression {\n    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {\n        state.write_u64(self.strict_hash());\n    }\n}\n";
    let doc = "    /// strict_hash is the hash of the node and what is in it, which is the same in every process and every binding (spec/foundation/wire.md). Equal nodes have the same.\n    pub fn strict_hash(&self) -> u64 {\n        let mut h = Fnv::new();\n        match self {\n";
    out += &format!("\nimpl NSPredicate {{\n{doc}");
    out.extend(view.predicates.iter().map(|k| hash_arm(k, &predicate_pattern(k))));
    out += &format!("        }}\n        h.done()\n    }}\n}}\n\nimpl NSExpression {{\n{doc}");
    out.extend(view.expressions.iter().map(|k| hash_arm(k, &compared_pattern(k))));
    out += "        }\n        h.done()\n    }\n}\n";
    out += "\nimpl Writer {\n    pub(super) fn predicate(&mut self, n: &NSPredicate) -> u32 {\n        let w = self;\n        match n {\n";
    for k in &view.predicates {
        out += &rust_writes(k, &predicate_pattern(k));
    }
    out += "        }\n        w.close()\n    }\n\n    pub(super) fn expression(&mut self, n: &NSExpression) -> u32 {\n        let w = self;\n        match n {\n";
    for k in &view.expressions {
        out += &rust_writes(k, &expression_pattern(k));
    }
    out += "        }\n        w.close()\n    }\n}\n\n// read reads the node of a kind, or gives None for a kind there isn't.\n#[inline(never)]\npub(super) fn read(kind: &str, r: &mut Reader) -> Result<Option<Node>, String> {\n    Ok(Some(match kind {\n";
    for k in &view.predicates {
        let fields = names(k);
        let holds = if k.fields.len() > 1 { format!("{} {{ {fields} }}", class(k)) } else { fields };
        // a comparison holds its expressions themselves
        out += &rust_reads(k, &format!("Node::Predicate(NSPredicate::{}({holds}))", pascal(&k.name))).replace("r.expression(", "*r.expression(");
    }
    for k in &view.expressions {
        out += &rust_reads(k, &format!("Node::Expression({})", expression_pattern(k)));
    }
    out + "        _ => return Ok(None),\n    }))\n}\n"
}

pub fn files(view: &View) -> Vec<(String, String)> {
    vec![("rust/core/src/foundation/view/types.rs".to_string(), types(view))]
}
