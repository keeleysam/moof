//! _view.py: the enums, and a table of the kinds that _nodes.py goes by.

use super::{pascal, snake, Kind, View, GENERATED};

fn types(view: &View) -> String {
    let mut out = format!("# {GENERATED}\n\nfrom enum import IntEnum, IntFlag\n\n__all__ = [\n");
    for e in &view.enums {
        out += &format!("    \"{}\",\n", e.name);
        out.extend(e.values.iter().map(|(name, _)| format!("    \"{}\",\n", e.constant(name))));
    }
    out += "]\n";
    for e in &view.enums {
        let (kind, doc) = if e.flags {
            ("IntFlag", "Apple's options, to be joined with |. It can have bits without a name here.")
        } else {
            ("IntEnum", "Apple's numbers. A node with one that isn't here has a plain int.")
        };
        out += &format!("\n\nclass {}({kind}):\n    \"\"\"{doc}\"\"\"\n\n", e.name);
        out.extend(e.values.iter().map(|(name, v)| format!("    {} = {v}\n", e.constant(name))));
        out += "\n\n";
        out.extend(e.values.iter().map(|(name, _)| format!("{0} = {1}.{0}\n", e.constant(name), e.name)));
    }
    let table = |kinds: &[Kind]| -> String {
        let one = |k: &Kind| {
            let fields: Vec<String> = k.fields.iter().map(|f| format!("(\"{}\", \"{}\")", snake(&f.name), f.kind)).collect();
            // a tuple of one needs its comma
            let comma = if fields.len() == 1 { "," } else { "" };
            format!("    \"{}\": ({}{comma}),\n", snake(&k.name), fields.join(", "))
        };
        kinds.iter().map(one).collect()
    };
    out += &format!(
        "\n# The fields of each kind of node, in order, with their types.\nPREDICATES: dict[str, tuple[tuple[str, str], ...]] = {{\n{}}}\nEXPRESSIONS: dict[str, tuple[tuple[str, str], ...]] = {{\n{}}}\n",
        table(&view.predicates),
        table(&view.expressions)
    );
    out += "# The byte that the hash of each kind of node begins with.\nNUMBERS = {\n";
    for k in view.kinds() {
        out += &format!("    \"{}\": {},\n", snake(&k.name), k.number);
    }
    out += "}\n# The type of each kind of expression. One that is unnamed has its own.\nEXPRESSION_TYPES = {\n";
    for k in &view.expressions {
        if k.raw.is_some() {
            out += &format!("    \"{}\": NSExpressionType.NS{}ExpressionType,\n", snake(&k.name), pascal(&k.name));
        }
    }
    out + "}\n"
}

pub fn files(view: &View) -> Vec<(String, String)> {
    let package = "moof";
    vec![(format!("bindings/python/python/{package}/foundation/_view.py"), types(view))]
}
