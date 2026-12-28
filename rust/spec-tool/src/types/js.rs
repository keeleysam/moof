//! view.mjs and view.d.mts: the enums, a table of the kinds that nodes.mjs goes by, and for TypeScript a type of each kind of expression.

use super::{pascal, snake, Enum, Field, Kind, View, GENERATED};

impl Field {
    fn ts_type(&self, enums: &[Enum]) -> String {
        match self.kind.as_str() {
            "expression" => "NSExpression".to_string(),
            "expression?" => "NSExpression | null".to_string(),
            "expressions" => "readonly NSExpression[]".to_string(),
            "predicate" => "NSPredicate".to_string(),
            "predicates" => "readonly NSPredicate[]".to_string(),
            "value" => "DecodedValue".to_string(),
            "text" => "string".to_string(),
            "text?" => "string | null".to_string(),
            "bool" => "boolean".to_string(),
            name if enums.iter().any(|e| e.name == name && e.flags) => name.to_string(),
            // one that has no name is still a number
            name => format!("{name} | (number & {{}})"),
        }
    }
}

fn module(view: &View) -> String {
    let mut out = format!("// {GENERATED}\n");
    for e in &view.enums {
        out += "\n";
        out.extend(e.values.iter().map(|(name, v)| format!("export const {} = {v};\n", e.constant(name))));
        let members: String = e.values.iter().map(|(name, _)| format!("  {},\n", e.constant(name))).collect();
        out += &format!("export const {} = Object.freeze({{\n{members}}});\n", e.name);
    }
    out += "\n// The kinds of nodes by their names in a view: the number a hash begins with, the expressionType of an expression that has one of Apple's, and the fields in order, each with its name here, its name in a view and its type. It is the default export so that `export *` leaves it out.\nexport default {\n";
    for k in view.kinds() {
        let raw = k.raw.map(|raw| format!("type: {raw}, ")).unwrap_or_default();
        let fields: Vec<String> = k.fields.iter().map(|f| format!("[\"{}\", \"{}\", \"{}\"]", f.name, snake(&f.name), f.kind)).collect();
        out += &format!("  {}: {{ number: {}, {raw}fields: [{}] }},\n", snake(&k.name), k.number, fields.join(", "));
    }
    out + "};\n"
}

fn expression(k: &Kind, enums: &[Enum]) -> String {
    let mut out = format!("export interface {}Expression extends ExpressionMembers {{\n", pascal(&k.name));
    let one_of = |all: Vec<String>| all.join(" | ");
    if let Some(raw) = k.raw {
        out += &format!("  readonly expressionType: {raw};\n");
    }
    for f in &k.fields {
        let kind = match f.name.as_str() {
            "className" if !k.classes.is_empty() => one_of(k.classes.iter().map(|(name, _)| format!("\"{name}\"")).collect()),
            "expressionType" => one_of(k.classes.iter().map(|(_, number)| number.to_string()).collect()),
            _ => f.ts_type(enums),
        };
        out += &format!("  readonly {}: {kind};\n", f.name);
    }
    out + "}\n"
}

fn declarations(view: &View) -> String {
    let mut out = format!("// {GENERATED}\n\nimport type {{ DecodedValue, ExpressionMembers, NSPredicate }} from \"./foundation.mjs\";\n");
    for e in &view.enums {
        out += "\n";
        out.extend(e.values.iter().map(|(name, v)| format!("export declare const {}: {v};\n", e.constant(name))));
        let members: String = e.values.iter().map(|(name, v)| format!("  readonly {}: {v};\n", e.constant(name))).collect();
        out += &format!("export declare const {}: {{\n{members}}};\n", e.name);
        out += &if e.flags {
            format!("/** The bits of the options, joined with `|`. It can have some without a name. */\nexport type {} = number;\n", e.name)
        } else {
            format!("export type {0} = (typeof {0})[keyof typeof {0}];\n", e.name)
        };
    }
    out += "\n";
    out.extend(view.expressions.iter().map(|k| expression(k, &view.enums) + "\n"));
    let all: Vec<String> = view.expressions.iter().map(|k| format!("  | {}Expression", pascal(&k.name))).collect();
    out + &format!("/** An expression of a predicate. `expressionType` says what it is, and so which fields it has: TypeScript knows them once you have compared it with one of the constants. Reading another throws TypeError. */\nexport type NSExpression =\n{};\n", all.join("\n"))
}

pub fn files(view: &View) -> Vec<(String, String)> {
    vec![("bindings/js/view.mjs".to_string(), module(view)), ("bindings/js/view.d.mts".to_string(), declarations(view))]
}
