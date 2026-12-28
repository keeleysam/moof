//! The parse tree and the parser of NSPredicate format strings.

use crate::foundation::behavior::UTI_OPERATORS;
use crate::foundation::encoding::{looser_than, path_parentheses, whole_parentheses, ASSIGN_LEVELS};
use crate::foundation::error::{syntax_err, PredicateParseError, Warning};
use crate::foundation::eval::{bare_words, before_evaluating, chain};
use crate::foundation::lexer::{is_ident, is_keyword, is_position_word, is_reserved, is_value_word, lex, position_word, Kind, Token};
use crate::foundation::release::{latest_stable, Release};
use crate::foundation::value::{parse_number, Decimal, Value};
use crate::foundation::view::SUBSCRIPT;

/*
MAX_PREDICATE_NESTING is the budget for how high a predicate's tree is; going past it fails with nesting-too-deep. A parenthesized predicate, a NOT, and each operator, key or subscript (so each link of a chain such as a + b + c or a.b[0]) take one level of it; a parenthesized expression, a list and a minus sign take two, a function call's arguments three and a SUBQUERY or a TERNARY four, in proportion to the stack the parser uses for each. A node's height is its own levels plus the highest of its parts, so a chain whose first operand is itself nested or a chain counts both, and the budget bounds the recursion of evaluating and dropping the tree as well as of parsing it.

So the deepest predicate the parser accepts fits a 1 MB stack in an optimized build (it needs 512 KB on macOS arm64 and Linux x86_64, 576 KB on Linux arm64 and 640 KB on Windows x86_64, as tools/stack-probe.sh measures) and needs about 3 MB in an unoptimized one.
*/
pub const MAX_PREDICATE_NESTING: usize = 256;

/// PredicateArgument is an argument of a format string: %K takes a KeyPath, or a Value that is a string, and %@ a Value.
#[derive(Clone, Debug, PartialEq)]
pub enum PredicateArgument {
    KeyPath(String),
    Value(Value),
}

/// Span is where a node is in the predicate: offsets in code points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// Pred is a node that evaluates to true or false.
#[derive(Clone, Debug)]
pub enum Pred {
    /// AND or OR (two or more subs, where a parenthesized one stays a sub of its own), or NOT (one). One that is built from parts can have fewer in an AND or OR and more in a NOT, which answers for the first alone.
    Compound {
        span: Span,
        op: &'static str,
        subs: Vec<Pred>,
    },
    Comparison(Box<Comparison>),
    /// TRUEPREDICATE or FALSEPREDICATE
    Const {
        span: Span,
        val: bool,
    },
}

/// Comparison is "left op right", with an optional ANY/ALL/NONE qualifier and `[c]` or `[d]` modifier.
#[derive(Clone, Debug)]
pub struct Comparison {
    pub span: Span,
    pub qual: String,
    pub left: Expr,
    pub op: String,
    pub modifier: String,
    pub right: Expr,
}

/// Expr is a node that evaluates to a value.
#[derive(Clone, Debug)]
pub enum Expr {
    Lit {
        span: Span,
        val: Value,
    },
    Var {
        span: Span,
        name: String,
    },
    /// base.key, including collection operators such as base.@count
    Key {
        span: Span,
        base: Box<Expr>,
        key: String,
        /// written as x.'key', which NSPredicate applies on its own rather than as part of x's key path
        quoted: bool,
    },
    /// base.$key, base.(1 + 1) or any other expression after a dot whose value is read from base as a key path. It never ends with keys of its own, as in base.(x.key), since those are read from base (read_of).
    Read {
        span: Span,
        base: Box<Expr>,
        path: Box<Expr>,
    },
    /// `base["key"]`, `base[0]`, `base[FIRST]`, `base[LAST]`, `base[SIZE]`, `base[c]` or `base[any expression]`
    Index {
        span: Span,
        base: Box<Expr>,
        key: IndexKey,
        /// how many keys at the end of base it is a subscript of: `x.a[0]` is `x.(a[0])` to NSPredicate, so one there and in `x.a[0][1]`, and as many as a %K has in `x.%K[0]`. 0 is all of base, as in `a[0]`, `(x.a)[0]` and `%K[0]`.
        keys: usize,
    },
    Array {
        span: Span,
        elems: Vec<Expr>,
        /// what the list evaluates to, where hold_lists found that out
        held: Option<Box<Value>>,
    },
    Subquery(Box<Subquery>),
    Ternary(Box<Ternary>),
    /// left op right for +, -, *, /, **, UNION, INTERSECT and MINUS (all left-associative, as in NSPredicate), and for ASSIGN, whose left is a Var
    Arith {
        span: Span,
        op: String,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// -x
    Neg {
        span: Span,
        x: Box<Expr>,
    },
    /// an NSExpression function: now(), CAST(x, 'NSNumber'), FUNCTION(x, 'selector'), sum:({1, 2}), add:to:(1, 2)
    Call {
        span: Span,
        name: String,
        args: Vec<Expr>,
    },
    /// a key path that doesn't start at a $variable, such as foo or @invalid
    Bare {
        span: Span,
        name: String,
    },
}

/// IndexKey is what's inside `[ ]`: one of POSITION_WORDS that isn't quoted, a string, a whole number, a key such as c in `x[c]`, which NSPredicate reads as a subscript and not a `[c]` modifier, or any expression that is none of these.
#[derive(Clone, Debug)]
pub enum IndexKey {
    Position(&'static str),
    Str(String),
    Int(i64),
    Bare { span: Span, name: String },
    Expr(Box<Expr>),
}

impl IndexKey {
    // of is an expression as a subscript.
    pub(crate) fn of(e: Expr) -> IndexKey {
        let span = e.span();
        let name = match &e {
            Expr::Lit { val: Value::String(s), .. } if !s.contains('\0') => return IndexKey::Str(s.clone()),
            Expr::Lit { val: Value::Int(n @ 0..), .. } => return IndexKey::Int(*n),
            Expr::Lit { val: Value::Bool(true), .. } => "true",
            Expr::Lit { val: Value::Bool(false), .. } => "false",
            Expr::Lit { val: Value::Null, .. } => "nil",
            Expr::Bare { name, .. } => match (position_word(name), name.strip_prefix('#').unwrap_or(name)) {
                (Some(word), _) => return IndexKey::Position(word),
                _ if is_self(name) => name,
                (_, key) if is_ident(key) => return IndexKey::Bare { span, name: later_key(key) },
                _ => return IndexKey::Expr(Box::new(e)),
            },
            _ => return IndexKey::Expr(Box::new(e)),
        };
        IndexKey::Bare { span, name: name.to_string() }
    }
}

#[derive(Clone, Debug)]
pub struct Subquery {
    pub span: Span,
    pub coll: Expr,
    pub var: String,
    pub pred: Pred,
}

/// Ternary is TERNARY(cond, a, b), where of has a and b: only one of them is evaluated.
#[derive(Clone, Debug)]
pub struct Ternary {
    pub span: Span,
    pub cond: Pred,
    pub of: Vec<Expr>,
}

impl Pred {
    pub fn span(&self) -> Span {
        match self {
            Pred::Compound { span, .. } | Pred::Const { span, .. } => *span,
            Pred::Comparison(c) => c.span,
        }
    }
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Lit { span, .. }
            | Expr::Var { span, .. }
            | Expr::Key { span, .. }
            | Expr::Read { span, .. }
            | Expr::Index { span, .. }
            | Expr::Array { span, .. }
            | Expr::Arith { span, .. }
            | Expr::Neg { span, .. }
            | Expr::Call { span, .. }
            | Expr::Bare { span, .. } => *span,
            Expr::Subquery(s) => s.span,
            Expr::Ternary(t) => t.span,
        }
    }

    // predicate_mut is the predicate that a SUBQUERY or a TERNARY has.
    pub(crate) fn predicate_mut(&mut self) -> Option<&mut Pred> {
        match self {
            Expr::Subquery(s) => Some(&mut s.pred),
            Expr::Ternary(t) => Some(&mut t.cond),
            _ => None,
        }
    }
}

/// ReadBy is x.a[0][1], where a[0][1] is an expression that NSPredicate evaluates on the object, and then reads from x what that gives as a key path.
pub(crate) struct ReadBy<'a> {
    pub(crate) from: &'a Expr,
    pub(crate) by: By<'a>,
    pub(crate) subscripts: Vec<&'a IndexKey>,
}

/// By is what the subscripts of a ReadBy are of.
pub(crate) enum By<'a> {
    Keys(Vec<&'a str>),
    Quoted(&'a str),
    /// SELF
    Object,
    /// a word that isn't a key, such as size or nil
    Word(&'a str),
}

// read_by is the parts of a subscript of the last keys of what it is on, or None for any other expression.
pub(crate) fn read_by(e: &Expr) -> Option<ReadBy<'_>> {
    let (mut from, mut subscripts) = (e, Vec::new());
    let mut count = 0;
    while let Expr::Index { base, key, keys: of @ 1.., .. } = from {
        subscripts.push(key);
        (from, count) = (base, *of);
    }
    subscripts.reverse();
    let mut keys = Vec::new();
    while keys.len() < count {
        // the keys are there, as the parser and the encoding's validator make sure
        let Expr::Key { base, key, quoted, .. } = from else { return None };
        from = base;
        let by = match quoted {
            true => By::Quoted(key),
            _ if is_self(key) => By::Object,
            _ if is_value_word(key) => By::Word(key),
            _ => {
                keys.push(later_key_read(key));
                continue;
            }
        };
        return Some(ReadBy { from, by, subscripts });
    }
    keys.reverse();
    let by = By::Keys(keys);
    (count > 0).then_some(ReadBy { from, by, subscripts })
}

/// Node is any node of the tree, for walking it.
#[derive(Clone, Copy, Debug)]
pub enum Node<'a> {
    Pred(&'a Pred),
    Expr(&'a Expr),
}

impl<'a> Node<'a> {
    pub fn span(&self) -> Span {
        match self {
            Node::Pred(p) => p.span(),
            Node::Expr(e) => e.span(),
        }
    }

    // children calls f on the nodes right below this one, in source order.
    pub(crate) fn children(self, f: &mut dyn FnMut(Node<'a>)) {
        match self {
            Node::Pred(Pred::Compound { subs, .. }) => subs.iter().for_each(|s| f(Node::Pred(s))),
            Node::Pred(Pred::Comparison(c)) => {
                f(Node::Expr(&c.left));
                f(Node::Expr(&c.right));
            }
            Node::Pred(Pred::Const { .. }) => {}
            Node::Expr(e) => match e {
                Expr::Key { base, .. } => f(Node::Expr(base)),
                Expr::Read { base, path, .. } => [base, path].into_iter().for_each(|x| f(Node::Expr(x))),
                Expr::Index { base, key, .. } => {
                    f(Node::Expr(base));
                    if let IndexKey::Expr(e) = key {
                        f(Node::Expr(e));
                    }
                }
                Expr::Array { elems, .. } => elems.iter().for_each(|x| f(Node::Expr(x))),
                Expr::Subquery(s) => {
                    f(Node::Expr(&s.coll));
                    f(Node::Pred(&s.pred));
                }
                Expr::Ternary(t) => {
                    f(Node::Pred(&t.cond));
                    t.of.iter().for_each(|x| f(Node::Expr(x)));
                }
                Expr::Arith { op, left, right, .. } => {
                    // a variable that is assigned isn't read
                    if op != ASSIGN {
                        f(Node::Expr(left));
                    }
                    f(Node::Expr(right));
                }
                Expr::Neg { x, .. } => f(Node::Expr(x)),
                Expr::Call { args, .. } => args.iter().for_each(|x| f(Node::Expr(x))),
                _ => {}
            },
        }
    }
}

/// walk calls f on n and every node below it, parent first, in source order.
pub fn walk<'a>(n: Node<'a>, f: &mut dyn FnMut(Node<'a>)) {
    f(n);
    n.children(&mut |c| walk(c, f));
}

/// Scope is where an expression is among the SUBQUERYs around it.
#[derive(Default)]
pub(crate) struct Scope {
    /// the variables they bind: one binds its variable in its predicate and not in its collection
    pub(crate) bound: Vec<String>,
    /// how many there are, whether it is in the predicate or the collection
    pub(crate) subqueries: usize,
}

// exprs_mut calls f on every expression at or below a predicate, to change it, each after those below it.
pub(crate) fn exprs_mut(p: &mut Pred, scope: &mut Scope, f: &mut dyn FnMut(&mut Expr, &Scope)) {
    match p {
        Pred::Compound { subs, .. } => subs.iter_mut().for_each(|s| exprs_mut(s, scope, f)),
        Pred::Comparison(c) => {
            expr_mut(&mut c.left, scope, f);
            expr_mut(&mut c.right, scope, f);
        }
        Pred::Const { .. } => {}
    }
}

fn expr_mut(e: &mut Expr, scope: &mut Scope, f: &mut dyn FnMut(&mut Expr, &Scope)) {
    match e {
        Expr::Key { base, .. } => expr_mut(base, scope, f),
        Expr::Read { base, path, .. } => [base, path].into_iter().for_each(|x| expr_mut(x, scope, f)),
        Expr::Index { base, key, .. } => {
            expr_mut(base, scope, f);
            if let IndexKey::Expr(e) = key {
                expr_mut(e, scope, f);
                // what a variable became can be a simpler one
                let span = e.span();
                *key = IndexKey::of(std::mem::replace(e, Expr::Lit { span, val: Value::Null }));
            }
        }
        Expr::Array { elems, .. } => elems.iter_mut().for_each(|x| expr_mut(x, scope, f)),
        Expr::Subquery(s) => {
            scope.subqueries += 1;
            expr_mut(&mut s.coll, scope, f);
            scope.bound.push(s.var.clone());
            exprs_mut(&mut s.pred, scope, f);
            scope.bound.pop();
            scope.subqueries -= 1;
        }
        Expr::Ternary(t) => {
            exprs_mut(&mut t.cond, scope, f);
            t.of.iter_mut().for_each(|x| expr_mut(x, scope, f));
        }
        Expr::Arith { op, left, right, .. } => {
            if op != ASSIGN {
                expr_mut(left, scope, f);
            }
            expr_mut(right, scope, f);
        }
        Expr::Neg { x, .. } => expr_mut(x, scope, f),
        Expr::Call { args, .. } => args.iter_mut().for_each(|x| expr_mut(x, scope, f)),
        Expr::Lit { .. } | Expr::Var { .. } | Expr::Bare { .. } => {}
    }
    f(e, scope);
}

/*
hold_lists gives the lists of constants in a tree their values, so that evaluating them, however often, doesn't copy the constants. Of nested lists only the outermost holds one, so each constant is held once.

A list with a collection among its constants, which only an argument can be, holds nothing: in memory a collection can be many times as large as the text a predicate is remembered by.
*/
pub(crate) fn hold_lists(p: &mut Pred) {
    exprs_mut(p, &mut Scope::default(), &mut |e, _| {
        let Expr::Array { elems, held, .. } = e else { return };
        let constant = elems.iter().all(|x| match x {
            Expr::Lit { val, .. } => !matches!(val, Value::Array(_) | Value::Dictionary(_) | Value::Set(_)),
            // the lists inside come first, and hold their values if they are constants
            Expr::Array { held, .. } => held.is_some(),
            _ => false,
        });
        *held = constant.then(|| {
            let values = elems.iter_mut().map(|x| match x {
                Expr::Lit { val, .. } => val.clone(),
                Expr::Array { held, .. } => *held.take().expect("a list of constants holds its value"),
                _ => unreachable!("only constants are here"),
            });
            Box::new(Value::Array(values.collect()))
        });
    });
}

/// is_least says whether a number, without its minus sign, has the digits of the least integer.
pub(crate) fn is_least(number: &str) -> bool {
    number.trim_start_matches('0') == "9223372036854775808"
}

// negated is the constant NSPredicate makes of a minus sign before the constant v while it parses, where it makes one.
pub(crate) fn negated(v: &Value) -> Option<Value> {
    match v {
        Value::Int(v) => Some(Value::Int(v.wrapping_neg())),
        // NSPredicate negates a constant 0.0 to 0, not -0
        Value::Real(v) => Some(Value::Real(if *v == 0.0 { 0.0 } else { -v })),
        _ => None,
    }
}

/// PredicateParseResult is a format string and the tree it parses to, to read or to evaluate once. NSPredicate is the predicate to keep.
#[derive(Debug)]
pub struct PredicateParseResult {
    format: String,
    pub(crate) root: Pred,
    /// where NSPredicate stops reading (a non-ASCII character after a value)
    pub(crate) truncated: Option<usize>,
    /// which of the arguments filled a %K
    pub(crate) key_arguments: Vec<usize>,
    /// where the %@ are that a null filled
    pub(crate) nulls: Vec<usize>,
}

impl PredicateParseResult {
    /// The warnings that the predicate has when it is compiled from this for the default release, such as bare-word.
    pub fn warnings(&self) -> Vec<Warning> {
        let mut warnings = Vec::new();
        bare_words(&self.root, &mut warnings);
        warnings
    }
}

impl PredicateParseResult {
    /// format returns the format string the predicate was parsed from.
    pub fn format(&self) -> &str {
        &self.format
    }

    /// root is the parse tree, for tools that read it (see the ast module).
    #[doc(hidden)]
    pub fn root(&self) -> &Pred {
        &self.root
    }

    /// truncated is where NSPredicate stops reading the format string, at a non-ASCII character after a value or a NUL, in Unicode scalar values from 0.
    #[doc(hidden)]
    pub fn truncated(&self) -> Option<usize> {
        self.truncated
    }
}

/// comp_op is the operator a comparison written with s has in the tree.
pub(crate) fn comp_op(s: &str) -> Option<&'static str> {
    Some(match s.to_ascii_uppercase().as_str() {
        "==" | "=" => "==",
        "!=" | "<>" => "!=",
        "<" => "<",
        "<=" | "=<" => "<=",
        ">" => ">",
        ">=" | "=>" => ">=",
        "BEGINSWITH" => "BEGINSWITH",
        "ENDSWITH" => "ENDSWITH",
        "CONTAINS" => "CONTAINS",
        "LIKE" => "LIKE",
        "MATCHES" => "MATCHES",
        "IN" => "IN",
        "BETWEEN" => "BETWEEN",
        UTI_EQUALS => UTI_EQUALS,
        _ => return None,
    })
}

/// KNOWN_FUNCTIONS are NSExpression's built-in functions (Apple's NSExpression documentation), besides CAST and FUNCTION.
const KNOWN_FUNCTIONS: &[&str] = &[
    "now",
    "random",
    "randomn:",
    "sum:",
    "count:",
    "min:",
    "max:",
    "average:",
    "median:",
    "mode:",
    "stddev:",
    "add:to:",
    "from:subtract:",
    "multiply:by:",
    "divide:by:",
    "modulus:by:",
    "sqrt:",
    "log:",
    "ln:",
    "raise:toPower:",
    "exp:",
    "floor:",
    "ceiling:",
    "abs:",
    "trunc:",
    "uppercase:",
    "lowercase:",
    "bitwiseAnd:with:",
    "bitwiseOr:with:",
    "bitwiseXor:with:",
    "leftshift:by:",
    "rightshift:by:",
    "onesComplement:",
    "noindex:",
    "distanceToLocation:fromLocation:",
    "length:",
    "distinct:",
    "canonical:",
    CAST_CALL,
    SUBSCRIPT,
];

/// UTI_EQUALS is the operator that compares the names of two types without case.
pub(crate) const UTI_EQUALS: &str = "UTI-EQUALS";

/// CAST_CALL is the function that CAST is. Written by this name it is one as it stands, also of a constant, where NSPredicate makes a constant of a CAST while it parses.
pub(crate) const CAST_CALL: &str = "castObject:toType:";

/// SET_OPERATORS are the operators between two sets.
pub(crate) const SET_OPERATORS: [&str; 3] = ["UNION", "INTERSECT", "MINUS"];

/// set_operator is where SET_OPERATORS has a word, in any case.
#[inline(never)]
pub(crate) fn set_operator(word: &str) -> Option<usize> {
    SET_OPERATORS.iter().position(|op| word.eq_ignore_ascii_case(op))
}

/// ARITHMETIC are the operators of an expression, from those that bind loosest to those that bind tightest.
pub(crate) const ARITHMETIC: [&[&str]; 4] = [&["+", "-"], &["*", "/"], &["**"], &SET_OPERATORS];

/// ASSIGN gives a variable the value on its right, for what is evaluated after it.
pub(crate) const ASSIGN: &str = ":=";

/// BITWISE are the operators between the bits of two numbers, which all bind as loose as each other and looser than ARITHMETIC, with the functions that NSPredicate makes of them.
pub(crate) const BITWISE: [(&str, &str); 5] = [
    ("&", "bitwiseAnd:with:"),
    ("|", "bitwiseOr:with:"),
    ("^", "bitwiseXor:with:"),
    ("<<", "leftshift:by:"),
    (">>", "rightshift:by:"),
];

// PREDICATE_WORDS are what only a predicate has, besides the operators that compare.
const PREDICATE_WORDS: [&str; 12] = ["AND", "OR", "NOT", "&&", "||", "!", "TRUEPREDICATE", "FALSEPREDICATE", "ANY", "SOME", "ALL", "NONE"];

struct Parser {
    toks: Vec<Token>,
    i: usize,
    /// the level of MAX_PREDICATE_NESTING reached: the levels of the nodes around the one being parsed, plus the height of what is parsed of it so far
    depth: usize,
    /// for each token whether it is a ( with a predicate in it, once that was asked (opens_predicate)
    predicates: Vec<bool>,
    any_cast: bool,
    /// where the ANYKEY is that a comparison takes (parse_comparison)
    any_key: Option<usize>,
}

type R<T> = Result<T, PredicateParseError>;

/// parse_predicate parses a predicate's format string, which has no format arguments, as the newest release does.
pub fn parse_predicate(format: &str) -> R<PredicateParseResult> {
    parse_predicate_with_arguments(format, &[])
}

/// parse_predicate_with_arguments parses a predicate's format string with its arguments: each %K takes the next as a key path, which a string is too, each %@ as a constant.
pub fn parse_predicate_with_arguments(format: &str, arguments: &[PredicateArgument]) -> R<PredicateParseResult> {
    parse_with(format, arguments, false, latest_stable())
}

/*
parse_with parses a format as a release reads its words. any_cast is taking a constant that CAST can't cast, and ANYKEY anywhere, as a canonical format can have.

Where UNION, TERNARY or UTI-EQUALS isn't reserved yet, a format with that operator has a syntax error. If the newest release parses it, that tree is given for before_evaluating to refuse, as one that the release doesn't parse. This is done once and at the top, so no nesting makes it take longer than twice as long.
*/
pub(crate) fn parse_with(format: &str, arguments: &[PredicateArgument], any_cast: bool, release: Release) -> R<PredicateParseResult> {
    let e = match parse_as(format, arguments, any_cast, release.version()) {
        Err(e) if UTI_OPERATORS.on(release.version()) => e,
        parsed => return parsed,
    };
    let newest = parse_as(format, arguments, any_cast, latest_stable().version());
    newest.ok().filter(|p| before_evaluating(&p.root, format, release, &mut Vec::new()).is_err()).ok_or(e)
}

fn parse_as(format: &str, arguments: &[PredicateArgument], any_cast: bool, version: [u32; 3]) -> R<PredicateParseResult> {
    let rs: Vec<char> = format.chars().collect();
    let (toks, truncated) = lex(&rs, arguments, version)?;
    let mut p = Parser {
        toks,
        i: 0,
        depth: 0,
        predicates: Vec::new(),
        any_cast,
        any_key: None,
    };
    let root = p.parse_or()?;
    let specifiers = p.toks.iter().filter(|t| matches!(t.kind, Kind::ArgKey | Kind::ArgValue));
    let key_arguments = specifiers.enumerate().filter(|(_, t)| t.kind == Kind::ArgKey).map(|(i, _)| i).collect();
    let t = p.peek().clone();
    if t.kind != Kind::Eof {
        return Err(syntax_err!(t.pos, "expected-end", "found" => t));
    }
    let nulls = p.toks.iter().filter(|t| t.kind == Kind::ArgValue && t.val.is_nil()).map(|t| t.pos).collect();
    Ok(PredicateParseResult {
        format: format.to_string(),
        root,
        truncated,
        key_arguments,
        nulls,
    })
}

// bare_word is a word that stands alone, in upper case too, as a key.
#[inline(never)]
fn bare_word(t: Token, up: &str) -> R<Expr> {
    let span = Span { start: t.pos, end: t.end };
    if up == "CAST" || up == "FUNCTION" || t.text.contains(':') {
        return Err(syntax_err!(t.pos, "needs-arguments", "name" => t.text));
    }
    if comp_op(&t.text).is_some() || is_keyword(&t) {
        return Err(syntax_err!(t.pos, "keyword-not-value", "found" => t));
    }
    Ok(Expr::Bare { span, name: t.text })
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.toks[self.i]
    }

    fn next(&mut self) -> Token {
        let t = self.toks[self.i].clone();
        self.i += 1;
        t
    }

    fn prev_end(&self) -> usize {
        self.toks[self.i - 1].end
    }

    /*
    nested runs f cost levels deeper (deeper). After it the depth is the level f's node reached, its height on top of where it started, so a node built on it (a key, an operator) goes higher still; when f fails, the depth is back where it was.

    Each parse function leaves the depth at its start plus the height of what it built. Siblings (the sides of a comparison or of an operator, clauses, arguments, items of a list, a SUBQUERY's collection and predicate) each start where their parent does, and the parent ends at the highest of them (siblings).
    */
    fn nested<T>(&mut self, t: &Token, cost: usize, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        let depth = self.depth;
        self.deeper(t, cost)?;
        let r = f(self);
        if r.is_err() {
            self.depth = depth;
        }
        r
    }

    // sibling ends a sibling: top becomes the highest depth a sibling reached, and the depth is back at base for the next one. It isn't a wrapper around the parse, which would take more stack per level.
    fn sibling(&mut self, base: usize, top: &mut usize) {
        *top = (*top).max(self.depth);
        self.depth = base;
    }

    // deeper takes cost levels of MAX_PREDICATE_NESTING at the token t, failing there when that goes past it.
    fn deeper(&mut self, t: &Token, cost: usize) -> R<()> {
        if self.depth + cost > MAX_PREDICATE_NESTING {
            return Err(syntax_err!(t.pos, "nesting-too-deep", "max" => MAX_PREDICATE_NESTING));
        }
        self.depth += cost;
        Ok(())
    }

    /*
    unwritten takes the levels of the parentheses that the canonical format has around an expression, where the format has none: d.-$k is d.(-$k) there, and 1 + $v := 2 is 1 + ($v := 2). So decoding counts no more levels than parsing did, and the canonical format can be parsed again.

    at is the token that the expression starts with. If that is a parenthesis and the expression needs any, it is in them already.
    */
    fn unwritten(&mut self, t: &Token, at: usize, levels: usize) -> R<()> {
        if self.toks[at].kind == Kind::LParen {
            return Ok(());
        }
        self.deeper(t, levels)
    }

    fn is_word(t: &Token, words: &[&str]) -> bool {
        t.kind == Kind::Word && !t.esc && words.iter().any(|w| t.text.eq_ignore_ascii_case(w))
    }

    fn is_op(t: &Token, ops: &[&str]) -> bool {
        t.kind == Kind::Op && ops.contains(&t.text.as_str())
    }

    fn parse_or(&mut self) -> R<Pred> {
        self.parse_junction("OR", "||", Self::parse_and)
    }

    fn parse_and(&mut self) -> R<Pred> {
        self.parse_junction("AND", "&&", Self::parse_not)
    }

    fn parse_junction(&mut self, word: &'static str, op: &str, sub: fn(&mut Self) -> R<Pred>) -> R<Pred> {
        let start = self.peek().pos;
        let (base, mut top) = (self.depth, self.depth);
        let first = sub(self)?;
        self.sibling(base, &mut top);
        let mut subs = vec![first];
        loop {
            let t = self.peek();
            if Self::is_word(t, &[word]) || (t.kind == Kind::Op && t.text == op) {
                self.next();
                subs.push(sub(self)?);
                self.sibling(base, &mut top);
                continue;
            }
            break;
        }
        self.depth = top;
        if subs.len() == 1 {
            return Ok(subs.pop().unwrap());
        }
        Ok(Pred::Compound {
            span: Span { start, end: self.prev_end() },
            op: word,
            subs,
        })
    }

    fn parse_not(&mut self) -> R<Pred> {
        let t = self.peek().clone();
        if Self::is_word(&t, &["NOT"]) || (t.kind == Kind::Op && t.text == "!") {
            self.next();
            let sub = self.nested(&t, 1, Self::parse_not)?;
            return Ok(Pred::Compound {
                span: Span { start: t.pos, end: self.prev_end() },
                op: "NOT",
                subs: vec![sub],
            });
        }
        self.parse_primary()
    }

    /*
    parse_primary parses a parenthesized predicate, a constant or a comparison.

    A ( can also open an expression, as in (1 + 2) == 3. Which of the two it is, is known from what is in it (opens_predicate), since reading it both ways would take twice as long for each one inside another.
    */
    fn parse_primary(&mut self) -> R<Pred> {
        let t = self.peek().clone();
        if t.kind == Kind::LParen {
            if self.opens_predicate(self.i) {
                return self.nested(&t, 1, |p| p.parse_group(&t));
            }
            let at = self.i;
            let r = self.parse_comparison();
            return r.map_err(|e| match &e.args[..] {
                // what follows a value in the first ( of a predicate can be an operator too
                [(_, open), _] if e.code == "unclosed-parenthesis" && self.toks[at..].iter().take_while(|t| t.kind == Kind::LParen).any(|t| (t.pos + 1).to_string() == *open) => {
                    syntax_err!(e.position, "expected-comparison-operator", "found" => self.toks[self.i - 1])
                }
                _ => e,
            });
        }
        if Self::is_word(&t, &["TRUEPREDICATE", "FALSEPREDICATE"]) {
            self.next();
            return Ok(Pred::Const {
                span: Span { start: t.pos, end: t.end },
                val: t.text.eq_ignore_ascii_case("TRUEPREDICATE"),
            });
        }
        self.parse_comparison()
    }

    // opens_predicate says whether the ( at a token has a predicate in it: there is an operator or a word of one in it, or in a ( in it, and not only in a call, a list or a subscript.
    fn opens_predicate(&mut self, at: usize) -> bool {
        if self.predicates.is_empty() {
            self.predicates = vec![false; self.toks.len()];
            // the tokens of the ( around, and None for what else can be around, and each ( with the one that it is in
            let (mut around, mut inside) = (Vec::new(), Vec::new());
            let mut after_name = false;
            for (i, t) in self.toks.iter().enumerate() {
                let outer = around.last().copied().flatten();
                let word = t.kind == Kind::Word && !t.esc;
                let found = (word || t.kind == Kind::Op) && (PREDICATE_WORDS.iter().any(|w| t.text.eq_ignore_ascii_case(w)) || comp_op(&t.text).is_some());
                match (t.kind, outer) {
                    (Kind::LParen, _) if !after_name => {
                        around.push(Some(i));
                        inside.extend(outer.map(|outer| (i, outer)));
                    }
                    (Kind::LParen | Kind::LBrace | Kind::LBracket, _) => around.push(None),
                    (Kind::RParen | Kind::RBrace | Kind::RBracket, _) => _ = around.pop(),
                    (_, Some(outer)) if found => self.predicates[outer] = true,
                    _ => {}
                }
                after_name = t.kind == Kind::Word && !found && (t.esc || set_operator(&t.text).is_none());
            }
            for (i, outer) in inside.into_iter().rev() {
                self.predicates[outer] |= self.predicates[i];
            }
        }
        self.predicates[at]
    }

    fn parse_group(&mut self, open: &Token) -> R<Pred> {
        self.next();
        let inner = self.parse_or()?;
        let c = self.next();
        if c.kind != Kind::RParen {
            return Err(syntax_err!(c.pos, "unclosed-parenthesis", "open" => open.pos + 1, "found" => c));
        }
        Ok(inner)
    }

    fn parse_comparison(&mut self) -> R<Pred> {
        let start = self.peek().pos;
        let mut qual = String::new();
        let t = self.peek().clone();
        if Self::is_word(&t, &["ANY", "SOME", "ALL", "NONE"]) {
            self.next();
            qual = t.text.to_ascii_uppercase();
            if qual == "SOME" {
                qual = "ANY".into();
            }
        }
        // NSPredicate reads ANYKEY only right before an operator, but not before BETWEEN, nor before ==[c] and the like
        if let Some([op, next]) = self.toks.get(self.i + 1..self.i + 3) {
            if comp_op(&op.text).is_some_and(|op| op != "BETWEEN") && (op.kind == Kind::Word || next.kind != Kind::LBracket) {
                self.any_key = Some(self.i);
            }
        }
        let (base, mut top) = (self.depth, self.depth);
        let left = self.parse_expr()?;
        self.sibling(base, &mut top);
        let t = self.next();
        let op = if t.kind == Kind::Op || (t.kind == Kind::Word && !t.esc) { comp_op(&t.text) } else { None };
        let Some(op) = op else {
            return Err(syntax_err!(t.pos, "expected-comparison-operator", "found" => t));
        };
        let mut modifier = String::new();
        // any word in brackets after the operator is a modifier: NSPredicate takes c, d and n from it and ignores other letters (BETWEEN takes none)
        if op != "BETWEEN"
            && self.peek().kind == Kind::LBracket
            && self.toks[self.i + 1].kind == Kind::Word
            && self.toks[self.i + 2].kind == Kind::RBracket
            && !is_reserved(&self.toks[self.i + 1].text)
            && !self.toks[self.i + 1].text.contains(':')
        {
            // NSPredicate raises an exception while it parses
            if op == UTI_EQUALS {
                return Err(syntax_err!(self.peek().pos, "operator-takes-no-options", "op" => op));
            }
            modifier = self.toks[self.i + 1].text.to_ascii_lowercase();
            self.i += 3;
        }
        let right = self.parse_expr()?;
        self.sibling(base, &mut top);
        self.depth = top;
        Ok(Pred::Comparison(Box::new(Comparison {
            span: Span { start, end: self.prev_end() },
            qual,
            left,
            op: op.into(),
            modifier,
            right,
        })))
    }

    // parse_expr parses an expression: those of BITWISE bind loosest, then + and -, then * and /, then **, then UNION, INTERSECT and MINUS, then the value with its key paths and subscripts.
    fn parse_expr(&mut self) -> R<Expr> {
        self.parse_binary(0)
    }

    // parse_binary parses values and the operators between them that bind at least as tight as a level: 0 is BITWISE, and the others are those of ARITHMETIC.
    fn parse_binary(&mut self, loosest: usize) -> R<Expr> {
        // each operator is a node on top of its two sides, one level higher than the higher of them, or three for a function
        let base = self.depth;
        let mut left = self.parse_postfix()?;
        loop {
            let t = self.peek();
            let bitwise = BITWISE.iter().find(|(op, _)| loosest == 0 && Self::is_op(t, &[op]));
            let binds = |ops: &[&str]| Self::is_op(t, ops) || Self::is_word(t, ops);
            let Some(level) = bitwise.map(|_| 0).or_else(|| (loosest.max(1)..=ARITHMETIC.len()).find(|&level| binds(ARITHMETIC[level - 1]))) else {
                return Ok(left);
            };
            let t = self.next();
            let mut top = base;
            self.sibling(base, &mut top);
            let op = t.text.to_ascii_uppercase();
            let at = self.i;
            let right = self.parse_binary(level + 1)?;
            // the sides of a bitwise operator are the arguments of a function
            let levels = if level == 0 { 0 } else { looser_than(level, &right) };
            self.unwritten(&t, at, levels)?;
            self.sibling(base, &mut top);
            self.depth = top;
            self.deeper(&t, if level == 0 { 3 } else { 1 })?;
            let span = Span {
                start: left.span().start,
                end: self.prev_end(),
            };
            left = match bitwise {
                Some((_, name)) => Expr::Call {
                    span,
                    name: name.to_string(),
                    args: vec![left, right],
                },
                None => Expr::Arith {
                    span,
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
            };
        }
    }

    // parse_signed parses a value with its unary minus or ~. As in NSPredicate, a minus binds to the value before its key paths and subscripts: -x[1] is (-x)[1].
    fn parse_signed(&mut self) -> R<Expr> {
        let t = self.peek().clone();
        if Self::is_op(&t, &["~"]) {
            self.next();
            let x = self.nested(&t, 3, Self::parse_signed)?;
            return Ok(Expr::Call {
                span: Span { start: t.pos, end: self.prev_end() },
                name: "onesComplement:".to_string(),
                args: vec![x],
            });
        }
        if Self::is_op(&t, &["-"]) {
            self.next();
            let at = self.i;
            let x = self.nested(&t, 2, Self::parse_signed)?;
            self.unwritten(&t, at, whole_parentheses(&x))?;
            let span = Span { start: t.pos, end: self.prev_end() };
            let constant = match &x {
                // the digits of the least integer don't fit without the minus sign
                Expr::Lit { val: Value::Real(_), .. } if self.ends_with_least() => Some(Value::Int(i64::MIN)),
                Expr::Lit { val, .. } => negated(val),
                _ => None,
            };
            return Ok(match constant {
                Some(val) => Expr::Lit { span, val },
                None => Expr::Neg { span, x: Box::new(x) },
            });
        }
        self.parse_atom()
    }

    // ends_with_least says whether what was parsed last is 9223372036854775808, parentheses aside.
    fn ends_with_least(&self) -> bool {
        let last = self.toks[..self.i].iter().rev().find(|t| t.kind != Kind::RParen);
        last.is_some_and(|t| t.kind == Kind::Number && is_least(&t.text))
    }

    // next_key is the next token, where a key goes: a string argument is the string written out, unless it has a NUL, which can't be written.
    fn next_key(&mut self) -> Token {
        let mut k = self.next();
        match &k.val {
            Value::String(s) if k.kind == Kind::ArgValue && !s.contains('\0') => {
                k.text = s.clone();
                k.kind = Kind::Str;
            }
            _ => {}
        }
        k
    }

    #[inline(never)]
    fn parse_postfix(&mut self) -> R<Expr> {
        let depth = self.depth;
        // each key and subscript is a node one level higher than the one it is on
        let mut base = self.parse_signed()?;
        let start = base.span().start;
        // how many keys at the end of base a subscript that follows is of
        let mut keys = 0;
        loop {
            match self.peek().kind {
                Kind::Dot => {
                    let dot = self.next();
                    self.deeper(&dot, 1)?;
                    let k = self.next_key();
                    keys = 1;
                    let key = match k.kind {
                        _ if self.starts_path(&dot, &k)? => {
                            self.i -= 1;
                            // its levels are beside those of the keys before it
                            let top = std::mem::replace(&mut self.depth, depth);
                            let path = self.nested(&dot, 1, |p| p.parse_path(&dot))?;
                            self.depth = top.max(self.depth);
                            let span = Span { start, end: self.prev_end() };
                            base = self.read_of(&dot, span, base, path)?;
                            continue;
                        }
                        // x.#SELF is the key SELF, and x.SELF reads what SELF is from x
                        Kind::Word if k.esc => later_key(&k.text),
                        Kind::Word => k.text.clone(),
                        Kind::AtWord => format!("@{}", k.name),
                        // x.'key' is the key on its own, not part of x's key path: x.@count.'k' reads k from the count
                        Kind::Str => k.text.clone(),
                        // x.%K reads its argument's key path on x: x.%K with a.b is x.a.b
                        Kind::ArgKey => {
                            for (n, key) in k.arg.split('.').enumerate() {
                                if n > 0 {
                                    self.deeper(&k, 1)?;
                                }
                                keys = n + 1;
                                base = Expr::Key {
                                    span: Span { start, end: k.end },
                                    base: Box::new(base),
                                    key: later_key(key),
                                    quoted: false,
                                };
                            }
                            continue;
                        }
                        _ => return Err(syntax_err!(k.pos, "expected-key", "found" => k)),
                    };
                    base = Expr::Key {
                        span: Span { start, end: k.end },
                        base: Box::new(base),
                        key,
                        quoted: k.kind == Kind::Str,
                    };
                }
                Kind::LBracket => base = self.parse_subscript(base, start, keys, depth)?,
                _ => return Ok(base),
            }
        }
    }

    // starts_path says whether the token k after a dot starts an expression whose value is a key path, and isn't a key as such. It fails for what NSPredicate doesn't take there.
    fn starts_path(&self, dot: &Token, k: &Token) -> R<bool> {
        let is_call = k.kind == Kind::Word && (k.text.contains(':') || self.peek().kind == Kind::LParen);
        match k.kind {
            Kind::Word if is_keyword(k) && !(is_call && Self::is_word(k, &["CAST", "FUNCTION", "SUBQUERY", "TERNARY"])) => {}
            Kind::Word => return Ok(is_call),
            Kind::Str | Kind::AtWord | Kind::ArgKey => return Ok(false),
            Kind::Var | Kind::LParen | Kind::LBrace | Kind::ArgValue => return Ok(true),
            Kind::Op if matches!(k.text.as_str(), "-" | "~") => return Ok(true),
            // x.5 is x and the number .5, and x..5 and x. 5 read a number from x
            Kind::Number if k.pos > dot.end || k.text.starts_with('.') => return Ok(true),
            _ => {}
        }
        // a dot after a number is taken for the number's own, unless there is a word after it
        match self.toks[..self.i].iter().rfind(|t| t.end == dot.pos && t.kind == Kind::Number) {
            Some(number) if k.kind != Kind::Word || k.pos > dot.end => Err(syntax_err!(number.pos, "number-trailing-dot")),
            _ => Err(syntax_err!(k.pos, "expected-key", "found" => k)),
        }
    }

    // parse_path is an expression after a dot, with its subscripts: x.$a[0].b reads $a[0] from x, and then b.
    fn parse_path(&mut self, dot: &Token) -> R<Expr> {
        let depth = self.depth;
        let at = self.i;
        let mut path = self.parse_signed()?;
        let start = path.span().start;
        let mut whole = true;
        while self.peek().kind == Kind::LBracket {
            path = self.parse_subscript(path, start, 0, depth)?;
            whole = false;
        }
        if whole {
            self.unwritten(dot, at, path_parentheses(&path))?;
        } else {
            self.deeper(dot, path_parentheses(&path))?;
        }
        Ok(path)
    }

    // read_of is what reads a path from base. NSPredicate takes only the keys that a path ends with, wherever they are read from: x.(a.b) and x.($c.a.b) are x.a.b.
    fn read_of(&mut self, dot: &Token, span: Span, base: Expr, path: Expr) -> R<Expr> {
        let (_, names) = chain(&path);
        let mut e = base;
        for (n, name) in names.iter().enumerate() {
            if n > 0 {
                self.deeper(dot, 1)?;
            }
            e = Expr::Key {
                span,
                base: Box::new(e),
                key: later_key(name),
                quoted: false,
            };
        }
        if !names.is_empty() {
            return Ok(e);
        }
        let (base, path) = (Box::new(e), Box::new(path));
        Ok(Expr::Read { span, base, path })
    }

    // parse_subscript is a subscript of that many keys at the end of base, which starts at start. depth is where base is.
    fn parse_subscript(&mut self, base: Expr, start: usize, keys: usize, depth: usize) -> R<Expr> {
        let open = self.next();
        self.deeper(&open, 1)?;
        let k = self.next_key();
        let key = match k.kind {
            _ if k.kind == Kind::Eof || self.peek().kind != Kind::RBracket => None,
            Kind::Str => Some(IndexKey::Str(k.text.clone())),
            Kind::Number => match parse_number(&k.text) {
                Some(Value::Int(n)) => Some(IndexKey::Int(n)),
                _ => None,
            },
            Kind::ArgValue => match k.val {
                Value::Int(n @ 0..) => Some(IndexKey::Int(n)),
                _ => None,
            },
            Kind::Word if !k.text.contains(':') && !is_keyword(&k) => Some(match position_word(&k.text).filter(|_| !k.esc) {
                Some(position) => IndexKey::Position(position),
                None => IndexKey::Bare {
                    span: Span { start: k.pos, end: k.end },
                    // the # tells the key self from SELF and true from the constant, as after a dot
                    name: if k.esc { later_key(&k.text) } else { k.text.clone() },
                },
            }),
            _ => None,
        };
        let key = match key {
            Some(key) => key,
            // it starts where the first of the keys and subscripts does
            None => {
                self.i -= 1;
                let top = std::mem::replace(&mut self.depth, depth);
                let e = self.nested(&open, 3, Self::parse_expr)?;
                self.depth = top.max(self.depth);
                IndexKey::of(e)
            }
        };
        let c = self.next();
        if c.kind != Kind::RBracket {
            return Err(syntax_err!(c.pos, "unclosed-subscript", "found" => c));
        }
        Ok(Expr::Index {
            span: Span { start, end: self.prev_end() },
            base: Box::new(base),
            key,
            keys,
        })
    }

    fn parse_atom(&mut self) -> R<Expr> {
        let t = self.next();
        let span = Span { start: t.pos, end: t.end };
        match t.kind {
            Kind::Str if t.nil_s => Ok(Expr::Lit { span, val: Value::Null }),
            Kind::Str => Ok(Expr::Lit { span, val: Value::String(t.text) }),
            Kind::Number => match parse_number(&t.text) {
                Some(v) => Ok(Expr::Lit { span, val: v }),
                None => Err(syntax_err!(t.pos, "not-a-number", "text" => t.text)),
            },
            // %K with a.b is the key path a.b
            Kind::ArgKey => self.argument_path(&t),
            Kind::ArgValue => Ok(Expr::Lit { span, val: t.val }),
            Kind::Var => {
                let var = Expr::Var { span, name: t.name.clone() };
                if !Self::is_op(self.peek(), &[ASSIGN]) {
                    return Ok(var);
                }
                self.next();
                // all that follows is assigned, up to the end of the expression
                let right = self.nested(&t, ASSIGN_LEVELS, Self::parse_expr)?;
                Ok(Expr::Arith {
                    span: Span { start: t.pos, end: self.prev_end() },
                    op: ASSIGN.to_string(),
                    left: Box::new(var),
                    right: Box::new(right),
                })
            }
            // @ count is @count to NSPredicate
            Kind::AtWord => Ok(Expr::Bare { span, name: format!("@{}", t.name) }),
            Kind::LParen => {
                let inner = self.nested(&t, 2, Self::parse_expr)?;
                let c = self.next();
                if c.kind != Kind::RParen {
                    return Err(syntax_err!(c.pos, "unclosed-parenthesis", "open" => t.pos + 1, "found" => c));
                }
                Ok(inner)
            }
            Kind::LBrace => {
                let mut elems = Vec::new();
                let (base, mut top) = (self.depth, self.depth);
                if self.peek().kind != Kind::RBrace {
                    loop {
                        elems.push(self.nested(&t, 2, Self::parse_expr)?);
                        self.sibling(base, &mut top);
                        if self.peek().kind == Kind::Comma {
                            self.next();
                            continue;
                        }
                        break;
                    }
                }
                self.depth = top;
                let c = self.next();
                if c.kind != Kind::RBrace {
                    return Err(syntax_err!(c.pos, "unclosed-list", "found" => c));
                }
                Ok(Expr::Array {
                    span: Span { start: t.pos, end: self.prev_end() },
                    elems,
                    held: None,
                })
            }
            Kind::Word if t.esc && self.peek().kind == Kind::LParen => self.parse_call(&t),
            Kind::Word if t.esc && t.text.contains(':') => Err(syntax_err!(t.pos, "needs-arguments", "name" => t.text)),
            Kind::Word if t.esc => Ok(Expr::Bare { span, name: format!("#{}", t.text) }),
            Kind::Word => {
                let up = t.text.to_ascii_uppercase();
                match up.as_str() {
                    "ANYKEY" if self.any_cast || self.any_key == Some(self.i - 1) => return Ok(any_key(span)),
                    "TRUE" | "YES" => return Ok(Expr::Lit { span, val: Value::Bool(true) }),
                    "FALSE" | "NO" => return Ok(Expr::Lit { span, val: Value::Bool(false) }),
                    "NULL" | "NIL" => return Ok(Expr::Lit { span, val: Value::Null }),
                    "SUBQUERY" => return self.parse_subquery(&t),
                    _ => {}
                }
                if self.peek().kind == Kind::LParen {
                    if up == "TERNARY" {
                        return self.parse_ternary(&t);
                    }
                    return self.parse_call(&t);
                }
                bare_word(t, &up)
            }
            _ => Err(syntax_err!(t.pos, "expected-value", "found" => t)),
        }
    }

    // argument_path is the key path that a %K gives.
    #[inline(never)]
    fn argument_path(&mut self, t: &Token) -> R<Expr> {
        let span = Span { start: t.pos, end: t.end };
        let mut keys = t.arg.split('.');
        let mut e = Expr::Bare {
            span,
            name: first_key(keys.next().unwrap_or_default()),
        };
        // each key takes a level of MAX_PREDICATE_NESTING, as a key path written out does
        for key in keys {
            self.deeper(t, 1)?;
            e = Expr::Key {
                span,
                base: Box::new(e),
                key: later_key(key),
                quoted: false,
            };
        }
        Ok(e)
    }

    // parse_arguments parses the arguments of a call, up to the parenthesis that ends it.
    fn parse_arguments(&mut self, name: &Token) -> R<Vec<Expr>> {
        let mut args = Vec::new();
        let (base, mut top) = (self.depth, self.depth);
        if self.peek().kind != Kind::RParen {
            loop {
                args.push(self.nested(name, 3, Self::parse_expr)?);
                self.sibling(base, &mut top);
                if self.peek().kind == Kind::Comma {
                    self.next();
                    continue;
                }
                break;
            }
        }
        self.depth = top;
        let c = self.next();
        if c.kind != Kind::RParen {
            return Err(syntax_err!(c.pos, "unclosed-call", "name" => name.text, "found" => c));
        }
        Ok(args)
    }

    fn parse_call(&mut self, name: &Token) -> R<Expr> {
        self.next();
        let mut args = self.parse_arguments(name)?;
        let up = name.text.to_ascii_uppercase();
        let mut fname = name.text.clone();
        // NSPredicate reads name(x) as the function name: with one argument, such as sum({1, 2}) or modulus:by(1)
        if up != "CAST" && up != "FUNCTION" && !fname.ends_with(':') && args.len() == 1 {
            fname.push(':');
        }
        let fname = if up == "CAST" || up == "FUNCTION" { up } else { fname };
        check_call(&fname, &args, name.pos)?;
        // objectFrom:withIndex:(x, y) is (x)[y]
        if fname == SUBSCRIPT {
            let span = Span {
                start: name.pos,
                end: self.prev_end(),
            };
            let (key, base) = (args.remove(1), Box::new(args.remove(0)));
            return Ok(Expr::Index {
                span,
                base,
                key: IndexKey::of(key),
                keys: 0,
            });
        }
        // a whole number past 64 bits is an NSDecimalNumber, whose digits a string has here, as a real hasn't. One with a minus sign is a real.
        if fname == "CAST" && matches!(crate::foundation::eval::cast_target(&args), Some("NSDecimalNumber" | "NSString")) {
            if let Expr::Lit { val: val @ Value::Real(_), span } = &mut args[0] {
                let written = self.toks[..self.i].iter().rfind(|t| t.pos == span.start);
                if let Some(d) = written.and_then(|t| Decimal::whole(&t.text)) {
                    *val = Value::String(d.text);
                }
            }
        }
        // NSPredicate casts a constant while it parses
        if fname == "CAST" && !self.any_cast {
            // but for what this library doesn't cast, which NSPredicate may
            if let Some(Err(e)) = crate::foundation::eval::constant_cast(&args, None).filter(|_| !matches!(crate::foundation::eval::cast_target(&args), Some("NSURL" | "Class"))) {
                if !matches!(e.code, "cast-date-text" | "cast-description" | "cast-not-evaluated") {
                    return Err(syntax_err!(name.pos, "cast-constant", "reason" => e.message));
                }
            }
        }
        Ok(Expr::Call {
            span: Span {
                start: name.pos,
                end: self.prev_end(),
            },
            name: fname,
            args,
        })
    }

    fn parse_subquery(&mut self, t: &Token) -> R<Expr> {
        let c = self.next();
        if c.kind != Kind::LParen {
            return Err(syntax_err!(c.pos, "subquery-expected-parenthesis", "found" => c));
        }
        let (base, mut top) = (self.depth, self.depth);
        let coll = self.nested(t, 4, Self::parse_expr)?;
        self.sibling(base, &mut top);
        let c = self.next();
        if c.kind != Kind::Comma {
            return Err(syntax_err!(c.pos, "subquery-expected-comma", "found" => c));
        }
        let v = self.next();
        if v.kind != Kind::Var {
            return Err(syntax_err!(v.pos, "subquery-expected-variable", "found" => v));
        }
        let c = self.next();
        if c.kind != Kind::Comma {
            return Err(syntax_err!(c.pos, "subquery-expected-comma-after-variable", "found" => c));
        }
        let pred = self.nested(t, 4, Self::parse_or)?;
        self.sibling(base, &mut top);
        self.depth = top;
        let c = self.next();
        if c.kind != Kind::RParen {
            return Err(syntax_err!(c.pos, "unclosed-subquery", "found" => c));
        }
        Ok(Expr::Subquery(Box::new(Subquery {
            span: Span { start: t.pos, end: self.prev_end() },
            coll,
            var: v.name,
            pred,
        })))
    }

    fn parse_ternary(&mut self, t: &Token) -> R<Expr> {
        let (base, mut top) = (self.depth, self.depth);
        self.next();
        let cond = self.nested(t, 4, Self::parse_or)?;
        self.sibling(base, &mut top);
        let c = self.next();
        let of = if c.kind == Kind::Comma { self.parse_arguments(t)? } else { Vec::new() };
        self.sibling(base, &mut top);
        self.depth = top;
        if of.len() != 2 {
            return Err(syntax_err!(t.pos, "ternary-form"));
        }
        let span = Span { start: t.pos, end: self.prev_end() };
        Ok(Expr::Ternary(Box::new(Ternary { span, cond, of })))
    }
}

/*
check_call refuses a call, at pos, of a function that NSPredicate doesn't know, or with arguments the function can't have. fname is the function's name in the tree: CAST, FUNCTION or one with its colons.

It is all the evaluator relies on for a call, so a tree that doesn't come from the parser is checked with it too (encoding.rs).
*/
pub(crate) fn check_call(fname: &str, args: &[Expr], pos: usize) -> R<()> {
    let is_lit = |e: &Expr| matches!(e, Expr::Lit { .. });
    match fname {
        "CAST" => {
            if args.len() < 2 {
                return Err(syntax_err!(pos, "cast-arguments"));
            }
            if refuses_cast(args.len(), is_lit(&args[0]), is_lit(&args[1])) {
                return Err(syntax_err!(pos, "cast-extra-arguments", "got" => args.len()));
            }
        }
        "FUNCTION" => {
            // a selector that is a constant has to be a string
            let Some(Expr::Lit { val: Value::String(sel), .. }) = args.get(1) else {
                return Err(syntax_err!(pos, "function-call-arguments"));
            };
            let takes = sel.matches(':').count();
            if args.len() - 2 > takes {
                return Err(syntax_err!(pos, "function-call-argument-count", "selector" => sel, "count" => takes, "got" => args.len() - 2));
            }
            if refused_selector(sel) {
                return Err(syntax_err!(pos, "function-call-method-refused", "selector" => sel));
            }
        }
        _ => {
            let (takes, refused) = refuses_count(fname, args.len());
            if !KNOWN_FUNCTIONS.contains(&fname) {
                return Err(syntax_err!(pos, "unknown-function", "name" => fname));
            }
            if refused {
                return Err(syntax_err!(pos, "function-argument-count", "name" => fname, "count" => takes, "got" => args.len()));
            }
        }
    }
    Ok(())
}

// any_key is ANYKEY, which is a call without arguments of a name that no format can call.
pub(crate) fn any_key(span: Span) -> Expr {
    Expr::Call {
        span,
        name: "ANYKEY".to_string(),
        args: Vec::new(),
    }
}

/*
refuses_count reports whether a call of the NSExpression function fname with n arguments is an error when it is parsed, and how many arguments fname takes (the colons in its name). It is one for:

- more arguments than fname takes, for every function, including now() and random();

- one argument to a function that takes two, except distanceToLocation:fromLocation:;

- no arguments to add:to:, from:subtract:, objectFrom:withIndex: or castObject:toType:.

The others are an error when they are evaluated.
*/
fn refuses_count(fname: &str, n: usize) -> (usize, bool) {
    let takes = fname.matches(':').count();
    let refused = n > takes || (takes == 2 && n == 1 && fname != "distanceToLocation:fromLocation:") || (n == 0 && ["add:to:", "from:subtract:", SUBSCRIPT, CAST_CALL].contains(&fname));
    (takes, refused)
}

/// REFUSED_SELECTORS are the FUNCTION selectors that are an error: they return or take something that isn't an object, or manage memory.
const REFUSED_SELECTORS: &[&str] = &[
    "length",
    "count",
    "hash",
    "isProxy",
    "retainCount",
    "zone",
    "UTF8String",
    "fastestEncoding",
    "smallestEncoding",
    "objCType",
    "intValue",
    "integerValue",
    "unsignedIntValue",
    "unsignedIntegerValue",
    "longValue",
    "longLongValue",
    "shortValue",
    "charValue",
    "boolValue",
    "floatValue",
    "doubleValue",
    "timeIntervalSinceReferenceDate",
    "timeIntervalSince1970",
    "timeIntervalSinceNow",
    "retain",
    "release",
    "autorelease",
    "dealloc",
    "init",
    "mutableCopy",
    "superclass",
    "isEqual:",
    "isEqualToString:",
    "isEqualToNumber:",
    "isEqualToArray:",
    "isEqualToDate:",
    "hasPrefix:",
    "hasSuffix:",
    "containsString:",
    "containsObject:",
    "indexOfObject:",
    "compare:",
    "caseInsensitiveCompare:",
    "characterAtIndex:",
    "rangeOfString:",
    "substringFromIndex:",
    "objectAtIndex:",
    "timeIntervalSinceDate:",
    "dateByAddingTimeInterval:",
    "performSelector:",
    "stringByAppendingFormat:",
];

// refused_selector says whether a FUNCTION selector is one of REFUSED_SELECTORS.
pub(crate) fn refused_selector(selector: &str) -> bool {
    REFUSED_SELECTORS.contains(&selector)
}

/// refuses_cast reports whether a CAST with n arguments is an error: more than two, unless the value and the class name are both constants, which NSPredicate casts while it parses.
fn refuses_cast(n: usize, value_const: bool, class_const: bool) -> bool {
    n > 2 && !(value_const && class_const)
}

pub(crate) fn is_self(name: &str) -> bool {
    name.eq_ignore_ascii_case("SELF")
}

/// first_key is how a tree has the key that a key path starts with, where it isn't written out in a format: a # says that the rest is the key as it is, so SELF, FIRST, LAST, SIZE and what starts with a # get one.
pub(crate) fn first_key(name: &str) -> String {
    if is_self(name) || is_position_word(name) || name.starts_with('#') {
        format!("#{name}")
    } else {
        name.to_string()
    }
}

/// later_key is the same for a key after another. There a # is part of the key, unless a word such as SELF or NIL that is a value follows, so only those get one.
pub(crate) fn later_key(name: &str) -> String {
    if is_value_word(name.trim_start_matches('#')) {
        format!("#{name}")
    } else {
        name.to_string()
    }
}

/// later_key_read is the key that later_key was given.
pub(crate) fn later_key_read(key: &str) -> &str {
    key.strip_prefix('#').filter(|k| is_value_word(k.trim_start_matches('#'))).unwrap_or(key)
}
