//! view.go, the enums, and view_codec.go, a table of the kinds that nodes.go goes by. Both are written as gofmt would have them.

use super::{pascal, snake, Enum, Kind, View, GENERATED};

fn header(package: &str) -> String {
    format!("// {GENERATED}\n\npackage {package}\n")
}

fn enumeration(e: &Enum) -> String {
    let name = &e.name;
    let doc = if e.flags {
        format!("// {name} are Apple's bits, to be joined with |. There can be some without a name here.")
    } else {
        format!("// {name} is one of Apple's numbers. A node can have one that isn't named here.")
    };
    let mut out = format!("\n{doc}\ntype {name} uint64\n\n// The constants of {name}.\n");
    for (value, number) in &e.values {
        out += &format!("const {} {name} = {number}\n", e.constant(value));
    }
    if e.flags {
        out += &format!("\n// String is the names of the constants that are in v, joined with |.\nfunc (v {name}) String() string {{\n\tvar names []string\n");
        for (value, _) in &e.values {
            let constant = e.constant(value);
            out += &format!("\tif v&{constant} != 0 {{\n\t\tnames = append(names, \"{constant}\")\n\t\tv &^= {constant}\n\t}}\n");
        }
        out += &format!(
            "\tif v != 0 {{\n\t\tnames = append(names, strconv.FormatUint(uint64(v), 10))\n\t}}\n\tif names == nil {{\n\t\treturn \"{name}(0)\"\n\t}}\n\treturn strings.Join(names, \"|\")\n}}\n"
        );
    } else {
        out += &format!("\n// String is the name of the constant.\nfunc (v {name}) String() string {{\n\tswitch v {{\n");
        for (value, _) in &e.values {
            let constant = e.constant(value);
            out += &format!("\tcase {constant}:\n\t\treturn \"{constant}\"\n");
        }
        out += &format!("\t}}\n\treturn \"{name}(\" + strconv.FormatUint(uint64(v), 10) + \")\"\n}}\n");
    }
    out
}

fn types(view: &View, package: &str) -> String {
    let mut out = header(package) + "\nimport (\n\t\"strconv\"\n\t\"strings\"\n)\n";
    out.extend(view.enums.iter().map(enumeration));
    out
}

// field_type is the name of the constant in nodes.go for the type of a field.
fn field_type(kind: &str, enums: &[Enum]) -> &'static str {
    match kind {
        "expression" => "fieldExpression",
        "expression?" => "fieldOptionalExpression",
        "expressions" => "fieldExpressions",
        "predicate" => "fieldPredicate",
        "predicates" => "fieldPredicates",
        "value" => "fieldValue",
        "text" => "fieldText",
        "text?" => "fieldOptionalText",
        "bool" => "fieldBool",
        name => {
            assert!(enums.iter().any(|e| e.name == name), "spec/foundation/nspredicate/view.yml: the type {name}");
            "fieldNumber"
        }
    }
}

fn kind_constant(k: &Kind) -> String {
    format!("kind{}", pascal(&k.name))
}

fn codec(view: &View, package: &str) -> String {
    let mut out = header(package) + "\n// The kinds of node, after the zero value, which is of a node that was never made.\nconst (\n\tkindNone nodeKind = iota\n";
    for k in view.kinds() {
        out += &format!("\t{}\n", kind_constant(k));
    }
    let width = view.kinds().map(|k| kind_constant(k).len()).max().unwrap_or(0).max("kindNone".len()) + 1;
    out += ")\n\n// nodeKinds has each kind's name in a view, the byte that its hash begins with, and its fields in order, by their names in a view.\nvar nodeKinds = [...]kindInfo{\n";
    out += &format!("\t{:width$} {{}},\n", "kindNone:");
    let predicates = view.predicates.len();
    for (i, k) in view.kinds().enumerate() {
        let fields: Vec<String> = k.fields.iter().map(|f| format!("{{\"{}\", {}}}", snake(&f.name), field_type(&f.kind, &view.enums))).collect();
        let mut members = format!("name: \"{}\", number: {}", snake(&k.name), k.number);
        if i >= predicates {
            members += ", expression: true";
        }
        if let Some(raw) = k.raw {
            members += &format!(", expressionType: {raw}");
        }
        if !fields.is_empty() {
            members += &format!(", fields: []fieldInfo{{{}}}", fields.join(", "));
        }
        out += &format!("\t{:width$} {{{members}}},\n", kind_constant(k) + ":");
    }
    out + "}\n"
}

pub fn files(view: &View) -> Vec<(String, String)> {
    let package = "foundation";
    vec![("foundation/view.go".to_string(), types(view, package)), ("foundation/view_codec.go".to_string(), codec(view, package))]
}
