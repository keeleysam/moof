/*!
predicateFormat: a predicate or an expression as text, exactly as NSPredicate writes it on a release.

It is a function of the view, which is Apple's own tree, and of the release. It doesn't read the source, and it isn't the canonical format: Apple's text can read back as another predicate (the real 1.0 is written 1), or not at all.
*/

use std::fmt;

use crate::foundation::behavior::{
    ARGUMENTS_OVER_LINES, DATE_DESCRIPTION, FEWER_RESERVED_WORDS, LONG_ARGUMENTS_OVER_LINES, OPTION_L_LAST, OPTION_W_UNNAMED, SHORT_DATES, TOKENMATCHES_IS_A_KEY, UTI_OPERATORS_ARE_KEYS, WRITTEN_NIL,
};
use crate::foundation::compiled;
use crate::foundation::date::Date;
use crate::foundation::description::{of_data, of_date};
use crate::foundation::encoding::{refused, MAX_BYTES};
use crate::foundation::error::{PredicateCompileError, Warning};
use crate::foundation::eval::{assigns, cast_target, folded, reduced};
use crate::foundation::expression::CompiledExpression;
use crate::foundation::gofmt::describe_real;
use crate::foundation::lexer::is_reserved;
use crate::foundation::parser::{walk, Expr, IndexKey, Node, Pred, Span, BITWISE, CAST_CALL};
use crate::foundation::release::{Release, ReleaseRequest};
use crate::foundation::set::Apart;
use crate::foundation::value::{num, Decimal, Value};
use crate::foundation::view::{self, wire, NSCompoundPredicateType, NSExpression, NSPredicate, KEY_PATH, SPECIFIER, SUBSCRIPT, WORD_OPTION};

/// ORDER_OF_A_SET is what a text with two items of a set differs by. By chance it can be the same.
const ORDER_OF_A_SET: &str = "another order for the items of a set";

/// ONE_LINE is how long arguments can be on 10.4 to be written on one line, with the commas between them and without the parentheses.
const ONE_LINE: usize = 77;

/// HALF is what a string has for half of a surrogate pair.
const HALF: char = '\u{fffd}';

const AN_NSNULL: &str = "an NSNull for a null that was passed in, and writes it <null>";

const PAST_64_BITS: &str = "another number for a whole number past 64 bits";

impl compiled::NSPredicate {
    /// predicate_format is predicateFormat, the text NSPredicate has for the predicate on its release. canonical_format is the one that always reads back as the same predicate.
    pub fn predicate_format(&self) -> String {
        self.text_up_to(usize::MAX).expect("a compiled predicate has a text").text
    }

    /// predicate_format_warnings is text-differs for each part of predicate_format that the release is known to write otherwise, and text-unconfirmed for each that it wasn't seen to write.
    pub fn predicate_format_warnings(&self) -> Vec<Warning> {
        let mut warnings = self.text_differences();
        warnings.append(&mut self.text_up_to(usize::MAX).expect("a compiled predicate has a text").warnings);
        warnings
    }

    fn text_up_to(&self, max: usize) -> Result<AppleText, PredicateCompileError> {
        // the nesting was checked when it was compiled
        self.text_at(Node::Pred(&self.tree), true, max)
    }

    // text_at is the text of a node of the tree. With assigns an assignment is written, and otherwise what is assigned, in a list.
    pub(crate) fn text_at(&self, node: Node, assigns: bool, max: usize) -> Result<AppleText, PredicateCompileError> {
        Writer::new(self.release, max, usize::MAX).written(|w| w.node(&self.shown_at(node, assigns)))
    }

    /**
    text_differences is text-differs, or text-unconfirmed, for each thing that the predicate's view shows otherwise than NSPredicate has it, so that its text is different too.

    The view can't say so itself: it has the nil and the real that this library has. What the predicate was compiled from can.
    */
    pub(crate) fn text_differences(&self) -> Vec<Warning> {
        // one that was read from an encoding has no places in its format until it is compiled again
        let mut needs_places = false;
        if self.tree.span().end == 0 {
            walk(Node::Pred(&self.tree), &mut |n| {
                needs_places |= match n {
                    Node::Expr(Expr::Lit {
                        val: Value::Null | Value::Real(_), ..
                    }) => true,
                    Node::Expr(Expr::Lit { val: Value::String(s), .. }) => s.contains(HALF),
                    _ => false,
                };
            });
        }
        let source = self.source.as_ref().filter(|_| needs_places);
        match source.and_then(|s| compiled::NSPredicate::recompile(s, &ReleaseRequest::Named(self.release.name())).ok()) {
            Some(again) => again.text_differences_at(Node::Pred(&again.tree)),
            None => self.text_differences_at(Node::Pred(&self.tree)),
        }
    }

    // text_differences_at is text_differences for a node of the tree, which has places if the tree does.
    pub(crate) fn text_differences_at(&self, node: Node) -> Vec<Warning> {
        let version = self.release.version();
        let mut different: Vec<&str> = Vec::new();
        let mut unknown = false;
        let source: Option<Vec<char>> = self.source.as_ref().map(|s| s.format.chars().collect());
        let written = |span: Span| source.as_ref().map(|s| s[span.start..span.end].iter().collect::<String>());
        let is_argument = |span: Span| self.nulls.binary_search(&span.start).is_ok();
        // what a constant is cast from that has no part in the text
        let mut within: Option<&Expr> = None;
        walk(node, &mut |n| {
            let is_within = matches!((n, within), (Node::Expr(e), Some(of)) if std::ptr::eq(e, of));
            match n {
                Node::Expr(Expr::Call { name, args, .. }) if is_within || name == "CAST" && self.source.is_some() && self.hides_digits(args) => within = args.first(),
                // its negative is a real there too
                Node::Expr(Expr::Neg { x, .. }) if is_within || matches!(reduced(x, version), Some(Value::Decimal(_))) => within = Some(x),
                _ => {}
            }
            let what = match n {
                // a number that the release has otherwise is another one there too
                Node::Expr(Expr::Lit { val: Value::Real(f), .. }) if is_within && *f > 0.0 && version >= [10, 13, 0] => None,
                Node::Expr(Expr::Call { .. }) if is_within => None,
                Node::Expr(Expr::Lit { val: Value::Null, span }) => {
                    // one without a source doesn't know which it was
                    if self.source.is_none() && WRITTEN_NIL.on(version) {
                        unknown = true;
                    }
                    // a null argument, or on 10.4 one that was filled in for a variable
                    let is_filled = || WRITTEN_NIL.on(version) && written(*span).is_some_and(|w| w.starts_with('$'));
                    (is_argument(*span) || is_filled()).then_some(AN_NSNULL)
                }
                Node::Expr(Expr::Index { key: IndexKey::Bare { span, .. }, .. }) if is_argument(*span) => Some(AN_NSNULL),
                Node::Expr(Expr::Lit { val: Value::Real(_), span }) => {
                    let is_whole = written(*span).is_some_and(|w| is_past_64_bits(&w, version));
                    is_whole.then_some(PAST_64_BITS)
                }
                Node::Expr(Expr::Lit { val: Value::String(s), span }) => {
                    let written = |is: fn(&str) -> bool| written(*span).is_some_and(|w| is(&w));
                    // the CAST of a whole number has it as a string
                    if version < [10, 13, 0] && written(|w| Decimal::whole(w).is_some()) {
                        Some(PAST_64_BITS)
                    } else {
                        let is_half = version < [10, 6, 0] && s.contains(HALF) && written(|w| w.contains('\\'));
                        is_half.then_some("half of a surrogate pair in a string")
                    }
                }
                Node::Expr(e @ Expr::Call { name, args, .. }) if name == "CAST" && self.source.is_some() && folded(e) => self.casts_otherwise(e, args).then_some("another constant for a CAST"),
                // NSPredicate reads it as an option of LIKE and the others that are words, and this library as none
                Node::Pred(Pred::Comparison(c)) if c.modifier.contains('w') && c.op.starts_with(|first: char| first.is_ascii_uppercase()) => {
                    let kept = view::kept_options(&c.op, version) & WORD_OPTION != 0;
                    kept.then_some("the option w")
                }
                Node::Pred(Pred::Comparison(c)) if self.keeps_between(c) => Some("two comparisons for a BETWEEN with this many others in it"),
                _ => None,
            };
            if let Some(what) = what.filter(|what| !different.contains(what)) {
                different.push(what);
            }
        });
        let unknown = unknown.then(|| warning("text-unconfirmed", self.release, "a nil, which is <null> if it was filled in for a variable"));
        // the view of an assignment has only its text, so what is to be said about that is said here
        let mut warnings: Vec<Warning> = different.iter().map(|what| warning("text-differs", self.release, what)).chain(unknown).collect();
        if assigns(node) {
            warnings.append(&mut self.text_at(node, false, usize::MAX).expect("a compiled predicate has a text").warnings);
        }
        warnings
    }

    // hides_digits says whether a CAST, given its arguments, is of a decimal number and to something whose text doesn't have the digits that this library has otherwise: a string, which has them all here too, or a date.
    fn hides_digits(&self, args: &[Expr]) -> bool {
        let version = self.release.version();
        let from = args.first().and_then(|e| reduced(e, version));
        match cast_target(args) {
            Some("NSString") => matches!(from, Some(Value::Decimal(_))),
            Some("NSDate") => matches!(from, Some(Value::Decimal(_))) || matches!(from, Some(Value::Real(_))),
            _ => false,
        }
    }

    // casts_otherwise says whether NSPredicate makes another constant of a CAST of constants, given its arguments too. It reads words as a date, has the day and the time of a date by its own calendar, rounds it to the nearest millisecond, and has every digit of a decimal number.
    fn casts_otherwise(&self, cast: &Expr, args: &[Expr]) -> bool {
        let version = self.release.version();
        let to = cast_target(args).unwrap_or_default();
        match (reduced(&args[0], version), reduced(cast, version)) {
            (Some(Value::Date(d)), Some(Value::String(_))) => described_otherwise(d, version).is_some(),
            // the year, which is another one in another time zone if it is less than a day away
            (Some(Value::Date(d)), Some(Value::Decimal(_))) => {
                let year = |days: i64| of_date(Date::new(d.seconds() + days * 86_400, 0), version).split('-').next().map(str::to_string);
                DATE_DESCRIPTION.on(version) && year(-1) != year(1)
            }
            // a date so far away has a text of its own, but not when it is cast to a date again
            (Some(from), Some(Value::Date(d))) => matches!(from, Value::Date(_)) && !d.has_text(),
            (Some(_), Some(Value::Decimal(d))) => d.text != describe_real(d.double),
            // it leaves a CAST to Class alone too, and so one of that. What else isn't a constant here is asked about on its own.
            (Some(_), None) => to != "Class",
            _ => false,
        }
    }

    /// text_for_call is predicate_format and its warnings for call_json, which fails with text-too-long past the length an encoding can have.
    pub(crate) fn text_for_call(&self) -> Result<AppleText, PredicateCompileError> {
        let mut written = self.text_up_to(MAX_BYTES)?;
        written.warnings.splice(..0, self.text_differences());
        Ok(written)
    }
}

impl CompiledExpression {
    /// description is the text NSExpression has for the expression on its release, which is also what predicateFormat has for it in a predicate.
    pub fn description(&self) -> String {
        self.text().text
    }

    /// description_warnings are those that predicate_format_warnings has for the expression in a predicate.
    pub fn description_warnings(&self) -> Vec<Warning> {
        let mut warnings = self.text_differences();
        warnings.append(&mut self.text().warnings);
        warnings
    }

    fn text(&self) -> AppleText {
        self.written()
    }
}

/// A predicate is displayed as its predicate_format. canonical_format is the text that always reads back.
impl fmt::Display for compiled::NSPredicate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.predicate_format())
    }
}

/// An expression is displayed as its description.
impl fmt::Display for CompiledExpression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.description())
    }
}

impl NSPredicate {
    /**
    predicate_format is predicateFormat as a release has it, with the warnings about it. The view can have parts that can't be compiled yet. It fails where the release can't be resolved, or the view isn't one that NSPredicate can have.

    The warnings are those about what the view has. One that came from a compiled predicate doesn't show everything that NSPredicate has otherwise, such as an NSNull that was passed in, which is a nil here. compiled::NSPredicate::predicate_format_warnings of that predicate has those.
    */
    pub fn predicate_format(&self, release: &ReleaseRequest) -> Result<AppleText, PredicateCompileError> {
        of_view(release, usize::MAX, |w| w.predicate(self))
    }
}

impl NSExpression {
    /// description is the text of the expression as a release has it, with the warnings about it. It fails as NSPredicate::predicate_format does, and leaves out the same warnings, which CompiledExpression::description_warnings has.
    pub fn description(&self, release: &ReleaseRequest) -> Result<AppleText, PredicateCompileError> {
        of_view(release, usize::MAX, |w| w.expression(self))
    }
}

/// assignment is the text of a variable that is given a value.
pub(crate) fn assignment(variable: &NSExpression, value: &NSExpression, release: Release) -> String {
    let text = Writer::new(release, usize::MAX, usize::MAX).written(|w| {
        w.expression(variable)?;
        w.push(" := ")?;
        w.operand("", value)
    });
    text.map_or_else(|_| String::new(), |t| t.text)
}

/// of_text is the text of a view that is itself given as text, which nests that many levels.
pub(crate) fn of_text(view: &str, levels: usize, release: &ReleaseRequest) -> Result<AppleText, PredicateCompileError> {
    let node = wire::view(view, levels)?;
    of_view(release, MAX_BYTES, |w| w.node(&node))
}

fn of_view(release: &ReleaseRequest, max: usize, write: impl FnOnce(&mut Writer) -> R) -> Result<AppleText, PredicateCompileError> {
    // that a release behaves as another one isn't worth a warning, since the recorded ones near it write the same
    let (_, release, _) = compiled::choose(release)?;
    Writer::new(release, max, view::MAX_HEIGHT).written(write)
}

/// AppleText is the text that NSPredicate has for a view on a release, with the warnings about it. Displaying it gives the text.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct AppleText {
    pub text: String,
    /// text-differs for each part that the release is known to write otherwise, and text-unconfirmed for each that it wasn't seen to write
    pub warnings: Vec<Warning>,
}

impl fmt::Display for AppleText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Stop is why writing ends early.
enum Stop {
    TooLong,
    Refused(Box<PredicateCompileError>),
}

impl From<PredicateCompileError> for Stop {
    fn from(e: PredicateCompileError) -> Stop {
        Stop::Refused(Box::new(e))
    }
}

type R = Result<(), Stop>;

fn warning(code: &'static str, release: Release, what: &str) -> Warning {
    Warning::new(code, vec![("release", release.name()), ("what", what.to_string())])
}

struct Writer {
    out: String,
    release: Release,
    version: [u32; 3],
    /// how long the text can get, in bytes
    max: usize,
    /// how many levels of nodes there still can be
    levels: usize,
    /// whether the arguments of a call are known to be on one line
    one_line: bool,
    /// what is written that the release writes otherwise, or wasn't seen to write
    warnings: Vec<(&'static str, &'static str)>,
}

impl Writer {
    fn new(release: Release, max: usize, levels: usize) -> Writer {
        Writer {
            out: String::new(),
            release,
            version: release.version(),
            max,
            levels,
            one_line: false,
            warnings: Vec::new(),
        }
    }

    fn written(mut self, write: impl FnOnce(&mut Writer) -> R) -> Result<AppleText, PredicateCompileError> {
        match write(&mut self) {
            Ok(()) => {}
            Err(Stop::TooLong) => return Err(refused("text-too-long", &[("max", self.max.to_string())])),
            Err(Stop::Refused(e)) => return Err(*e),
        }
        Ok(AppleText {
            warnings: self.warnings.iter().map(|(code, what)| warning(code, self.release, what)).collect(),
            text: self.out,
        })
    }

    fn push(&mut self, text: &str) -> R {
        if text.len() > self.max - self.out.len() {
            return Err(Stop::TooLong);
        }
        self.out.push_str(text);
        Ok(())
    }

    fn warn(&mut self, code: &'static str, what: &'static str) {
        if !self.warnings.contains(&(code, what)) {
            self.warnings.push((code, what));
        }
    }

    fn unconfirmed(&mut self, what: &'static str) {
        self.warn("text-unconfirmed", what);
    }

    fn node(&mut self, node: &wire::Node) -> R {
        match node {
            wire::Node::Predicate(p) => self.predicate(p),
            wire::Node::Expression(e) => self.expression(e),
        }
    }

    // each writes what one does for every item, with a separator between them.
    fn each<T>(&mut self, items: impl IntoIterator<Item = T>, separator: &str, mut one: impl FnMut(&mut Writer, T) -> R) -> R {
        for (i, item) in items.into_iter().enumerate() {
            if i > 0 {
                self.push(separator)?;
            }
            one(self, item)?;
        }
        Ok(())
    }

    fn deeper(&mut self) -> R {
        self.levels = self.levels.checked_sub(1).ok_or_else(view::too_deep)?;
        Ok(())
    }

    fn predicate(&mut self, p: &NSPredicate) -> R {
        self.deeper()?;
        match p {
            NSPredicate::Constant(value) => self.push(if *value { "TRUEPREDICATE" } else { "FALSEPREDICATE" })?,
            NSPredicate::Compound(c) => {
                // a NOT of more than one can be made, and has them joined by its word
                let is_not = c.compound_predicate_type == NSCompoundPredicateType::Not;
                let word = view::compound_word(c)?;
                match &c.subpredicates[..] {
                    [one] if is_not => {
                        self.push("NOT ")?;
                        self.subpredicate(one)?;
                    }
                    [] => {
                        // 10.4 raises for one
                        if self.version < [10, 5, 0] {
                            self.unconfirmed("an AND or OR of no predicates");
                        }
                        self.push(if word == "AND" { "TRUEPREDICATE" } else { "FALSEPREDICATE" })?;
                    }
                    [one] => self.predicate(one)?,
                    all => self.each(all, &format!(" {word} "), |w, p| w.subpredicate(p))?,
                }
            }
            NSPredicate::Comparison(c) => {
                let (qualifier, operator) = view::operator_words(c)?;
                let options = view::option_bits(c, WORD_OPTION)?;
                if self.version[0] == 10 && self.version[1] == 4 && matches!(operator, "BETWEEN" | "CONTAINS") {
                    self.unconfirmed("the operators BETWEEN and CONTAINS");
                }
                self.push(qualifier)?;
                self.push(if qualifier.is_empty() { "" } else { " " })?;
                self.expression(&c.left_expression)?;
                self.push(" ")?;
                self.push(operator)?;
                self.options(operator, options)?;
                self.push(" ")?;
                self.expression(&c.right_expression)?;
            }
        }
        self.levels += 1;
        Ok(())
    }

    // subpredicate is one in a compound, with parentheses if it is one too, whether they are needed or not.
    fn subpredicate(&mut self, p: &NSPredicate) -> R {
        if !matches!(p, NSPredicate::Compound(_)) {
            return self.predicate(p);
        }
        self.push("(")?;
        self.predicate(p)?;
        self.push(")")
    }

    fn options(&mut self, operator: &str, options: u64) -> R {
        let options = options & view::kept_options(operator, self.version);
        let order = if OPTION_L_LAST.on(self.version) {
            [('c', 1), ('d', 2), ('n', 4), ('l', 8), ('w', WORD_OPTION)]
        } else {
            [('c', 1), ('d', 2), ('l', 8), ('n', 4), ('w', WORD_OPTION)]
        };
        // an option that has no letter still has the brackets
        if options == 0 {
            return Ok(());
        }
        let no_w = matches!(operator, "<" | "<=" | ">" | ">=") || OPTION_W_UNNAMED.on(self.version) && matches!(operator, "==" | "!=");
        let letters: String = order
            .iter()
            .filter(|(letter, bit)| options & bit != 0 && !(*letter == 'w' && no_w))
            .map(|(letter, _)| *letter)
            .collect();
        self.push("[")?;
        self.push(&letters)?;
        self.push("]")
    }

    fn expression(&mut self, e: &NSExpression) -> R {
        self.deeper()?;
        // these came with 10.5, and TERNARY with 10.6
        let since = match e {
            NSExpression::UnionSet { .. } | NSExpression::IntersectSet { .. } | NSExpression::MinusSet { .. } => [10, 5, 0],
            NSExpression::Conditional { .. } => [10, 6, 0],
            _ => [0; 3],
        };
        if self.version < since {
            self.unconfirmed("TERNARY, UNION, INTERSECT and MINUS");
        }
        if let Err(e) = view::check_class(e) {
            return Err(Stop::Refused(Box::new(e)));
        }
        match e {
            NSExpression::ConstantValue(value) => self.constant(value)?,
            NSExpression::EvaluatedObject => self.push("SELF")?,
            NSExpression::Variable(name) => {
                self.push("$")?;
                self.word(name)?;
            }
            NSExpression::KeyPath(path) => self.path(path)?,
            NSExpression::Unnamed { class_name, text, .. } if class_name == SPECIFIER.0 => self.path(text)?,
            NSExpression::Unnamed { text, .. } => self.push(text)?,
            NSExpression::Function {
                function,
                operand,
                arguments,
                class_name,
            } => self.function(function, operand.as_deref(), arguments, class_name.is_some())?,
            NSExpression::Aggregate(items) => {
                self.push("{")?;
                self.each(items, ", ", |w, e| w.expression(e))?;
                self.push("}")?;
            }
            NSExpression::Subquery { collection, variable, predicate } => {
                self.push("SUBQUERY(")?;
                self.expression(collection)?;
                self.push(", $")?;
                self.word(variable)?;
                self.push(", ")?;
                self.predicate(predicate)?;
                self.push(")")?;
            }
            NSExpression::UnionSet { left_expression, right_expression } => self.sides(left_expression, " UNION ", right_expression)?,
            NSExpression::IntersectSet { left_expression, right_expression } => self.sides(left_expression, " INTERSECT ", right_expression)?,
            NSExpression::MinusSet { left_expression, right_expression } => self.sides(left_expression, " MINUS ", right_expression)?,
            NSExpression::AnyKey => self.push("ANYKEY")?,
            NSExpression::Conditional {
                predicate,
                true_expression,
                false_expression,
            } => {
                self.push("TERNARY(")?;
                self.predicate(predicate)?;
                self.push(", ")?;
                self.sides(true_expression, ", ", false_expression)?;
                self.push(")")?;
            }
        }
        self.levels += 1;
        Ok(())
    }

    fn sides(&mut self, left: &NSExpression, between: &str, right: &NSExpression) -> R {
        self.expression(left)?;
        self.push(between)?;
        self.expression(right)
    }

    fn function(&mut self, name: &str, operand: Option<&NSExpression>, arguments: &[NSExpression], by_selector: bool) -> R {
        // a function that is an operator is written as one, without its operand
        if operand.is_some() && self.version[0] < 27 && (operator(name).is_some() || matches!(name, "onesComplement:" | SUBSCRIPT)) {
            self.unconfirmed("an operator that has an operand of its own");
        }
        match (name, operand, arguments) {
            (KEY_PATH, Some(operand), [argument]) if !by_selector && !view::is_of_a_selector(argument) => {
                let is_specifier = matches!(argument, NSExpression::Unnamed { class_name, .. } if class_name == SPECIFIER.0);
                if !(is_specifier && *operand == NSExpression::EvaluatedObject) {
                    self.expression(operand)?;
                    self.push(".")?;
                }
                self.expression(argument)
            }
            // the parentheses are around the ~ too, ~(a + 1) is written (~a + 1)
            ("onesComplement:", _, [argument, ..]) => self.operand("~", argument),
            (SUBSCRIPT, _, [of, index, ..]) => {
                self.operand("", of)?;
                self.push("[")?;
                self.expression(index)?;
                self.push("]")
            }
            (_, _, [left, right, ..]) if operator(name).is_some() => {
                self.operand("", left)?;
                self.push(" ")?;
                self.push(operator(name).unwrap_or_default())?;
                self.push(" ")?;
                self.operand("", right)
            }
            (_, Some(operand), _) => {
                self.push("FUNCTION(")?;
                self.expression(operand)?;
                self.push(", \"")?;
                self.push(name)?;
                self.push(if arguments.is_empty() { "\"" } else { "\" , " })?;
                self.each(arguments, ", ", |w, e| w.expression(e))?;
                self.push(")")
            }
            // the parser makes a constant of this, and a view can't have a date so far away as one
            (CAST_CALL, None, [NSExpression::ConstantValue(seconds), NSExpression::ConstantValue(Value::String(to))])
                if to == "NSDate" && num(seconds).is_some_and(|(s, _)| !Date::from_seconds(s).has_text()) =>
            {
                self.date(num(seconds).unwrap_or_default().0)
            }
            (CAST_CALL, None, _) => self.call("CAST", arguments),
            _ => self.call(name, arguments),
        }
    }

    // operand is a side of an operator with what comes before it, in parentheses if it has an operator too, whether they are needed or not.
    fn operand(&mut self, before: &str, e: &NSExpression) -> R {
        let grouped = matches!(e, NSExpression::Function { function, arguments, .. } if operator(function).is_some() && arguments.len() > 1);
        self.push(if grouped { "(" } else { "" })?;
        self.push(before)?;
        self.expression(e)?;
        self.push(if grouped { ")" } else { "" })
    }

    fn call(&mut self, name: &str, arguments: &[NSExpression]) -> R {
        self.push(name)?;
        if ARGUMENTS_OVER_LINES.on(self.version) {
            return self.lines(arguments);
        }
        if self.one_line || !LONG_ARGUMENTS_OVER_LINES.on(self.version) {
            return self.line(arguments);
        }
        // it is tried on one line, up to about where it gets too long, so that no call is written more than twice
        let (start, max, levels) = (self.out.len(), self.max, self.levels);
        self.max = max.min(start + 4 * (ONE_LINE + 2));
        self.one_line = true;
        let tried = self.line(arguments);
        self.one_line = false;
        (self.max, self.levels) = (max, levels);
        if let Err(Stop::Refused(_)) = tried {
            return tried;
        }
        if tried.is_ok() {
            // without the parentheses
            if self.out[start..].encode_utf16().count() - 2 <= ONE_LINE {
                return Ok(());
            }
        }
        self.out.truncate(start);
        self.lines(arguments)
    }

    fn line(&mut self, arguments: &[NSExpression]) -> R {
        self.push("(")?;
        self.each(arguments, ", ", |w, e| w.expression(e))?;
        self.push(")")
    }

    // lines is the arguments as an NSArray describes itself. What is in one of them isn't indented further.
    fn lines(&mut self, arguments: &[NSExpression]) -> R {
        self.push("(\n")?;
        // 10.4 has a space at the end of the line
        let separator = if LONG_ARGUMENTS_OVER_LINES.on(self.version) { ", \n" } else { ",\n" };
        self.each(arguments, separator, |w, e| {
            w.push("    ")?;
            w.expression(e)
        })?;
        self.push(if arguments.is_empty() { ")" } else { "\n)" })
    }

    fn path(&mut self, path: &str) -> R {
        self.each(path.split('.'), ".", |w, key| w.word(key))
    }

    // word is a key or the name of a variable, with a # before one that is a reserved word.
    fn word(&mut self, word: &str) -> R {
        if reserved(word, self.version) {
            self.push("#")?;
        }
        self.push(word)
    }

    // constant is a constant on its own. In a collection a date has its description instead.
    fn constant(&mut self, value: &Value) -> R {
        match value {
            Value::Null => self.push("nil"),
            Value::Date(d) => self.date(d.as_seconds()),
            other => self.item(other),
        }
    }

    // date is a date by its seconds from the reference date, with six digits after the point.
    fn date(&mut self, seconds: f64) -> R {
        let mut digits = if seconds.is_nan() { "nan".to_string() } else { format!("{seconds:.6}") };
        if SHORT_DATES.on(self.version) {
            digits.truncate(254);
        }
        self.push(&format!("CAST({digits}, \"NSDate\")"))
    }

    // item is a value in a collection.
    fn item(&mut self, value: &Value) -> R {
        match value {
            Value::Null => self.push("<null>"),
            Value::Bool(b) => self.push(if *b { "1" } else { "0" }),
            Value::Int(i) => self.push(&i.to_string()),
            Value::Real(f) => self.push(&describe_real(*f)),
            Value::String(s) => self.string(s),
            Value::Date(d) => {
                let rounded = rounded(*d);
                if let Some(what) = described_otherwise(*d, self.version) {
                    self.warn("text-differs", what);
                }
                if rounded.seconds() != d.seconds() && self.version[0] < 27 {
                    self.unconfirmed("a date in a collection that is within a millisecond of the next second");
                }
                self.push(&of_date(*d, self.version))
            }
            Value::Data(bytes) => self.push(&of_data(bytes, self.version)),
            Value::Symbol(_) | Value::Decimal(_) | Value::Char(_) => unreachable!("no expression has one as its constant"),
            Value::Array(items) => {
                self.push("{")?;
                self.each(items, ", ", |w, v| w.item(v))?;
                self.push("}")
            }
            Value::Set(s) => {
                let items = s.items(Apart::of(self.version));
                if items.len() > 1 {
                    self.warn("text-differs", ORDER_OF_A_SET);
                }
                self.push("{")?;
                self.each(items.iter(), ", ", |w, v| w.item(v))?;
                self.push("}")
            }
            Value::Dictionary(items) => {
                if items.len() > 1 {
                    self.unconfirmed("the order of the keys of a dictionary");
                }
                self.push("{")?;
                self.each(items, ", ", |w, (key, v)| {
                    w.string(key)?;
                    w.push(" = ")?;
                    w.item(v)
                })?;
                self.push("}")
            }
            // only an object and the variables of an evaluation have one, so no text does
            Value::Opaque(o) => self.push(&o.name),
        }
    }

    // string has a backslash before a quote and a backslash, and any other character as it is.
    fn string(&mut self, s: &str) -> R {
        self.push("\"")?;
        for part in s.split_inclusive(['"', '\\']) {
            let end = part.len() - usize::from(part.ends_with(['"', '\\']));
            self.push(&part[..end])?;
            if end < part.len() {
                self.push("\\")?;
                self.push(&part[end..])?;
            }
        }
        self.push("\"")
    }
}

// is_past_64_bits says whether a number that is a real here is written as a whole one, which NSPredicate has as it is, or up to 10.12.6 as the nearest that fits. After a minus sign newer releases have a real too, if it is past the unsigned ones.
fn is_past_64_bits(written: &str, version: [u32; 3]) -> bool {
    let number = written.trim_matches(['-', '(', ')', ' ', '\t', '\n', '\r']);
    if number.starts_with("0x") || number.starts_with("0X") {
        return true;
    }
    let is_real = written.starts_with('-') && version >= [10, 13, 0] && number.parse::<u64>().is_err();
    !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) && !is_real
}

// rounded is a date as its description has it, which is by the nearest millisecond, so that .9995 is the next second.
pub(crate) fn rounded(date: Date) -> Date {
    const MILLISECOND: i64 = 1_000_000;
    let milliseconds = (i64::from(date.nanoseconds()) + MILLISECOND / 2) / MILLISECOND;
    Date::new(date.seconds() + milliseconds / 1000, milliseconds % 1000 * MILLISECOND)
}

// described_otherwise is what a release is known to have in the description of a date that this library doesn't.
fn described_otherwise(date: Date, version: [u32; 3]) -> Option<&'static str> {
    if DATE_DESCRIPTION.on(version) {
        return Some("the time zone of the Mac in the description of a date");
    }
    (version < [10, 9, 0] && of_date(date, version).is_empty()).then_some("a description for a date that is very far away")
}

fn operator(function: &str) -> Option<&'static str> {
    view::ARITHMETIC.iter().chain(&BITWISE).find(|(_, name)| *name == function).map(|(operator, _)| *operator)
}

// reserved says whether a release's NSPredicate has a word in its list of reserved ones, in any case. It isn't the words that its parser reserves: TERNARY, INTERSECT and FETCH aren't in it.
fn reserved(word: &str, version: [u32; 3]) -> bool {
    // a letter that isn't ASCII can have one that is as its upper case, as the ſ of ſelf does
    let upper;
    let word = if word.is_ascii() {
        word
    } else {
        upper = word.to_uppercase();
        &upper
    };
    let is = |words: &[&str]| words.iter().any(|w| w.eq_ignore_ascii_case(word));
    if FEWER_RESERVED_WORDS.on(version) && is(&["FUNCTION", "UNION", "MINUS", "INTERSECTION", "APPLY"]) || TOKENMATCHES_IS_A_KEY.on(version) && is(&["TOKENMATCHES"]) {
        return false;
    }
    is_reserved(word) && !is(&["TERNARY", "INTERSECT", "FETCH"]) || is(&["INTERSECTION"]) || is(&["UTI-EQUALS", "UTI-CONFORMS-TO"]) && !UTI_OPERATORS_ARE_KEYS.on(version)
}
