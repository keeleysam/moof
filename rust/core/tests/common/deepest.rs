// The deepest predicates the parser accepts and the ones just past its budget. Included by the core tests (tests/common/mod.rs) and by spec-tool, so the fixtures and the tests use the same ones.

// deepest returns the deepest predicates of each kind that the parser accepts (MAX_PREDICATE_NESTING).
pub fn deepest() -> Vec<String> {
    let wrap = |open: &str, inner: &str, close: &str, n: usize| format!("{}{inner}{}", open.repeat(n), close.repeat(n));
    vec![
        wrap("(", "a == 1", ")", 256),
        format!("{}a == 1", "NOT ".repeat(256)),
        format!("a == {}", wrap("(", "1", ")", 128)),
        format!("a == {}", wrap("{", "1", "}", 128)),
        format!("a == {}1", "-".repeat(128)),
        format!("a == {}", wrap("abs:(", "1", ")", 85)),
        // a SUBQUERY takes four levels and the .@count on it one more
        wrap("SUBQUERY(x, $y, ", "a == 1", ").@count == 1", 51),
        format!("a == 1{}", "+1".repeat(256)),
        format!("a{} == 1", ".b".repeat(256)),
        format!("a{} == 1", "[0]".repeat(256)),
        // a literal that 10.4 to 10.9 read otherwise, so that compiling for them changes the innermost node
        wrap("(", "a == 0x1ffffffffffffffff", ")", 256),
        // each group stays a node of its own, so this is a tree of 257 ANDs
        format!("{}a == 1 AND b == 1{}", "(".repeat(256), ") AND b == 1".repeat(256)),
    ]
}

// parens_chain is ((1+1)+1)+1 with levels chains: each (...)+1 is three levels higher than what it holds.
fn parens_chain(levels: usize) -> String {
    let mut s = "1+1".to_string();
    for _ in 1..levels {
        s = format!("({s})+1");
    }
    format!("a == {s}")
}

// mixed is -x with a chain of each precedence on it: [0] then ** then * then + (n of them), each link one level higher than the last.
fn mixed(n: usize) -> String {
    format!("a == -x{}{}{}{}", "[0]".repeat(64), "**1".repeat(64), "*1".repeat(64), "+1".repeat(n))
}

// calls is a key on n calls of valueForKeyPath: in one another, each of them three levels.
fn calls(n: usize) -> String {
    format!("{}a{}.b == 1", "FUNCTION(".repeat(n), ", 'valueForKeyPath:', 'b')".repeat(n))
}

// ternaries is a TERNARY in the predicate of another n times, each of them four levels, and chosen one in what another gives, three levels.
fn ternaries(n: usize) -> String {
    format!("{}a == 1{}", "TERNARY(".repeat(n), ", 1, 2) == 1".repeat(n))
}

fn chosen(n: usize) -> String {
    format!("a == {}1{}", "TERNARY(a == 1, 2, ".repeat(n), ")".repeat(n))
}

// subscripts is an item by an item n times over, each three levels, with one level for the innermost.
fn subscripts(n: usize) -> String {
    format!("{}a[b]{} == 1", "a[".repeat(n), "]".repeat(n))
}

// bits is a bitwise operator on the right of another, in parentheses, n times: each is two levels for those and three for the function.
fn bits(n: usize) -> String {
    format!("a == {}~b{}", "b & (".repeat(n), ")".repeat(n))
}

// reads is a value that is read by what another gives, n times: three levels each with the parentheses.
fn reads(n: usize) -> String {
    format!("{}x.$k{} == 1", "x.(".repeat(n), ")".repeat(n))
}

// negated_reads has a minus sign before each of them, and counts the parentheses that it doesn't have, which are two more levels.
fn negated_reads(n: usize) -> String {
    format!("{}x.$k{} == 1", "x.-(".repeat(n), ")".repeat(n))
}

// item_reads reads by an item, whose place is read by another, n times: six levels each, with the parentheses that aren't there.
fn item_reads(n: usize) -> String {
    format!("{}0{} == 1", "x.{x}[".repeat(n), "]".repeat(n))
}

// deepest_trees returns predicates of the greatest height the parser accepts (MAX_PREDICATE_NESTING) whose height comes from chains on top of nested parts.
pub fn deepest_trees() -> Vec<String> {
    let union = format!("a == {}b{}", "b UNION (".repeat(85), ")".repeat(85));
    vec![
        parens_chain(86),
        mixed(62),
        calls(85),
        format!("a == b{}", " MINUS b".repeat(256)),
        union,
        ternaries(64),
        chosen(85),
        subscripts(85),
        bits(50),
        format!("a == {}b", "~".repeat(85)),
        format!("a == b{}", " ^ b".repeat(85)),
        format!("a == {}1", "$x := ".repeat(128)),
        reads(85),
        format!("{}{}", "NOT ".repeat(3), negated_reads(36)),
        format!("{}{}", "NOT ".repeat(4), item_reads(42)),
    ]
}

// too_deep_trees returns predicates one level higher than deepest_trees, and taller ones, which fail with nesting-too-deep.
pub fn too_deep_trees() -> Vec<String> {
    let wrap = |open: &str, inner: &str, close: &str, n: usize| format!("{}{inner}{}", open.repeat(n), close.repeat(n));
    vec![
        parens_chain(87),
        parens_chain(128),
        calls(86),
        mixed(63),
        ternaries(65),
        chosen(86),
        subscripts(86),
        bits(51),
        format!("a == {}b", "~".repeat(86)),
        format!("a == b{}", " ^ b".repeat(86)),
        format!("a == {}1", "$x := ".repeat(129)),
        reads(86),
        negated_reads(37),
        item_reads(43),
        format!("a == b{}", " MINUS b".repeat(257)),
        format!("a == -x{}{}{}{}", "[0]".repeat(256), "**1".repeat(256), "*1".repeat(256), "+1".repeat(256)),
        wrap("SUBQUERY(x, $y, ", "a == 1", ").@count == 1", 52),
        format!("a == {}{}", wrap("abs:(", "1", ")", 85), "+1".repeat(256)),
    ]
}
