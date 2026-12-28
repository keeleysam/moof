/*!
A predicate as Apple's classes show it: NSComparisonPredicate, NSCompoundPredicate and NSExpression, with Apple's names for what they hold.

A predicate made from a format has the shape NSPredicate's parser gives it on the predicate's release, as the recordings have it (rust/core/tests/view.rs), which isn't always how the format is written: `NONE` is a NOT of an ANY, an operator is a function, and Mac OS X 10.4 has no CONTAINS. A predicate made from a view has the shape it was given.

The types are generated from spec/foundation/nspredicate/view.yml. Their equality is strict: the integer 1, the real 1.0 and true are three constants, 0.0 isn't -0.0, and one NaN is as another. NSPredicate's isEqual: is compiled::NSPredicate's is_equal.
*/

mod identity;
pub(crate) use identity::{bits, same};
#[rustfmt::skip]
mod types;
pub(crate) mod wire;

pub use types::*;

use std::fmt::Display;

use crate::foundation::apple_text::assignment;
use crate::foundation::behavior::{NORMALIZED_IGNORED, OPTIONS_OF_10_6, QUALIFIED_CONTAINS};
use crate::foundation::compiled::{self, RULES_VERSION};
use crate::foundation::encoding::{refused, Compared};
use crate::foundation::error::PredicateCompileError;
use crate::foundation::eval::{assigns, folded, reduced};
use crate::foundation::lexer::{constant_word, is_ident, is_position_word};
use crate::foundation::parser::{
    any_key, exprs_mut, first_key, hold_lists, is_self, later_key, later_key_read, set_operator, walk, Comparison, Expr, IndexKey, Node, Pred, Scope, Span, Subquery, Ternary, ASSIGN, CAST_CALL,
    MAX_PREDICATE_NESTING, SET_OPERATORS, UTI_EQUALS,
};
use crate::foundation::release::{Release, ReleaseRequest};
use crate::foundation::set::Apart;
use crate::foundation::value::{cut, Value};

/// MAX_HEIGHT is how high a view can be. The highest that MAX_PREDICATE_NESTING allows are ANDs in ORs in ANDs, where every second one takes no level of it.
pub(crate) const MAX_HEIGHT: usize = 2 * MAX_PREDICATE_NESTING + 16;

// The classes of Apple's that its headers don't have. A specifier is the keys that valueForKeyPath: reads, a symbol is FIRST, LAST or SIZE, and an assignment is $x := 1.
pub(crate) const SPECIFIER: (&str, NSExpressionType) = ("NSKeyPathSpecifierExpression", NSExpressionType(10));
const SYMBOL: (&str, NSExpressionType) = ("NSSymbolicExpression", NSExpressionType(11));
const ASSIGNMENT: (&str, NSExpressionType) = ("NSVariableAssignmentExpression", NSExpressionType(12));

pub(crate) const KEY_PATH: &str = "valueForKeyPath:";

/// SELECTOR_CLASS is the class_name of a valueForKeyPath: that was made with its selector. NSPredicate has another class for a key path that its parser makes, with the same expression type and function, and one is equal to the other.
pub(crate) const SELECTOR_CLASS: &str = "NSFunctionExpression";
pub(crate) const SUBSCRIPT: &str = "objectFrom:withIndex:";
const MINUS: &str = "from:subtract:";

/// ARITHMETIC are the operators and their functions.
pub(crate) const ARITHMETIC: [(&str, &str); 5] = [("+", "add:to:"), ("-", MINUS), ("*", "multiply:by:"), ("/", "divide:by:"), ("**", "raise:toPower:")];

/// OPERATORS are the operators as the tree has them.
const OPERATORS: [(&str, NSPredicateOperatorType); 14] = [
    ("<", NSPredicateOperatorType::LessThan),
    ("<=", NSPredicateOperatorType::LessThanOrEqualTo),
    (">", NSPredicateOperatorType::GreaterThan),
    (">=", NSPredicateOperatorType::GreaterThanOrEqualTo),
    ("==", NSPredicateOperatorType::EqualTo),
    ("!=", NSPredicateOperatorType::NotEqualTo),
    ("MATCHES", NSPredicateOperatorType::Matches),
    ("LIKE", NSPredicateOperatorType::Like),
    ("BEGINSWITH", NSPredicateOperatorType::BeginsWith),
    ("ENDSWITH", NSPredicateOperatorType::EndsWith),
    ("IN", NSPredicateOperatorType::In),
    ("CONTAINS", NSPredicateOperatorType::Contains),
    ("BETWEEN", NSPredicateOperatorType::Between),
    (UTI_EQUALS, UTI_EQUALS_TYPE),
];

/// UTI_EQUALS_TYPE is the operator type of UTI-EQUALS. It isn't in Apple's headers, and NSComparisonPredicate raises for it, both when it is asked for its type and when it is made with this one. It is the number in an archive of a predicate that a format made.
const UTI_EQUALS_TYPE: NSPredicateOperatorType = NSPredicateOperatorType(1100);

/// OPTIONS are the letters after an operator. Apple's headers have no name for l.
const OPTIONS: [(char, u64); 4] = [('c', 1), ('d', 2), ('n', 4), ('l', 8)];

/// WORD_OPTION is the option that NSPredicate writes as w. Apple's headers don't name it, and a view with it can't be compiled.
pub(crate) const WORD_OPTION: u64 = 16;

/*
kept_options is the options that NSComparisonPredicate keeps for an operator. It drops the ones that the release doesn't have for it without an error: a BETWEEN has none, up to 10.5 the operators that compare and order had none, and 10.6 brought [n] and [l], but not for every operator.

A format can't have an option that its release doesn't have, but for [n] and [l], which the parser drops in the same way.
*/
pub(crate) fn kept_options(op: &str, version: [u32; 3]) -> u64 {
    let ordering = matches!(op, "==" | "!=" | "<" | "<=" | ">" | ">=");
    match op {
        "BETWEEN" | UTI_EQUALS => 0,
        _ if NORMALIZED_IGNORED.on(version) => 3 * u64::from(!ordering),
        _ if !OPTIONS_OF_10_6.on(version) || ordering => 15 | WORD_OPTION,
        "IN" | "CONTAINS" => 3,
        _ => 7,
    }
}

/// drop_options takes the options out of a tree that no format made which NSComparisonPredicate drops on the release.
pub(crate) fn drop_options(tree: &mut Pred, release: Release) {
    fn drop_in(p: &mut Pred, version: [u32; 3]) {
        match p {
            Pred::Compound { subs, .. } => subs.iter_mut().for_each(|s| drop_in(s, version)),
            Pred::Comparison(c) => {
                let kept = kept_options(&c.op, version);
                c.modifier.retain(|letter| OPTIONS.iter().any(|(option, bit)| *option == letter && kept & bit != 0));
            }
            Pred::Const { .. } => {}
        }
    }
    let version = release.version();
    drop_in(tree, version);
    exprs_mut(tree, &mut Scope::default(), &mut |e, _| {
        if let Some(p) = e.predicate_mut() {
            drop_in(p, version);
        }
    });
}

fn invalid(detail: impl Display) -> PredicateCompileError {
    refused("view-invalid", &[("detail", cut(&detail.to_string(), 200))])
}

fn not_modelled(what: impl Display) -> PredicateCompileError {
    refused("view-not-modelled", &[("what", what.to_string()), ("why", "a view with it can't be compiled here".to_string())])
}

pub(crate) fn too_deep() -> PredicateCompileError {
    refused("nesting-too-deep", &[("max", MAX_PREDICATE_NESTING.to_string())])
}

impl compiled::NSPredicate {
    /// view is the predicate as Apple's classes show it.
    pub fn view(&self) -> NSPredicate {
        self.shown(false)
    }

    /// equality is the view as text that isEqual: compares, given the view: with each number written by its value alone, without what a SUBQUERY goes through, which NSPredicate leaves out, and with what is assigned, which a view has only as text.
    pub(crate) fn equality(&self, view: &NSPredicate) -> (String, Vec<Option<String>>) {
        let compared = Some(Compared::on(self.release()));
        let mut differs = assigns(Node::Pred(&self.tree));
        walk(Node::Pred(&self.tree), &mut |n| differs |= matches!(n, Node::Expr(Expr::Subquery(_))));
        if differs {
            wire::text(compared, |w| w.predicate(&self.shown(true)))
        } else {
            wire::text(compared, |w| w.predicate(view))
        }
    }

    // shown is the view, or with for_equality the one with SELF for what each SUBQUERY goes through, and with what is assigned.
    fn shown(&self, for_equality: bool) -> NSPredicate {
        self.shape(for_equality).predicate(&self.tree)
    }

    fn shape(&self, for_equality: bool) -> Shape {
        let version = self.release.version();
        Shape {
            version,
            for_equality,
            release: self.release,
            assigns: !for_equality,
            parsed: self.source.is_some(),
            old: self.source.is_some() && QUALIFIED_CONTAINS.on(version),
        }
    }

    // shown_at is the view of a node. Without assigns it has what is assigned in it, which the view of an assignment has only as text.
    pub(crate) fn shown_at(&self, node: Node, assigns: bool) -> wire::Node {
        let shape = Shape { assigns, ..self.shape(false) };
        match node {
            Node::Pred(p) => wire::Node::Predicate(shape.predicate(p)),
            Node::Expr(e) => wire::Node::Expression(shape.expression(e)),
        }
    }

    // keeps_between says whether the view has a BETWEEN where 10.4 has two comparisons.
    pub(crate) fn keeps_between(&self, c: &Comparison) -> bool {
        self.shape(false).old && c.op == "BETWEEN" && is_deep_between(c)
    }

    // view_of is the view of one expression of the tree.
    pub(crate) fn view_of(&self, expression: &Expr) -> NSExpression {
        self.shape(false).expression(expression)
    }

    /**
    from_view makes the predicate a view describes, for the release a request names. It has no source, and its own view is the one given, but for a key path that a view can say in two ways.

    It fails with view-invalid for what isn't a predicate of NSPredicate's, with view-not-modelled for what can't be made from a view here, and as compiling does where the release can't be resolved or doesn't have what the view does.

    A view can't carry warnings. Where it was made from the view of a compiled predicate or expression, whose predicate_format_warnings or description_warnings has a text-differs, the text of the new predicate differs in the same way, and nothing here can tell. So whoever puts them together has to keep the text-differs of the parts next to the new predicate, as the bindings for other languages do.
    */
    pub fn from_view(view: &NSPredicate, release: &ReleaseRequest) -> Result<compiled::NSPredicate, PredicateCompileError> {
        compiled::NSPredicate::of_view(release, |tree| tree.predicate(view))
    }

    // with_expression is the predicate that an expression is equal to 1, which has what evaluating the expression needs.
    pub(crate) fn with_expression(view: &NSExpression, release: &ReleaseRequest) -> Result<compiled::NSPredicate, PredicateCompileError> {
        compiled::NSPredicate::of_view(release, |tree| {
            Ok(Pred::Comparison(Box::new(Comparison {
                span: NOWHERE,
                qual: String::new(),
                left: tree.deeper()?.expression(view)?,
                op: "==".to_string(),
                modifier: String::new(),
                right: Expr::Lit { span: NOWHERE, val: Value::Int(1) },
            })))
        })
    }

    fn of_view(release: &ReleaseRequest, tree: impl FnOnce(Tree) -> R<Pred>) -> Result<compiled::NSPredicate, PredicateCompileError> {
        let (requested, release, warnings) = compiled::choose(release)?;
        let built = tree(Tree { depth: 0 }).map_err(|e| PredicateCompileError { warnings: warnings.clone(), ..e })?;
        let mut predicate = compiled::NSPredicate::built(built, release, requested, RULES_VERSION, warnings).map_err(|e| match &e.args[..] {
            [("detail", detail)] if e.code == "compiled-invalid" => PredicateCompileError {
                warnings: e.warnings.clone(),
                ..invalid(detail)
            },
            _ => e,
        })?;
        hold_lists(&mut predicate.tree);
        predicate.check_length()?;
        Ok(predicate)
    }
}

/*
check_constructors fails with constructor-unavailable where a tree that no format made has what the release's Foundation has no constructor for, by the `since` of spec/foundation/nspredicate/view.yml, or for TERNARY the release whose parser first makes one. The recordings of 10.4 have the same ones, and no other release is without any of these.

A shape that the release's own parser makes is fine: 10.4 has no expressionForAggregate:, and reads {1, 2}, and TERNARY came with 10.6, long before its constructor. Its BETWEEN is two comparisons, but for those that view leaves as they are.
*/
pub(crate) fn check_constructors(tree: &Pred, release: Release) -> Result<(), PredicateCompileError> {
    let version = release.version();
    // every release from 10.6 has these, or its parser makes the same
    if version >= [10, 6, 0] {
        return Ok(());
    }
    let mut missing: Option<(&str, [u32; 3])> = None;
    walk(Node::Pred(tree), &mut |n| {
        let needs = match n {
            Node::Pred(Pred::Comparison(c)) if c.op == "CONTAINS" => ("NSContainsPredicateOperatorType", [10, 5, 0]),
            Node::Pred(Pred::Comparison(c)) if c.op == "BETWEEN" && !is_deep_between(c) => ("NSBetweenPredicateOperatorType", [10, 5, 0]),
            Node::Pred(Pred::Compound { subs, .. }) if subs.is_empty() => ("An NSCompoundPredicate without subpredicates", [10, 5, 0]),
            Node::Expr(Expr::Arith { op, .. }) => match set_operator(op) {
                Some(i) => (["expressionForUnionSet:with:", "expressionForIntersectSet:with:", "expressionForMinusSet:with:"][i], [10, 5, 0]),
                None => return,
            },
            Node::Expr(Expr::Call { name, .. }) if name == "FUNCTION" => ("expressionForFunction:selectorName:arguments:", [10, 5, 0]),
            Node::Expr(Expr::Ternary(_)) => ("expressionForConditional:trueExpression:falseExpression:", [10, 6, 0]),
            _ => return,
        };
        if version < needs.1 {
            missing = missing.or(Some(needs));
        }
    });
    match missing {
        None => Ok(()),
        Some((constructor, [major, minor, _])) => Err(refused(
            "constructor-unavailable",
            &[("constructor", constructor.to_string()), ("since", format!("{major}.{minor}")), ("release", release.name())],
        )),
    }
}

impl NSPredicate {
    // kind is the kind of the node, as the wire format names it.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            NSPredicate::Comparison(_) => "comparison",
            NSPredicate::Compound(_) => "compound",
            NSPredicate::Constant(_) => "constant",
        }
    }
}

/// encode writes a view as text that decode reads (spec/foundation/wire.md).
pub(crate) fn encode(view: &NSPredicate) -> String {
    wire::text(None, |w| w.predicate(view)).0
}

/// encode_expression is encode for an expression on its own.
pub(crate) fn encode_expression(view: &NSExpression) -> String {
    wire::text(None, |w| w.expression(view)).0
}

/// decode reads a view, from a text that nests that many levels.
pub(crate) fn decode(text: &str, levels: usize) -> Result<NSPredicate, PredicateCompileError> {
    match wire::view(text, levels)? {
        wire::Node::Predicate(p) => Ok(p),
        wire::Node::Expression(_) => Err(invalid("the root isn't a predicate")),
    }
}

/// decode_expression is decode for an expression on its own.
pub(crate) fn decode_expression(text: &str, levels: usize) -> Result<NSExpression, PredicateCompileError> {
    match wire::view(text, levels)? {
        wire::Node::Expression(e) => Ok(e),
        wire::Node::Predicate(_) => Err(invalid("the root isn't an expression")),
    }
}

/// text_and_hash is a view written again and the hash of its root, or None for what isn't a view. It is for the tools that write and check spec/foundation/nspredicate/fixtures.
#[doc(hidden)]
pub fn text_and_hash(text: &str) -> Option<(String, u64)> {
    match wire::view(text, 0).ok()? {
        wire::Node::Predicate(p) => Some((encode(&p), p.strict_hash())),
        wire::Node::Expression(e) => Some((encode_expression(&e), e.strict_hash())),
    }
}

/// Shape is how NSPredicate has what a tree says.
struct Shape {
    version: [u32; 3],
    for_equality: bool,
    release: Release,
    /// whether an assignment is what NSPredicate has, which shows only its text, and not a list of that class, the variable and its value
    assigns: bool,
    /// whether NSPredicate's parser made it, which rewrites what it reads
    parsed: bool,
    /// whether Mac OS X 10.4's did, which has neither BETWEEN nor CONTAINS
    old: bool,
}

impl Shape {
    fn predicate(&self, p: &Pred) -> NSPredicate {
        match p {
            Pred::Compound { op, subs, .. } => {
                let kind = match *op {
                    "AND" => NSCompoundPredicateType::And,
                    "OR" => NSCompoundPredicateType::Or,
                    _ => NSCompoundPredicateType::Not,
                };
                self.compound(kind, subs.iter().map(|s| self.predicate(s)))
            }
            Pred::Comparison(c) => self.comparison(c),
            Pred::Const { val, .. } => NSPredicate::Constant(*val),
        }
    }

    // compound puts predicates together as the parser does: an AND in an AND is part of the outer one, as an OR is in an OR, and NOT NOT goes away.
    fn compound(&self, kind: NSCompoundPredicateType, parts: impl Iterator<Item = NSPredicate>) -> NSPredicate {
        let mut subpredicates = Vec::with_capacity(parts.size_hint().0);
        for part in parts {
            match part {
                NSPredicate::Compound(mut inner) if self.parsed && inner.compound_predicate_type == kind => {
                    if kind == NSCompoundPredicateType::Not {
                        return inner.subpredicates.remove(0);
                    }
                    subpredicates.append(&mut inner.subpredicates);
                }
                part => subpredicates.push(part),
            }
        }
        NSPredicate::Compound(NSCompoundPredicate {
            compound_predicate_type: kind,
            subpredicates,
        })
    }

    fn comparison(&self, c: &Comparison) -> NSPredicate {
        // each has its sides twice, and 60 in one another would have the innermost 2^60 times, so one with more than two levels of them in it is left as it is
        if self.old && c.op == "BETWEEN" && !is_deep_between(c) {
            return self.bounds(c);
        }
        let modifier = match c.qual.as_str() {
            "" => NSComparisonPredicateModifier::Direct,
            "ALL" => NSComparisonPredicateModifier::All,
            _ => NSComparisonPredicateModifier::Any,
        };
        let options: u64 = OPTIONS.iter().filter(|(option, _)| c.modifier.contains(*option)).map(|(_, bit)| bit).sum();
        let (left, right, op) = if self.old && c.op == "CONTAINS" {
            (&c.right, &c.left, "IN")
        } else {
            (&c.left, &c.right, c.op.as_str())
        };
        let of = OPERATORS.iter().find(|(word, _)| *word == op).expect("a tree has the parser's operators").1;
        let comparison = NSPredicate::Comparison(NSComparisonPredicate {
            left_expression: self.expression(left),
            right_expression: self.expression(right),
            comparison_predicate_modifier: modifier,
            predicate_operator_type: of,
            options: NSComparisonPredicateOptions(options & kept_options(&c.op, self.version)),
        });
        if c.qual == "NONE" {
            self.compound(NSCompoundPredicateType::Not, std::iter::once(comparison))
        } else {
            comparison
        }
    }

    // bounds is x BETWEEN y on 10.4: x >= the first of y AND x <= the last. The two are picked out while parsing where all of y is written and is constants and variables.
    fn bounds(&self, c: &Comparison) -> NSPredicate {
        let written = match self.expression(&c.right) {
            NSExpression::Aggregate(items) if items.iter().all(|x| matches!(x, NSExpression::ConstantValue(_) | NSExpression::Variable(_))) => Ok(items),
            other => Err(other),
        };
        let bound = |word: &str| match &written {
            Ok(items) => if word == "FIRST" { items.first() } else { items.last() }.cloned().unwrap_or(NSExpression::ConstantValue(Value::Null)),
            Err(list) => function(SUBSCRIPT, vec![list.clone(), unnamed(SYMBOL, word)]),
        };
        let one = |op, word| {
            NSPredicate::Comparison(NSComparisonPredicate {
                left_expression: self.expression(&c.left),
                right_expression: bound(word),
                comparison_predicate_modifier: NSComparisonPredicateModifier::Direct,
                predicate_operator_type: op,
                options: NSComparisonPredicateOptions(0),
            })
        };
        NSPredicate::Compound(NSCompoundPredicate {
            compound_predicate_type: NSCompoundPredicateType::And,
            subpredicates: vec![one(NSPredicateOperatorType::GreaterThanOrEqualTo, "FIRST"), one(NSPredicateOperatorType::LessThanOrEqualTo, "LAST")],
        })
    }

    fn expression(&self, e: &Expr) -> NSExpression {
        let all = |of: &[Expr]| of.iter().map(|x| self.expression(x)).collect::<Vec<_>>();
        match e {
            Expr::Lit { val, .. } => NSExpression::ConstantValue(val.clone()),
            Expr::Var { name, .. } => NSExpression::Variable(name.clone()),
            Expr::Bare { .. } | Expr::Key { .. } | Expr::Read { .. } | Expr::Index { .. } => self.key_path(e),
            Expr::Array { elems, .. } => NSExpression::Aggregate(all(elems)),
            Expr::Subquery(s) => NSExpression::Subquery {
                collection: Box::new(if self.for_equality { NSExpression::EvaluatedObject } else { self.expression(&s.coll) }),
                variable: s.var.clone(),
                predicate: Box::new(self.predicate(&s.pred)),
            },
            Expr::Ternary(t) => NSExpression::Conditional {
                predicate: Box::new(self.predicate(&t.cond)),
                true_expression: Box::new(self.expression(&t.of[0])),
                false_expression: Box::new(self.expression(&t.of[1])),
            },
            Expr::Arith { op, left, right, .. } if op == ASSIGN => {
                let (left, right) = (self.expression(left), self.expression(right));
                match self.assigns {
                    true => unnamed(ASSIGNMENT, &assignment(&left, &right, self.release)),
                    false => NSExpression::Aggregate(vec![unnamed(ASSIGNMENT, ""), left, right]),
                }
            }
            Expr::Arith { op, left, right, .. } => {
                if let Some(i) = set_operator(op) {
                    let (left_expression, right_expression) = (Box::new(self.expression(left)), Box::new(self.expression(right)));
                    return match i {
                        0 => NSExpression::UnionSet { left_expression, right_expression },
                        1 => NSExpression::IntersectSet { left_expression, right_expression },
                        _ => NSExpression::MinusSet { left_expression, right_expression },
                    };
                }
                let of = ARITHMETIC.iter().find(|(word, _)| word == op).expect("a tree has the parser's operators").1;
                function(of, vec![self.expression(left), self.expression(right)])
            }
            Expr::Neg { x, .. } => match self.reduced(e) {
                Some(constant) => constant,
                None => function(MINUS, vec![NSExpression::ConstantValue(Value::Int(0)), self.expression(x)]),
            },
            Expr::Call { name, args, .. } => match (name.as_str(), &args[..]) {
                ("CAST", _) => self.reduced(e).unwrap_or_else(|| function(CAST_CALL, all(args))),
                ("FUNCTION", [operand, Expr::Lit { val: Value::String(selector), .. }, rest @ ..]) => NSExpression::Function {
                    function: selector.clone(),
                    operand: Some(Box::new(self.expression(operand))),
                    arguments: all(rest),
                    class_name: class_of(selector),
                },
                ("ANYKEY", _) => NSExpression::AnyKey,
                _ => function(name, all(args)),
            },
        }
    }

    // reduced is the constant that the parser makes of a minus sign or a CAST, where it does. A date that has no text can't be a constant here, so that CAST stays one.
    fn reduced(&self, e: &Expr) -> Option<NSExpression> {
        let value = self.parsed.then(|| reduced(e, self.version))??;
        value.has_text().then(|| NSExpression::ConstantValue(value.plain(Apart::NEWEST)))
    }

    /*
    key_path is a key, or keys and subscripts on an expression.

    The keys that follow one another are one key path, and one that starts at a key or at SELF is read from the object. Any other is a valueForKeyPath: of what is before it. A quoted key and SELF are each a valueForKeyPath: of their own. A subscript right after a key is of that key alone, so what is before the key becomes what the subscripted one is read from. After parentheses it is of all that is in them.
    */
    fn key_path(&self, e: &Expr) -> NSExpression {
        let mut links = Vec::new();
        let mut first = e;
        while let Expr::Key { base, .. } | Expr::Read { base, .. } | Expr::Index { base, .. } = first {
            links.push(first);
            first = base;
        }
        let mut path = match first {
            Expr::Bare { name, .. } => match symbol(name).unwrap_or_else(|| key(name)) {
                NSExpression::KeyPath(name) => Path {
                    from: None,
                    last: Last::Keys(vec![name]),
                },
                object => Path { from: Some(object), last: Last::None },
            },
            other => Path {
                from: Some(self.expression(other)),
                last: Last::None,
            },
        };
        for link in links.into_iter().rev() {
            path = match link {
                Expr::Key { key, quoted: false, .. } if is_self(key) => path.then(Last::One(NSExpression::EvaluatedObject)),
                Expr::Key { key, quoted: false, .. } if word(key).is_some() => path.then(Last::One(word(key).expect("it is one"))),
                Expr::Key { key, quoted: false, .. } => match path.last {
                    Last::Keys(mut keys) => {
                        keys.push(later_key_read(key).to_string());
                        Path { last: Last::Keys(keys), ..path }
                    }
                    _ => path.then(Last::Keys(vec![later_key_read(key).to_string()])),
                },
                Expr::Key { key, .. } => path.then(Last::One(NSExpression::ConstantValue(Value::String(key.clone())))),
                Expr::Read { path: of, .. } => path.then(Last::One(self.expression(of))),
                Expr::Index { key: index, keys, .. } => {
                    let index = match index {
                        IndexKey::Position(word) => unnamed(SYMBOL, word),
                        IndexKey::Str(s) => NSExpression::ConstantValue(Value::String(s.clone())),
                        IndexKey::Int(i) => NSExpression::ConstantValue(Value::Int(*i)),
                        IndexKey::Bare { name, .. } => index_word(name),
                        IndexKey::Expr(e) => self.expression(e),
                    };
                    path.subscript(index, *keys)
                }
                _ => unreachable!("only what is read and subscripts are links"),
            };
        }
        path.whole()
    }
}

/// Path is a key path as far as it is read: what its last part is read from, if that isn't the object, and the last part, which what follows can change.
struct Path {
    from: Option<NSExpression>,
    last: Last,
}

enum Last {
    None,
    /// keys, of which there is one at least
    Keys(Vec<String>),
    One(NSExpression),
}

impl Path {
    fn whole(self) -> NSExpression {
        let read = |from, argument| NSExpression::Function {
            function: KEY_PATH.to_string(),
            operand: Some(Box::new(from)),
            arguments: vec![argument],
            class_name: None,
        };
        match (self.from, self.last) {
            (None | Some(NSExpression::EvaluatedObject), Last::Keys(keys)) => NSExpression::KeyPath(keys.join(".")),
            (Some(from), Last::Keys(keys)) => read(from, unnamed(SPECIFIER, &keys.join("."))),
            (None, Last::One(one)) => one,
            (Some(from), Last::One(one)) => read(from, one),
            (from, Last::None) => from.unwrap_or(NSExpression::EvaluatedObject),
        }
    }

    fn then(self, last: Last) -> Path {
        Path { from: Some(self.whole()), last }
    }

    // subscript is a subscript of that many of the last keys, or of all of it for 0.
    fn subscript(self, index: NSExpression, count: usize) -> Path {
        let (from, of) = match self.last {
            _ if count == 0 => (None, self.whole()),
            Last::None => unreachable!("there are as many keys as a subscript says it is of"),
            Last::One(one) => (self.from, one),
            Last::Keys(mut keys) => {
                let last = NSExpression::KeyPath(keys.split_off(keys.len() - count).join("."));
                let before = if keys.is_empty() { self.from } else { Some(Path { last: Last::Keys(keys), ..self }.whole()) };
                (before, last)
            }
        };
        Path {
            from,
            last: Last::One(function(SUBSCRIPT, vec![of, index])),
        }
    }
}

// key is a key path of one key that starts at the object. A # before it only says that it is no reserved word.
fn key(name: &str) -> NSExpression {
    if is_self(name) {
        NSExpression::EvaluatedObject
    } else {
        NSExpression::KeyPath(name.strip_prefix('#').unwrap_or(name).to_string())
    }
}

// index_word is a word in a subscript.
fn index_word(name: &str) -> NSExpression {
    constant_word(name).map_or_else(|| key(name), NSExpression::ConstantValue)
}

fn function(name: &str, arguments: Vec<NSExpression>) -> NSExpression {
    NSExpression::Function {
        function: name.to_string(),
        operand: None,
        arguments,
        class_name: None,
    }
}

fn unnamed((class, expression_type): (&str, NSExpressionType), text: &str) -> NSExpression {
    NSExpression::Unnamed {
        class_name: class.to_string(),
        expression_type,
        text: text.to_string(),
    }
}

// word is what the parser makes of a word that isn't escaped and isn't a key there, in any case: a symbol of first, last and size, wherever they are, and a constant of true, yes, false, no, nil and null after a dot or in a subscript.
pub(crate) fn word(word: &str) -> Option<NSExpression> {
    if is_position_word(word) {
        return Some(unnamed(SYMBOL, &word.to_ascii_uppercase()));
    }
    constant_word(word).map(NSExpression::ConstantValue)
}

// symbol is word where a key path starts, where the constants are no keys and true can only be one from a %K.
fn symbol(name: &str) -> Option<NSExpression> {
    word(name).filter(|_| is_position_word(name))
}

// key_of_word is the key that word gave an expression for.
fn key_of_word(e: &NSExpression) -> Option<&'static str> {
    Some(match e {
        NSExpression::Unnamed { class_name, text, .. } if class_name == SYMBOL.0 => match text.as_str() {
            "FIRST" => "first",
            "LAST" => "last",
            "SIZE" => "size",
            _ => return None,
        },
        NSExpression::ConstantValue(Value::Bool(true)) => "true",
        NSExpression::ConstantValue(Value::Bool(false)) => "false",
        NSExpression::ConstantValue(Value::Null) => "nil",
        _ => return None,
    })
}

fn is_specifier(e: &NSExpression) -> bool {
    matches!(e, NSExpression::Unnamed { class_name, .. } if class_name == SPECIFIER.0)
}

// is_deep_between says whether a BETWEEN has more than two levels of others in it, which 10.4's view doesn't take apart.
fn is_deep_between(c: &Comparison) -> bool {
    [&c.left, &c.right].iter().any(|x| has_betweens(x, 2))
}

// has_betweens says whether an expression has a BETWEEN, in the predicate of a SUBQUERY, with others in its sides that many levels deep.
fn has_betweens(e: &Expr, levels: usize) -> bool {
    let mut found = false;
    walk(Node::Expr(e), &mut |n| {
        if let Node::Pred(Pred::Comparison(c)) = n {
            found = found || c.op == "BETWEEN" && (levels == 0 || [&c.left, &c.right].iter().any(|x| has_betweens(x, levels - 1)));
        }
    });
    found
}

/// compound_word is the word a compound predicate has in the tree. It fails for one that can't be compiled.
pub(crate) fn compound_word(c: &NSCompoundPredicate) -> R<&'static str> {
    Ok(match c.compound_predicate_type {
        NSCompoundPredicateType::Not if c.subpredicates.is_empty() => return Err(refused("not-without-predicate", &[])),
        NSCompoundPredicateType::Not => "NOT",
        NSCompoundPredicateType::And => "AND",
        NSCompoundPredicateType::Or => "OR",
        other => return Err(invalid(format_args!("there is no compound predicate of the type {}", other.0))),
    })
}

/// comparison_words is the qualifier, the operator and the options a comparison has in the tree. It fails for one with a number that isn't Apple's.
pub(crate) fn comparison_words(c: &NSComparisonPredicate) -> R<(&'static str, &'static str, u64)> {
    let (qual, op) = operator_words(c)?;
    Ok((qual, op, option_bits(c, 0)?))
}

/// operator_words is comparison_words without the options.
pub(crate) fn operator_words(c: &NSComparisonPredicate) -> R<(&'static str, &'static str)> {
    let kind = c.predicate_operator_type;
    let (op, _) = OPERATORS
        .iter()
        .find(|(_, of)| *of == kind)
        .ok_or_else(|| refused("operator-type-unknown", &[("type", kind.0.to_string())]))?;
    let qual = match c.comparison_predicate_modifier {
        NSComparisonPredicateModifier::Direct => "",
        NSComparisonPredicateModifier::All => "ALL",
        NSComparisonPredicateModifier::Any => "ANY",
        other => return Err(refused("modifier-unknown", &[("modifier", other.0.to_string())])),
    };
    Ok((qual, op))
}

/// option_bits is the options a comparison has, which can be more besides those of a format.
pub(crate) fn option_bits(c: &NSComparisonPredicate, more: u64) -> R<u64> {
    let bits = c.options.0;
    if bits & !more > OPTIONS.iter().map(|(_, bit)| bit).sum() {
        return Err(refused("options-not-modelled", &[("options", bits.to_string())]));
    }
    if bits != 0 && c.predicate_operator_type == UTI_EQUALS_TYPE {
        return Err(refused("operator-takes-no-options", &[("op", UTI_EQUALS.to_string())]));
    }
    // NSComparisonPredicate drops the options of a BETWEEN
    Ok(if c.predicate_operator_type == NSPredicateOperatorType::Between { 0 } else { bits })
}

/*
Tree makes the tree that a view describes, which validate then checks.

One node of a view can be many of the tree, since a key path is one there and each of its keys is one here. So what is counted is how deep the next node will be in the tree, and what is too deep is refused before it is made: validate walks the tree, and so does dropping it.
*/
#[derive(Clone, Copy)]
struct Tree {
    /// how many nodes of the tree are around the next one
    depth: usize,
}

const NOWHERE: Span = Span { start: 0, end: 0 };

type R<T> = Result<T, PredicateCompileError>;

impl Tree {
    // deeper is for the parts of a node.
    fn deeper(self) -> R<Tree> {
        self.below(1)
    }

    // below is for what is under that many nodes.
    fn below(self, nodes: usize) -> R<Tree> {
        let depth = self.depth + nodes;
        if depth > MAX_HEIGHT {
            return Err(too_deep());
        }
        Ok(Tree { depth })
    }

    fn predicate(self, p: &NSPredicate) -> R<Pred> {
        let of = self.deeper()?;
        Ok(match p {
            NSPredicate::Constant(value) => Pred::Const { span: NOWHERE, val: *value },
            NSPredicate::Compound(c) => Pred::Compound {
                span: NOWHERE,
                op: compound_word(c)?,
                subs: c.subpredicates.iter().map(|s| of.predicate(s)).collect::<R<_>>()?,
            },
            NSPredicate::Comparison(c) => {
                let (qual, op, bits) = comparison_words(c)?;
                Pred::Comparison(Box::new(Comparison {
                    span: NOWHERE,
                    qual: qual.to_string(),
                    left: of.expression(&c.left_expression)?,
                    op: op.to_string(),
                    modifier: OPTIONS.iter().filter(|(_, bit)| bits & bit != 0).map(|(option, _)| option).collect(),
                    right: of.expression(&c.right_expression)?,
                }))
            }
        })
    }

    fn all(self, of: &[NSExpression]) -> R<Vec<Expr>> {
        of.iter().map(|e| self.expression(e)).collect()
    }

    fn expression(self, e: &NSExpression) -> R<Expr> {
        let of = self.deeper()?;
        check_class(e)?;
        let span = NOWHERE;
        Ok(match e {
            NSExpression::ConstantValue(val) => Expr::Lit { span, val: val.clone() },
            NSExpression::EvaluatedObject => object(),
            NSExpression::Variable(name) => Expr::Var { span, name: variable(name)? },
            NSExpression::KeyPath(path) => {
                self.below(count(path))?;
                keys(None, path)
            }
            NSExpression::Aggregate(items) => Expr::Array {
                span,
                elems: of.all(items)?,
                held: None,
            },
            NSExpression::Subquery { collection, variable, predicate } => Expr::Subquery(Box::new(Subquery {
                span,
                coll: of.expression(collection)?,
                var: self::variable(variable)?,
                pred: of.predicate(predicate)?,
            })),
            NSExpression::Function {
                function,
                operand,
                arguments,
                class_name,
            } => match (function.as_str(), operand, &arguments[..]) {
                // one that was made with its selector is a FUNCTION, as a format has it
                (KEY_PATH, Some(target), [argument]) if class_name.is_some() || is_of_a_selector(argument) => of.method(target, function, arguments)?,
                // the keys would be one key path with those before them, and so another predicate
                (KEY_PATH, Some(from), [keys]) if is_specifier(keys) && ends_with_keys(from) => return Err(invalid("the keys of one key path are apart")),
                (KEY_PATH, Some(from), [argument]) => of.key_path(self.below(links(argument))?.expression(from)?, argument)?,
                (SUBSCRIPT, None, [of_what, key]) => of.subscript(of.expression(of_what)?, key, 0)?,
                (_, Some(target), _) => of.method(target, function, arguments)?,
                // a format has its own syntax for these, and calls functions of other names with it
                ("CAST" | "FUNCTION", None, _) => return Err(invalid(format_args!("there is no function {function}"))),
                (name, None, _) => of.built_in(name, of.all(arguments)?),
            },
            NSExpression::UnionSet { left_expression, right_expression }
            | NSExpression::IntersectSet { left_expression, right_expression }
            | NSExpression::MinusSet { left_expression, right_expression } => Expr::Arith {
                span,
                // their types follow each other
                op: SET_OPERATORS[(e.expression_type().0 - NSExpressionType::UnionSet.0) as usize].to_string(),
                left: Box::new(of.expression(left_expression)?),
                right: Box::new(of.expression(right_expression)?),
            },
            NSExpression::AnyKey => any_key(span),
            NSExpression::Conditional {
                predicate,
                true_expression,
                false_expression,
            } => Expr::Ternary(Box::new(Ternary {
                span,
                cond: of.predicate(predicate)?,
                of: vec![of.expression(true_expression)?, of.expression(false_expression)?],
            })),
            NSExpression::Unnamed { class_name, text, .. } => match key_of_word(e) {
                Some(word) => Expr::Bare { span, name: word.to_string() },
                None if class_name == ASSIGNMENT.0 => {
                    return Err(refused(
                        "view-not-modelled",
                        &[
                            ("what", cut(text, 40)),
                            (
                                "why",
                                "an expression with := in it has no value on its own here, and can't be built from parts or joined with others; write the whole predicate as one format string"
                                    .to_string(),
                            ),
                        ],
                    ));
                }
                None => return Err(not_modelled(format_args!("an {} on its own", cut(class_name, 40)))),
            },
        })
    }

    // method is a call of a method, which a format has as a FUNCTION.
    fn method(self, target: &NSExpression, selector: &str, arguments: &[NSExpression]) -> R<Expr> {
        let span = NOWHERE;
        let selector = Expr::Lit {
            span,
            val: Value::String(selector.to_string()),
        };
        let mut args = vec![self.expression(target)?, selector];
        args.append(&mut self.all(arguments)?);
        Ok(Expr::Call {
            span,
            name: "FUNCTION".to_string(),
            args,
        })
    }

    // key_path is what the argument of a valueForKeyPath: reads from an expression.
    fn key_path(self, from: Expr, argument: &NSExpression) -> R<Expr> {
        let key = |from, key: &str, quoted| Expr::Key {
            span: NOWHERE,
            base: Box::new(from),
            key: key.to_string(),
            quoted,
        };
        if !is_key(argument) {
            return Ok(Expr::Read {
                span: NOWHERE,
                base: Box::new(from),
                path: Box::new(self.expression(argument)?),
            });
        }
        if let Some((of, index)) = subscripted(argument) {
            return match of {
                NSExpression::KeyPath(path) => self.subscript(keys(Some(from), path), index, count(path)),
                specifier if is_specifier(specifier) => Err(invalid("a specifier is under a subscript")),
                _ => {
                    let base = self.key_path(from, of)?;
                    let keys = if let Expr::Index { keys, .. } = base { keys } else { 1 };
                    self.subscript(base, index, keys)
                }
            };
        }
        Ok(match argument {
            NSExpression::Unnamed { class_name, text, .. } if class_name == SPECIFIER.0 => keys(Some(from), text),
            NSExpression::EvaluatedObject => key(from, "SELF", false),
            NSExpression::ConstantValue(Value::String(name)) => key(from, name, true),
            word => key(from, key_of_word(word).expect("is_key says it is one"), false),
        })
    }

    fn subscript(self, base: Expr, key: &NSExpression, keys: usize) -> R<Expr> {
        Ok(Expr::Index {
            span: NOWHERE,
            base: Box::new(base),
            key: IndexKey::of(self.expression(key)?),
            keys,
        })
    }

    // built_in is a call of one of NSPredicate's functions, as an operator where it has one.
    fn built_in(self, name: &str, mut args: Vec<Expr>) -> Expr {
        let span = NOWHERE;
        // a CAST of constants is a constant, and this isn't
        if name == CAST_CALL && args.len() == 2 && !args.iter().all(folded) {
            return Expr::Call { span, name: "CAST".to_string(), args };
        }
        let operator = ARITHMETIC.iter().find(|(_, of)| *of == name).filter(|_| args.len() == 2);
        let Some((op, _)) = operator else {
            return Expr::Call { span, name: name.to_string(), args };
        };
        let (right, left) = (args.remove(1), args.remove(0));
        // a minus sign before a constant is a constant, and this isn't
        if name == MINUS && matches!(left, Expr::Lit { val: Value::Int(0), .. }) && !folded(&right) {
            return Expr::Neg { span, x: Box::new(right) };
        }
        Expr::Arith {
            span,
            op: op.to_string(),
            left: Box::new(left),
            right: Box::new(right),
        }
    }
}

// class_of is the class_name of a function that was made with that selector and has an operand.
fn class_of(selector: &str) -> Option<String> {
    (selector == KEY_PATH).then(|| SELECTOR_CLASS.to_string())
}

/// check_class fails for an expression with a class_name that it can't have.
pub(crate) fn check_class(e: &NSExpression) -> R<()> {
    match e {
        NSExpression::Function {
            function,
            operand,
            class_name: Some(name),
            ..
        } if name != SELECTOR_CLASS || function != KEY_PATH || operand.is_none() => Err(invalid(format_args!("a function {} is no {}", cut(function, 40), cut(name, 40)))),
        _ => Ok(()),
    }
}

// count is how many keys a key path has.
fn count(path: &str) -> usize {
    path.matches('.').count() + 1
}

// variable is the name of a variable, which can only be one that a format can have.
fn variable(name: &str) -> R<String> {
    if is_ident(name) {
        return Ok(name.to_string());
    }
    Err(not_modelled(format_args!("a variable named {:?}", cut(name, 40))))
}

// ends_with_keys says whether keys after an expression would be part of a key path that it already has.
fn ends_with_keys(e: &NSExpression) -> bool {
    match e {
        NSExpression::KeyPath(_) | NSExpression::EvaluatedObject => true,
        NSExpression::Function {
            function,
            operand: Some(_),
            arguments,
            ..
        } => function == KEY_PATH && matches!(&arguments[..], [keys] if is_specifier(keys)),
        _ => false,
    }
}

/*
is_of_a_selector says whether only expressionForFunction:selectorName:arguments: makes a valueForKeyPath: with that argument, so that it is one even without a class_name.

A format has the keys, a string, SELF, a variable, an item of a key path, x.keys[0], or another expression there, and never a whole key path: the keys that one ends with are read from what is before the dot.
*/
pub(crate) fn is_of_a_selector(argument: &NSExpression) -> bool {
    match argument {
        NSExpression::KeyPath(_) => true,
        NSExpression::Function {
            function,
            operand: Some(_),
            arguments,
            class_name: None,
        } => function == KEY_PATH && matches!(&arguments[..], [keys] if is_specifier(keys)),
        _ => false,
    }
}

// is_key says whether the argument of a valueForKeyPath: is a key or keys written out, with or without subscripts, and not an expression whose value is the key.
fn is_key(mut argument: &NSExpression) -> bool {
    while let Some((of, _)) = subscripted(argument) {
        argument = of;
    }
    matches!(argument, NSExpression::KeyPath(_) | NSExpression::EvaluatedObject | NSExpression::ConstantValue(Value::String(_))) || is_specifier(argument) || key_of_word(argument).is_some()
}

// links is how many nodes of the tree the argument of a valueForKeyPath: is: a key or a subscript each.
fn links(mut argument: &NSExpression) -> usize {
    if !is_key(argument) {
        return 1;
    }
    let mut subscripts = 0;
    while let Some((of, _)) = subscripted(argument) {
        subscripts += 1;
        argument = of;
    }
    subscripts
        + match argument {
            NSExpression::Unnamed { text: path, .. } | NSExpression::KeyPath(path) => count(path),
            _ => 1,
        }
}

// subscripted is what an expression is a subscript of, and which one, if it is one.
fn subscripted(e: &NSExpression) -> Option<(&NSExpression, &NSExpression)> {
    match e {
        NSExpression::Function {
            function, operand: None, arguments, ..
        } if function == SUBSCRIPT => match &arguments[..] {
            [of, index] => Some((of, index)),
            _ => None,
        },
        _ => None,
    }
}

// object is SELF.
fn object() -> Expr {
    Expr::Bare {
        span: NOWHERE,
        name: "SELF".to_string(),
    }
}

// keys is the keys of a key path, read from an expression, or from the object.
fn keys(from: Option<Expr>, path: &str) -> Expr {
    let mut names = path.split('.');
    let mut e = from.unwrap_or_else(|| Expr::Bare {
        span: NOWHERE,
        name: first_key(names.next().unwrap_or_default()),
    });
    for name in names {
        e = Expr::Key {
            span: NOWHERE,
            base: Box::new(e),
            key: later_key(name),
            quoted: false,
        };
    }
    e
}
