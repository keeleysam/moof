/*!
The canonical format of a compiled predicate: a format string and arguments that compile to the same tree under its release, written as a person would write the predicate.

A constant is written as a literal where every release reads that literal as the constant, and is a %@ argument otherwise. A key that isn't a word is a %K argument. Parentheses are only those the parser needs, by the rules the encoding's validator counts levels with (encoding.rs): more would take a predicate at the nesting limit past it. A minus sign takes levels that an argument doesn't, so near the limit a negative number or a negated key path is an argument too.

One output reads correctly only for its own release: a FUNCTION selector that Mac OS X 10.5 read from another, written with \u003a (old_selector).
*/

use std::fmt::Write;

use crate::foundation::encoding::{
    key_path, level, looser_than, parentheses, path_parentheses, subscripted_parentheses, whole_parentheses, ARGUMENT_LEVELS, ASSIGN_LEVELS, ITEM_LEVELS, MINUS_LEVELS, SUBQUERY_LEVELS,
};
use crate::foundation::error::Warning;
use crate::foundation::eval::steps;
use crate::foundation::lexer::{is_ident, is_keyword_word, is_position_word, is_reserved, MARK};
use crate::foundation::parser::{
    check_call, exprs_mut, later_key_read, read_by, refused_selector, walk, By, Expr, IndexKey, Node, Pred, PredicateArgument, ReadBy, Scope, ARITHMETIC, ASSIGN, MAX_PREDICATE_NESTING,
};
use crate::foundation::value::Value;

/// CanonicalFormat is a predicate written as a format string and its arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct CanonicalFormat {
    pub format: String,
    pub arguments: Vec<PredicateArgument>,
    /// canonical-approximate where the format makes another tree, as no format makes this one: see print
    pub warnings: Vec<Warning>,
}

/*
print writes a tree that passes the encoding's validator.

One that is built, and not from a format, can have an AND or OR with fewer than two subpredicates, or a NOT with more than one, which no format has. What is written then is the nearest that gives the same answers: its one subpredicate, TRUEPREDICATE for an AND of none, FALSEPREDICATE for an OR of none, and a NOT of the first alone.
*/
pub(crate) fn print(tree: &Pred, built: bool) -> CanonicalFormat {
    if built && has_unwritable_compound(tree) {
        let mut nearest = tree.clone();
        reduce(&mut nearest);
        exprs_mut(&mut nearest, &mut Scope::default(), &mut |e, _| {
            if let Some(p) = e.predicate_mut() {
                reduce(p);
            }
        });
        return CanonicalFormat {
            warnings: vec![Warning::new("canonical-approximate", Vec::new())],
            ..print(&nearest, false)
        };
    }
    let mut p = Printer::new(false);
    p.pred(tree, 0);
    p.made
}

/// text_of is an expression as a message names it, with the keys that a format would have as %K in their places.
pub(crate) fn text_of(e: &Expr) -> String {
    steps();
    let mut p = Printer::new(true);
    p.expr(e, 0);
    p.made.format
}

// has_unwritable_compound says whether a tree has an AND or OR with fewer than two subpredicates, or a NOT with more than one.
fn has_unwritable_compound(tree: &Pred) -> bool {
    let mut found = false;
    walk(Node::Pred(tree), &mut |n| {
        found |= matches!(n, Node::Pred(Pred::Compound { op, subs, .. }) if (*op == "NOT") != (subs.len() < 2))
    });
    found
}

// reduce makes each AND and OR with fewer than two subpredicates the predicate that answers as it does, and leaves a NOT its first. It doesn't look into the expressions.
fn reduce(p: &mut Pred) {
    let Pred::Compound { span, op, subs } = p else { return };
    if *op == "NOT" {
        subs.truncate(1);
    }
    subs.iter_mut().for_each(reduce);
    if *op == "NOT" || subs.len() > 1 {
        return;
    }
    *p = subs.pop().unwrap_or(Pred::Const { span: *span, val: *op == "AND" });
}

/*
Printer writes a tree into one text, taking arguments in the order it writes their specifiers.

Each depth is the levels of MAX_PREDICATE_NESTING the parser has taken around what is being written.
*/
struct Printer {
    made: CanonicalFormat,
    /// whether to write the keys themselves and not %K, which is for a person to read
    named: bool,
}

impl Printer {
    fn new(named: bool) -> Printer {
        let made = CanonicalFormat {
            format: String::new(),
            arguments: Vec::new(),
            warnings: Vec::new(),
        };
        Printer { made, named }
    }

    fn push(&mut self, text: &str) {
        self.made.format.push_str(text);
    }

    fn argument(&mut self, a: PredicateArgument) {
        self.push(match &a {
            PredicateArgument::KeyPath(key) if self.named => return self.push(key),
            PredicateArgument::KeyPath(_) => "%K",
            PredicateArgument::Value(_) => "%@",
        });
        self.made.arguments.push(a);
    }

    // wrapped writes what f does, in parentheses where they take any levels, f going those levels deeper.
    fn wrapped(&mut self, levels: usize, depth: usize, f: impl FnOnce(&mut Self, usize)) {
        if levels > 0 {
            self.push("(");
        }
        f(self, depth + levels);
        if levels > 0 {
            self.push(")");
        }
    }

    fn pred(&mut self, p: &Pred, depth: usize) {
        match p {
            Pred::Compound { op, subs, .. } => {
                let depth = if *op == "NOT" {
                    self.push("NOT ");
                    depth + 1
                } else {
                    depth
                };
                for (i, sub) in subs.iter().enumerate() {
                    if i > 0 {
                        self.push(" ");
                        self.push(op);
                        self.push(" ");
                    }
                    self.wrapped(parentheses(op, sub), depth, |s, depth| s.pred(sub, depth));
                }
            }
            Pred::Comparison(c) => {
                if !c.qual.is_empty() {
                    self.push(&c.qual);
                    self.push(" ");
                }
                self.expr(&c.left, depth);
                self.push(" ");
                self.push(&c.op);
                if !c.modifier.is_empty() {
                    self.push("[");
                    self.push(&c.modifier);
                    self.push("]");
                }
                self.push(" ");
                self.expr(&c.right, depth);
            }
            Pred::Const { val, .. } => self.push(if *val { "TRUEPREDICATE" } else { "FALSEPREDICATE" }),
        }
    }

    fn expr(&mut self, e: &Expr, depth: usize) {
        match e {
            Expr::Lit { val, .. } => self.literal(val, depth),
            Expr::Var { name, .. } => {
                self.push("$");
                self.escaped(name, is_reserved(name));
            }
            Expr::Bare { name, .. } => self.path(name),
            Expr::Key { base, key, quoted, .. } => {
                self.wrapped(looser_than(ARITHMETIC.len(), base), depth, |s, depth| s.expr(base, depth + 1));
                self.push_dot(base, *quoted || is_word_key(key));
                if *quoted {
                    self.string(key);
                } else {
                    self.key(key);
                }
            }
            Expr::Read { base, path, .. } => {
                self.wrapped(looser_than(ARITHMETIC.len(), base), depth, |s, depth| s.expr(base, depth + 1));
                self.push(".");
                self.wrapped(path_parentheses(path), depth + 1, |s, depth| s.expr(path, depth));
            }
            // the keys of one %K
            Expr::Index { keys: count @ 2.., .. } => {
                let Some(ReadBy { from, by: By::Keys(keys), subscripts }) = read_by(e) else {
                    unreachable!("several keys are neither quoted nor SELF")
                };
                self.wrapped(looser_than(ARITHMETIC.len(), from), depth, |s, depth| s.expr(from, depth + count + subscripts.len()));
                self.push_dot(from, false);
                self.argument(PredicateArgument::KeyPath(keys.join(".")));
                subscripts.iter().for_each(|key| self.subscript(key, depth));
            }
            Expr::Index { base, key, keys, .. } => {
                match subscripted_parentheses(base, *keys) {
                    0 if *keys > 0 || !matches!(**base, Expr::Key { .. } | Expr::Read { .. }) => self.expr(base, depth + 1),
                    _ => self.whole(base, depth + 1),
                }
                self.subscript(key, depth);
            }
            Expr::Array { elems, .. } => {
                self.push("{");
                self.list(elems, depth + ITEM_LEVELS);
                self.push("}");
            }
            Expr::Subquery(q) => {
                self.push("SUBQUERY(");
                self.expr(&q.coll, depth + SUBQUERY_LEVELS);
                self.push(", $");
                self.escaped(&q.var, is_reserved(&q.var));
                self.push(", ");
                self.pred(&q.pred, depth + SUBQUERY_LEVELS);
                self.push(")");
            }
            Expr::Ternary(t) => {
                self.push("TERNARY(");
                self.pred(&t.cond, depth + SUBQUERY_LEVELS);
                self.push(", ");
                self.list(&t.of, depth + ARGUMENT_LEVELS);
                self.push(")");
            }
            Expr::Arith { op, left, right, .. } if op == ASSIGN => {
                self.expr(left, depth);
                self.push(" := ");
                self.expr(right, depth + ASSIGN_LEVELS);
            }
            Expr::Arith { op, left, right, .. } => {
                // a chain of operators that bind alike goes on from its left
                let binds = level(op).expect("the parser's operator");
                self.wrapped(looser_than(binds, left), depth, |s, depth| s.expr(left, depth + 1));
                self.push(" ");
                self.push(op);
                self.push(" ");
                self.wrapped(looser_than(binds + 1, right), depth, |s, depth| s.expr(right, depth + 1));
            }
            Expr::Neg { x, .. } => self.negation(x, depth),
            Expr::Call { name, args, .. } => {
                self.push(name);
                if name == "ANYKEY" {
                    return;
                }
                self.push("(");
                match args.get(1) {
                    // a selector the parser refuses as it is: Mac OS X 10.5 read it from another one
                    Some(Expr::Lit { val: Value::String(selector), .. }) if name == "FUNCTION" && check_call(name, args, 0).is_err() => {
                        self.expr(&args[0], depth + ARGUMENT_LEVELS);
                        self.push(", ");
                        self.old_selector(selector, args.len() - 2);
                        if args.len() > 2 {
                            self.push(", ");
                            self.list(&args[2..], depth + ARGUMENT_LEVELS);
                        }
                    }
                    _ => self.list(args, depth + ARGUMENT_LEVELS),
                }
                self.push(")");
            }
        }
    }

    fn list(&mut self, items: &[Expr], depth: usize) {
        for (i, e) in items.iter().enumerate() {
            if i > 0 {
                self.push(", ");
            }
            self.expr(e, depth);
        }
    }

    // push_dot writes the dot between a value and a key, which is written out or is a %K. "1.%K" would be a number with a dot and no digits after it.
    fn push_dot(&mut self, base: &Expr, written_out: bool) {
        if matches!(base, Expr::Lit { .. }) && self.made.format.ends_with(|c: char| c.is_ascii_digit()) && !written_out {
            self.push(" ");
        }
        self.push(".");
    }

    fn subscript(&mut self, key: &IndexKey, depth: usize) {
        self.push("[");
        match key {
            IndexKey::Position(word) => self.push(word),
            IndexKey::Str(s) => self.string(s),
            IndexKey::Int(i) => _ = write!(self.made.format, "{i}"),
            // [first] is [FIRST] and [true] is [1] to the parser, and the key paths #first and #true have their # in the tree
            IndexKey::Bare { name, .. } => self.escaped(name, is_keyword_word(name)),
            IndexKey::Expr(e) => self.expr(e, depth + ARGUMENT_LEVELS),
        }
        self.push("]");
    }

    fn negation(&mut self, x: &Expr, depth: usize) {
        self.push("-");
        self.whole(x, depth + MINUS_LEVELS);
    }

    // whole writes an expression so that all of it is what a minus sign or a subscript is of. A key path of several keys is one %K where the parentheses around it written out don't fit.
    fn whole(&mut self, x: &Expr, depth: usize) {
        let mut levels = whole_parentheses(x);
        if let Some(keys) = key_path(x).filter(|keys| keys.len() > 1) {
            // the parentheses, and a level for each key after the first
            if depth + ITEM_LEVELS + keys.len() - 1 > MAX_PREDICATE_NESTING {
                return self.argument(PredicateArgument::KeyPath(keys.join(".")));
            }
            levels = ITEM_LEVELS;
        }
        self.wrapped(levels, depth, |s, depth| s.expr(x, depth));
    }

    fn literal(&mut self, v: &Value, depth: usize) {
        // a number's minus sign takes levels of MAX_PREDICATE_NESTING
        let signed = depth + MINUS_LEVELS <= MAX_PREDICATE_NESTING;
        match v {
            Value::Null => self.push("nil"),
            Value::Bool(b) => self.push(if *b { "TRUE" } else { "FALSE" }),
            // up to 10.12.6 the digits of i64::MIN are read as another number
            Value::Int(i) if *i >= 0 || (signed && *i != i64::MIN) => _ = write!(self.made.format, "{i}"),
            // NSPredicate negates 0.0 to 0.0, so -0.0 has no literal
            Value::Real(f) if f.is_finite() && (f.is_sign_positive() || (signed && *f != 0.0)) => _ = write!(self.made.format, "{f:?}"),
            // a string ends at a NUL
            Value::String(s) if !s.contains('\0') => self.string(s),
            other => self.argument(PredicateArgument::Value(other.clone())),
        }
    }

    // path writes the first key of a key path.
    fn path(&mut self, name: &str) {
        let value_word = name.eq_ignore_ascii_case("SELF") || is_position_word(name);
        if value_word || (is_ident(name) && !is_reserved(name)) || name.strip_prefix('#').is_some_and(is_ident) {
            self.push(name);
        } else {
            // the # that says the rest is the key as it is, which a %K doesn't need
            self.at_or_argument(name.strip_prefix('#').unwrap_or(name));
        }
    }

    // key writes a key after a dot.
    fn key(&mut self, name: &str) {
        if is_ident(name) {
            self.escaped(name, is_keyword_word(name));
        } else if later_key_read(name) != name && is_ident(&name[1..]) {
            self.push(name);
        } else {
            self.at_or_argument(later_key_read(name));
        }
    }

    fn at_or_argument(&mut self, name: &str) {
        match name.strip_prefix('@').filter(|w| is_ident(w)) {
            Some(word) => {
                self.push("@");
                self.escaped(word, is_reserved(word));
            }
            None => self.argument(PredicateArgument::KeyPath(name.to_string())),
        }
    }

    // escaped writes a word, with # before it where it would otherwise be read as a keyword.
    fn escaped(&mut self, word: &str, keyword: bool) {
        if keyword {
            self.push("#");
        }
        self.push(word);
    }

    // string writes a quoted string with escapes every release reads alike. The string has no NUL.
    fn string(&mut self, s: &str) {
        self.push("\"");
        // the first one is dropped when it's read
        if s.starts_with(MARK) {
            self.push(MARK);
        }
        self.characters(s);
        self.push("\"");
    }

    fn characters(&mut self, s: &str) {
        for c in s.chars() {
            match c {
                '"' => self.push("\\\""),
                '\\' => self.push("\\\\"),
                '\n' => self.push("\\n"),
                '\t' => self.push("\\t"),
                '\r' => self.push("\\r"),
                '\u{8}' => self.push("\\b"),
                '\u{c}' => self.push("\\f"),
                '\u{7}' => self.push("\\a"),
                '\u{b}' => self.push("\\v"),
                // \x is a byte, so it gives ASCII characters only
                c if c.is_ascii_control() => _ = write!(self.made.format, "\\x{:02x}", u32::from(c)),
                c => self.made.format.push(c),
            }
        }
    }

    /*
    old_selector writes a FUNCTION selector that Mac OS X 10.5 reads as selector, and that the parser takes for a call with that many arguments.

    The parser checks the newest reading of a literal, where \u003a is a colon. To 10.5 the string ends before the first one. Enough of them give the selector the colons the arguments need, and one more where that alone would spell a selector the parser refuses.
    */
    fn old_selector(&mut self, selector: &str, arguments: usize) {
        let mut colons = arguments.saturating_sub(selector.matches(':').count());
        while refused_selector(&format!("{selector}{}", ":".repeat(colons))) {
            colons += 1;
        }
        self.push("\"");
        self.characters(selector);
        for _ in 0..colons {
            self.push("\\u003a");
        }
        self.push("\"");
    }
}

// is_word_key says whether a key is written as itself rather than as %K.
fn is_word_key(name: &str) -> bool {
    is_ident(name) || name.strip_prefix('@').is_some_and(is_ident)
}
