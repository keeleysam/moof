//! View.swift: the kinds of nodes that Nodes.swift goes by, the types of CompiledPredicate's nodes, and the enums of the classes that Foundation has only on Apple's platforms.

use super::{pascal, snake, Enum, Field, Kind, View, GENERATED};

// camel is a name of Apple's as a member has it in Swift: lessThan. The keywords need backticks where they are declared.
fn camel(name: &str) -> String {
    let name = name[..1].to_lowercase() + &name[1..];
    if ["in", "true", "false"].contains(&name.as_str()) {
        format!("`{name}`")
    } else {
        name
    }
}

// home is where an enum is: the class that has it in Apple's Swift, the type that has it here, and its name in both.
fn home(e: &Enum) -> (&'static str, &'static str, &'static str) {
    match e.name.as_str() {
        "NSPredicateOperatorType" => ("NSComparisonPredicate", "Comparison", "Operator"),
        "NSComparisonPredicateModifier" => ("NSComparisonPredicate", "Comparison", "Modifier"),
        "NSComparisonPredicateOptions" => ("NSComparisonPredicate", "Comparison", "Options"),
        "NSCompoundPredicateType" => ("NSCompoundPredicate", "Compound", "LogicalType"),
        "NSExpressionType" => ("NSExpression", "Expression", "ExpressionType"),
        other => panic!("spec/foundation/nspredicate/view.yml: Swift has no place for {other}"),
    }
}

// made_by is how Apple's Swift makes a node of each kind.
fn made_by(k: &Kind) -> &'static str {
    match k.name.as_str() {
        "comparison" => "`NSComparisonPredicate(leftExpression:rightExpression:modifier:type:options:)`",
        "compound" => "`NSCompoundPredicate(type:subpredicates:)`",
        "constant" => "`NSPredicate(value:)`",
        "constantValue" => "`NSExpression(forConstantValue:)`",
        "evaluatedObject" => "`NSExpression.expressionForEvaluatedObject()`, which is SELF",
        "variable" => "`NSExpression(forVariable:)`",
        "keyPath" => "`NSExpression(forKeyPath:)`",
        "function" => "`NSExpression(forFunction:arguments:)`, or `NSExpression(forFunction:selectorName:arguments:)` for one with an operand",
        "unionSet" => "`NSExpression(forUnionSet:with:)`",
        "intersectSet" => "`NSExpression(forIntersectSet:with:)`",
        "minusSet" => "`NSExpression(forMinusSet:with:)`",
        "subquery" => "`NSExpression(forSubquery:usingIteratorVariable:predicate:)`",
        "aggregate" => "`NSExpression(forAggregate:)`",
        "anyKey" => "`NSExpression.expressionForAnyKey()`",
        "conditional" => "`NSExpression(forConditional:trueExpression:falseExpression:)`",
        "unnamed" => "An expression of a class that isn't in Apple's headers: the keys that `valueForKeyPath:` reads, FIRST, LAST or SIZE in a subscript, or `$x := 1`. Only a format makes one.",
        other => panic!("spec/foundation/nspredicate/view.yml: Swift doesn't know the kind {other}"),
    }
}

// Apple's Swift calls the leftExpression of an NSExpression left, and the other three the same way.
fn member(f: &Field, predicate: bool) -> String {
    camel(if predicate { &f.name } else { f.name.strip_suffix("Expression").unwrap_or(&f.name) })
}

// type_of is the type of a field, and how it is read from the part of a tree at an index.
fn type_of(f: &Field, view: &View, i: usize) -> (String, String) {
    let (ty, read) = match f.kind.as_str() {
        "expression" => ("Expression", format!("Expression(tree: tree.child({i}))")),
        "expression?" => ("Expression?", format!("tree.childIfAny({i}).map(Expression.init(tree:))")),
        "expressions" => ("[Expression]", format!("tree.children({i}).map(Expression.init(tree:))")),
        "predicate" => ("Node", format!("Node(tree: tree.child({i}))")),
        "predicates" => ("[Node]", format!("tree.children({i}).map(Node.init(tree:))")),
        "text" => ("String", format!("tree.text({i})")),
        "bool" => ("Bool", format!("tree.boolean({i})")),
        "value" => ("Constant", format!("tree.readConstant({i})")),
        name => {
            let (_, holder, own) = home(view.enums.iter().find(|e| e.name == name).expect("an enum"));
            return (format!("CompiledPredicate.{holder}.{own}"), format!(".init(rawValue: tree.number({i}))"));
        }
    };
    (ty.to_string(), read)
}

// part is a value of a case as the part of a tree.
fn part(f: &Field, name: &str) -> String {
    match f.kind.as_str() {
        "text" => format!(".text({name})"),
        "bool" => format!(".boolean({name})"),
        "value" => format!(".constant({name})"),
        _ => format!(".number({name}.rawValue)"),
    }
}

// A kind that holds other nodes has a struct of its own around its tree. The others are the values of their case.
fn has_struct(k: &Kind) -> bool {
    k.fields.iter().any(Field::is_node)
}

fn kinds(view: &View) -> String {
    let mut out = "/// The kinds of nodes that a view has. The number is what a node's hash begins with.\nenum Kind: UInt8, CaseIterable, Sendable {\n".to_string();
    out.extend(view.kinds().map(|k| format!("    case {} = {}\n", camel(&k.name), k.number)));
    out += "\n    /// What a field of a node is.\n    enum Field { case expression, optionalExpression, expressions, predicate, predicates, number, text, optionalText, boolean, value }\n\n    /// The name in a view.\n    var name: String {\n        switch self {\n";
    out.extend(view.kinds().map(|k| format!("        case .{}: \"{}\"\n", camel(&k.name), snake(&k.name))));
    out += "        }\n    }\n\n    var isPredicate: Bool {\n        switch self {\n";
    let predicates: Vec<String> = view.predicates.iter().map(|k| format!(".{}", camel(&k.name))).collect();
    out += &format!("        case {}: true\n        default: false\n        }}\n    }}\n\n", predicates.join(", "));
    out += "    /// The fields in order, each with its name in a view.\n    var fields: [(name: String, type: Field)] {\n        switch self {\n";
    for k in view.kinds() {
        let field = |f: &Field| {
            let ty = match f.kind.as_str() {
                "expression?" => "optionalExpression",
                "text?" => "optionalText",
                "bool" => "boolean",
                kind @ ("expression" | "expressions" | "predicate" | "predicates" | "text" | "value") => kind,
                _ => "number",
            };
            format!("(\"{}\", .{ty})", snake(&f.name))
        };
        let fields: Vec<String> = k.fields.iter().map(field).collect();
        out += &format!("        case .{}: [{}]\n", camel(&k.name), fields.join(", "));
    }
    out + "        }\n    }\n}\n"
}

// node is the enum of the predicates or of the expressions.
fn node(name: &str, doc: &str, kinds: &[Kind], view: &View) -> String {
    let mut out = format!("    /// {doc}\n    public enum {name}: Sendable {{\n");
    let (mut from, mut to) = (String::new(), String::new());
    for k in kinds {
        let case = camel(&k.name);
        out += &format!("        /// {}\n", made_by(k));
        if has_struct(k) {
            let holder = pascal(&k.name);
            out += &format!("        case {case}({holder})\n");
            from += &format!("            case .{case}: self = .{case}({holder}(tree: tree))\n");
            to += &format!("            case .{case}(let holder): holder.tree\n");
        } else if k.fields.is_empty() {
            out += &format!("        case {case}\n");
            from += &format!("            case .{case}: self = .{case}\n");
            to += &format!("            case .{case}: Tree(.{case}, [])\n");
        } else {
            let labelled = k.fields.len() > 1;
            let label = |f: &Field| if labelled { format!("{}: ", f.name) } else { String::new() };
            let each = |one: &dyn Fn(usize, &Field) -> String| k.fields.iter().enumerate().map(|(i, f)| one(i, f)).collect::<Vec<_>>().join(", ");
            out += &format!("        case {case}({})\n", each(&|i, f| label(f) + &type_of(f, view, i).0));
            from += &format!("            case .{case}: self = .{case}({})\n", each(&|i, f| label(f) + &type_of(f, view, i).1));
            // a constant that was read from a predicate has what was said of its text
            let said: String = k.fields.iter().filter(|f| f.kind == "value").map(|f| format!(".marked(differs: {}.differs)", f.name)).collect();
            to += &format!(
                "            case .{case}({}): Tree(.{case}, [{}]){said}\n",
                each(&|_, f| format!("let {}", f.name)),
                each(&|_, f| part(f, &f.name))
            );
        }
    }
    out += &format!("\n        init(tree: Tree) {{\n            switch tree.kind {{\n{from}            default: fatalError(\"\\(tree.kind) isn't one of these\")\n            }}\n        }}\n\n");
    out + &format!("        var tree: Tree {{\n            switch self {{\n{to}            }}\n        }}\n    }}\n")
}

fn holder(k: &Kind, predicate: bool, view: &View) -> String {
    let mut out = format!(
        "\n    /// The parts of what is made by {}.\n    public struct {}: Hashable, Sendable {{\n        let tree: Tree\n",
        made_by(k),
        pascal(&k.name)
    );
    for (i, f) in k.fields.iter().enumerate().filter(|(_, f)| f.is_compared()) {
        let (ty, read) = type_of(f, view, i);
        let ty = ty.replace(&format!("CompiledPredicate.{}.", pascal(&k.name)), "");
        out += &format!("\n        public var {}: {ty} {{ {read} }}", member(f, predicate));
    }
    out + "\n    }\n"
}

// numbers is an enum as a struct, for CompiledPredicate: a node can have a number without a name.
fn numbers(e: &Enum) -> String {
    let (class, holder, name) = home(e);
    let kind = if e.flags { "OptionSet, Hashable" } else { "RawRepresentable, Hashable" };
    let mut out = format!(
        "\nextension CompiledPredicate.{holder} {{\n    /// The numbers of `{class}.{name}`. It can have one without a name here.\n    public struct {name}: {kind}, Sendable {{\n        public let rawValue: UInt\n\n        public init(rawValue: UInt) {{ self.rawValue = rawValue }}\n\n"
    );
    out.extend(e.values.iter().map(|(value, v)| format!("        public static let {} = {name}(rawValue: {v})\n", camel(value))));
    out + "    }\n}\n"
}

// apples is an enum as it is in Apple's class.
fn apples(e: &Enum, view: &View) -> String {
    let (class, _, name) = home(e);
    let mut out = format!("\nextension {class} {{\n");
    if e.flags {
        out += &format!("    public struct {name}: OptionSet, Sendable {{\n        public let rawValue: UInt\n\n        public init(rawValue: UInt) {{ self.rawValue = rawValue }}\n\n");
        out.extend(e.values.iter().map(|(value, v)| format!("        public static let {} = {name}(rawValue: {v})\n", camel(value))));
    } else {
        out += &format!("    public enum {name}: UInt, Sendable {{\n");
        out.extend(e.values.iter().map(|(value, v)| format!("        case {} = {v}\n", camel(value))));
        for (private, number) in view.kinds().filter(|_| name == "ExpressionType").flat_map(|k| &k.classes) {
            let short = private.strip_prefix("NS").and_then(|n| n.strip_suffix("Expression")).expect("the name of an expression's class");
            out += &format!(
                "        /// Not one of Apple's: `{private}`, which only a format makes. On a Mac it is the same number without a name, so code for both compares the `rawValue`.\n        case _{} = {number}\n",
                camel(short)
            );
        }
    }
    out + "    }\n}\n"
}

fn types(view: &View) -> String {
    let mut out = format!("// {GENERATED}\n\n{}\nextension CompiledPredicate {{\n", kinds(view));
    out += &node(
        "Node",
        "What a predicate is made of, as Apple's classes show it. ``CompiledPredicate/node`` takes a predicate apart, and ``CompiledPredicate/init(node:release:)`` makes one.",
        &view.predicates,
        view,
    );
    out += "\n";
    out += &node("Expression", "One side of a comparison, or a part of one, as `NSExpression` shows it.", &view.expressions, view);
    for (all, predicate) in [(&view.predicates, true), (&view.expressions, false)] {
        out.extend(all.iter().filter(|k| has_struct(k)).map(|k| holder(k, predicate, view)));
    }
    out += "}\n";
    out.extend(view.enums.iter().map(numbers));
    // Foundation has the LogicalType of a compound predicate on every system
    out += "\n#if !canImport(Darwin)\n";
    let missing: Vec<String> = view.enums.iter().filter(|e| home(e).2 != "LogicalType").map(|e| apples(e, view)).collect();
    out += missing.concat().trim_start();
    out + "#endif\n"
}

pub fn files(view: &View) -> Vec<(String, String)> {
    vec![("bindings/swift/Sources/NSPredicateFormat/View.swift".to_string(), types(view))]
}
