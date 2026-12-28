//! The classes of the numbers of a view, and ViewKinds.java, a table of the kinds that the classes of the nodes go by.

use super::{snake, Enum, Kind, View, GENERATED};

// upper is a name as a constant of Java's has it: CONSTANT_VALUE.
fn upper(name: &str) -> String {
    snake(name).to_ascii_uppercase()
}

fn header(package: &str, imports: &str) -> String {
    format!("// {GENERATED}\n\npackage {package};\n{imports}")
}

// number is the class of one of the numbers, of which there is one instance for each that has a name.
fn number(package: &str, base: &str, e: &Enum) -> String {
    let name = &e.name;
    let mut out = header(package, "");
    out += &format!("\n/** Apple's {name}, as its number. It can be one that has no name here, which only compiling refuses. */\npublic final class {name} implements Numbered {{\n");
    for (value, n) in &e.values {
        let constant = e.constant(value);
        out += &format!("  /** {n} */\n  public static final {name} {constant} = new {name}({n}L, \"{constant}\");\n");
    }
    out += &format!("\n  private final long rawValue;\n  private final String name;\n\n  private {name}(long rawValue, String name) {{\n    this.rawValue = rawValue;\n    this.name = name;\n  }}\n");
    out += &format!("\n  /** The one with a number: the constant where it has a name, so that {{@code ==}} finds it. */\n  public static {name} of(long rawValue) {{\n");
    for (value, n) in &e.values {
        out += &format!("    if (rawValue == {n}L) {{\n      return {};\n    }}\n", e.constant(value));
    }
    out += &format!("    if (rawValue < 0) {{\n      throw new IllegalArgumentException(\"{base}: a {name} can't be \" + rawValue);\n    }}\n    return new {name}(rawValue, null);\n  }}\n");
    out += "\n  /** Apple's number. */\n  @Override\n  public long rawValue() {\n    return rawValue;\n  }\n";
    out += &format!("\n  @Override\n  public boolean equals(Object other) {{\n    return other instanceof {name} n && n.rawValue == rawValue;\n  }}\n\n  @Override\n  public int hashCode() {{\n    return Long.hashCode(rawValue);\n  }}\n");
    out += "\n  /** The name of the constant, or the number where it has none. */\n  @Override\n  public String toString() {\n    return name != null ? name : Long.toString(rawValue);\n  }\n}\n";
    out
}

// flags is the class of the bits of the options, which are a long.
fn flags(package: &str, e: &Enum) -> String {
    let name = &e.name;
    let mut out = header(package, "");
    out +=
        &format!("\n/** The bits of Apple's {name}, to be joined with {{@code |}}. The options of a predicate are a long, which can have bits without a name here. */\npublic final class {name} {{\n");
    for (value, n) in &e.values {
        out += &format!("  /** {n} */\n  public static final long {} = {n}L;\n", e.constant(value));
    }
    out += &format!("\n  private {name}() {{}}\n}}\n");
    out
}

// kinds is ViewKinds.java.
fn kinds(package: &str, view: &View) -> String {
    let mut out = header(package, "\nimport java.util.List;\nimport java.util.function.LongFunction;\n");
    out += "\n/** The kinds of nodes of a view: the name of each there, the number its hash begins with, the number of an expression's type where it has one of Apple's, and its fields in order. */\nenum ViewKinds {\n";
    let all: Vec<&Kind> = view.kinds().collect();
    for (i, k) in all.iter().enumerate() {
        let fields: Vec<String> = k
            .fields
            .iter()
            .map(|f| {
                let (kind, make) = match f.kind.as_str() {
                    "expression" => ("EXPRESSION", None),
                    "expression?" => ("OPTIONAL_EXPRESSION", None),
                    "expressions" => ("EXPRESSIONS", None),
                    "predicate" => ("PREDICATE", None),
                    "predicates" => ("PREDICATES", None),
                    "value" => ("VALUE", None),
                    "text" => ("TEXT", None),
                    "text?" => ("OPTIONAL_TEXT", None),
                    "bool" => ("BOOL", None),
                    name => {
                        let e = view
                            .enums
                            .iter()
                            .find(|e| e.name == name)
                            .unwrap_or_else(|| panic!("spec/foundation/nspredicate/view.yml: no type {name}"));
                        ("NUMBER", Some(if e.flags { "Long::valueOf".to_string() } else { format!("{name}::of") }))
                    }
                };
                format!("new Field(\"{}\", FieldType.{kind}, {})", snake(&f.name), make.as_deref().unwrap_or("null"))
            })
            .collect();
        let raw = k.raw.map(|raw| format!("{raw}L")).unwrap_or_else(|| "-1".to_string());
        let end = if i + 1 == all.len() { ";" } else { "," };
        out += &format!("  {}(\"{}\", {}, {raw}, List.of({})){end}\n", upper(&k.name), snake(&k.name), k.number, fields.join(", "));
    }
    out += "
  enum FieldType {
    EXPRESSION,
    OPTIONAL_EXPRESSION,
    EXPRESSIONS,
    PREDICATE,
    PREDICATES,
    VALUE,
    TEXT,
    /** left out of a view where there is none, and not compared */
    OPTIONAL_TEXT,
    BOOL,
    NUMBER
  }

  /** A field: its name in a view, its type, and for a number what makes the Java value of it. */
  record Field(String name, FieldType type, LongFunction<Object> make) {}

  final String wireName;
  final int number;
  /** -1 where the kind has none */
  final long expressionType;
  final List<Field> fields;

  ViewKinds(String wireName, int number, long expressionType, List<Field> fields) {
    this.wireName = wireName;
    this.number = number;
    this.expressionType = expressionType;
    this.fields = fields;
  }
}
";
    out
}

pub fn files(view: &View) -> Vec<(String, String)> {
    let package = "net.keeley.moof.foundation";
    let base = "moof";
    let dir = format!("bindings/java/src/main/java/{}", package.replace('.', "/"));
    let mut out: Vec<(String, String)> = view
        .enums
        .iter()
        .map(|e| (format!("{dir}/{}.java", e.name), if e.flags { flags(package, e) } else { number(package, base, e) }))
        .collect();
    out.push((format!("{dir}/ViewKinds.java"), kinds(package, view)));
    out
}
