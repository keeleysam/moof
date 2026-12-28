//! The evaluator, with NSPredicate's semantics.

use crate::foundation::behavior::{self as b, Switch};
use crate::foundation::canonical;
use crate::foundation::compiled::NSPredicate;
use crate::foundation::date::Date;
use crate::foundation::decimal::{Decimal, Digits};
use crate::foundation::description;
use crate::foundation::encoding::by_value;
use crate::foundation::error::{PredicateEvaluationError, Warning};
use crate::foundation::folding::{self, Place, Unicode};
use crate::foundation::host::PredicateHost;
use crate::foundation::lexer::{constant_word, is_position_word, is_value_word, position_word, MARK};
use crate::foundation::messages::render;
use crate::foundation::observe::{NoObserver, PredicateNode, PredicateObserver, SubqueryNode};
use crate::foundation::parser::{
    is_least, is_self as is_self_word, later_key_read, read_by, set_operator, walk, By, Comparison, Expr, IndexKey, Node, Pred, PredicateParseResult, Span, Subquery, Ternary, ASSIGN, CAST_CALL,
    UTI_EQUALS,
};
use crate::foundation::properties;
use crate::foundation::release::{latest_stable, resolve_release, Release, ReleaseRequest};
use crate::foundation::set::{sorted, Apart, Members, Set};
use crate::foundation::value::{num, show, Opaque, Symbol, Value};
use crate::foundation::view::KEY_PATH;
use crate::uregex::{ErrorKind, Flags, Limits, Regex};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;

type R<T> = Result<T, PredicateEvaluationError>;

macro_rules! fail {
    ($code:expr $(, $name:expr => $val:expr)* $(,)?) => {
        Err(PredicateEvaluationError::new($code, $crate::foundation::error::written(&[$(($name, &$val)),*])))
    };
}

// unreadable is the error for using an object that only the caller can read with an operator, a function or a key. locate puts in what the predicate has it from.
#[inline(never)]
fn unreadable(using: &str, o: &Opaque) -> PredicateEvaluationError {
    PredicateEvaluationError::new(
        "value-not-readable",
        vec![("using", using.into()), ("value", "a value".into()), ("type", o.name.clone()), ("id", o.id.to_string())],
    )
}

// readable is that error if one of two values is such an object.
#[inline(never)]
fn readable(using: &str, l: &Value, r: &Value) -> R<()> {
    match (l, r) {
        (Value::Opaque(o), _) | (_, Value::Opaque(o)) => Err(unreadable(using, o)),
        _ => Ok(()),
    }
}

// all_readable is that error if one of the values is such an object.
fn all_readable(using: &str, values: &[Value]) -> R<()> {
    values.iter().try_for_each(|v| readable(using, v, v))
}

/*
locate puts the key path or the variable that an object was read from into the error for it, which came from evaluating a comparison or an expression.

They are evaluated again to find it, but only for this error.
*/
fn locate<'a, 't: 'a, 'e: 'a>(e: &mut PredicateEvaluationError, within: Node<'t>, env: &mut Env<'t, 'e>, object: &'a Value) {
    let Some((_, id)) = e.args.pop_if(|(name, _)| *name == "id") else { return };
    if let (Node::Pred(Pred::Comparison(c)), "compare:") = (within, &*e.args[0].1) {
        e.args[0].1.clone_from(&c.op);
    }
    if let Some(x) = source(&id, within, env, object) {
        e.args[1].1 = canonical::text_of(x);
    }
    e.message = render(e.code, &e.args);
}

// source is the key path or the variable that has the object with a number: the one in the first key path or function that can't be read for it, or else the first that is the object, or else the first with the object in it.
fn source<'a, 't: 'a, 'e: 'a>(id: &str, within: Node<'t>, env: &mut Env<'t, 'e>, object: &'a Value) -> Option<&'t Expr> {
    fn has(v: &Value, id: &str) -> bool {
        match v {
            Value::Opaque(o) => o.id.to_string() == id,
            Value::Array(items) => items.iter().any(|v| has(v, id)),
            Value::Dictionary(items) => items.values().any(|v| has(v, id)),
            Value::Set(s) => s.all().iter().any(|v| has(v, id)),
            _ => false,
        }
    }
    let (mut raises, mut is_it, mut has_it) = (None, None, None);
    walk(within, &mut |n| {
        let Node::Expr(x @ (Expr::Var { .. } | Expr::Bare { .. } | Expr::Key { .. } | Expr::Read { .. } | Expr::Index { .. } | Expr::Call { .. })) = n else {
            return;
        };
        if raises.is_some() || matches!(within, Node::Expr(w) if std::ptr::eq(w, x)) || has_predicate(x) {
            return;
        }
        match eval_expr(x, env, object).as_deref() {
            Ok(_) if matches!(x, Expr::Call { .. }) => {}
            Ok(v) if has(v, id) => _ = if matches!(v, Value::Opaque(_)) { &mut is_it } else { &mut has_it }.get_or_insert(x),
            Err(e) if e.args.last().is_some_and(|(of, n)| *of == "id" && n == id) => raises = Some(x),
            _ => {}
        }
    });
    match raises {
        Some(x) => source(id, Node::Expr(x), env, object),
        None => is_it.or(has_it),
    }
}

// has_predicate says whether an expression has a SUBQUERY or a TERNARY in it, whose predicate can look for an object of its own.
fn has_predicate(e: &Expr) -> bool {
    let mut found = false;
    walk(Node::Expr(e), &mut |n| found |= matches!(n, Node::Pred(_)));
    found
}

/// Variables are the substitution variables a predicate reads as $name, by name.
pub type Variables = BTreeMap<String, Value>;

/// Bound is the values of an evaluation's variables: its own, and those that an earlier call has kept for it. Its own go first.
#[derive(Clone, Copy)]
pub(crate) struct Bound<'e> {
    pub own: &'e Variables,
    pub kept: Option<&'e Variables>,
}

impl<'e> Bound<'e> {
    /// of is the variables of an evaluation without kept ones.
    pub(crate) fn of(own: &'e Variables) -> Bound<'e> {
        Bound { own, kept: None }
    }

    fn get(self, name: &str) -> Option<&'e Value> {
        self.own.get(name).or_else(|| self.kept?.get(name))
    }
}

/**
EvaluationInputs are what an evaluation otherwise takes from the system: the time that now() returns, and the seed of the numbers that random() and randomn: give.

The same seed gives the same numbers for the same predicate and object. A time on its own is one too, so that you can write Some(when) for EvaluationInputs.
*/
#[derive(Clone, Copy, Debug, Default)]
pub struct EvaluationInputs {
    pub now: Option<Date>,
    pub random: Option<u64>,
}

impl std::convert::From<Option<Date>> for EvaluationInputs {
    fn from(now: Option<Date>) -> EvaluationInputs {
        EvaluationInputs { now, random: None }
    }
}

impl EvaluationInputs {
    // item is these for an item of a batch, which has a seed of its own.
    pub(crate) fn item(self, number: usize) -> EvaluationInputs {
        EvaluationInputs {
            random: self.random.map(|seed| seed.wrapping_add(number as u64)),
            ..self
        }
    }
}

/// PredicateOptions are how to evaluate: the release to behave as, what now() returns (None is the system clock), the seed of random() (None is one from the system) and the host hook.
#[derive(Clone, Default)]
pub struct PredicateOptions<'a> {
    pub release: ReleaseRequest,
    pub now: Option<Date>,
    pub random: Option<u64>,
    pub host: Option<&'a dyn PredicateHost>,
}

/// PredicateResult is the outcome of evaluating a predicate: its result or the first error NSPredicate would raise, the warnings (including those about the release chosen), and the release it behaved as. When the release requested can't be resolved, nothing is evaluated: the outcome is that error, and release is the latest stable.
#[derive(Clone, Debug, PartialEq)]
pub struct PredicateResult {
    pub outcome: Result<bool, PredicateEvaluationError>,
    pub warnings: Vec<Warning>,
    pub release: Release,
}

/**
Kept is the value of a variable that a SUBQUERY or := gives, and how much of MAX_KEPT it takes.

A value is copied for each place that has it, where NSPredicate has one object in all of them. So $x := {$x, $x} makes a value twice as large, and so does SUBQUERY({{$x, $x}}, $y, ...). A few of those in one another would take all the memory there is. So what := gives is measured before it is copied, the items of a SUBQUERY that the predicate made are too, and so is each copy that a comparison makes of either. An item that is a part of the object or of the caller's variables isn't measured, however large it is (is_given): all that a format can do with one is to have it as often as it is written.
*/
struct Kept {
    value: Value,
    size: u64,
}

/// MAX_KEPT is how many bytes the values that are measured can take, together with what one comparison makes: the copies of them, and the descriptions of collections. They are about what the values take in memory, and the same on every platform.
const MAX_KEPT: u64 = 32 << 20;

/// MAX_KEPT_LEVELS is how deep such a value can nest, since a SUBQUERY could go on with $x := {$x} for as long as its list is. A request has no value that is as deep.
const MAX_KEPT_LEVELS: u32 = 128;

thread_local! {
    /// the size of all that is kept on this thread, also where a SUBQUERY or a TERNARY will put it back
    static KEPT: Cell<u64> = const { Cell::new(0) };
}

impl Kept {
    fn new(value: Value, size: u64) -> Rc<Kept> {
        KEPT.set(KEPT.get() + size);
        Rc::new(Kept { value, size })
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        KEPT.set(KEPT.get() - self.size);
    }
}

// kept_size is the size of a value for MAX_KEPT, and more than that for one that nests too deep.
fn kept_size(v: &Value, levels: u32) -> u64 {
    let Some(levels) = levels.checked_sub(1) else { return MAX_KEPT + 1 };
    let all = |items: &[Value]| items.iter().map(|v| kept_size(v, levels)).sum::<u64>();
    32 + match v {
        Value::String(s) => s.len() as u64,
        Value::Data(d) => d.len() as u64,
        Value::Array(items) => all(items),
        Value::Set(s) => all(s.all()),
        // a map makes room for some keys at a time
        Value::Dictionary(d) if !d.is_empty() => 600 + d.iter().map(|(k, v)| 32 + k.len() as u64 + kept_size(v, levels)).sum::<u64>(),
        _ => 0,
    }
}

// room fails where a value of a variable doesn't fit in MAX_KEPT anymore, before it is copied.
fn room(name: &str, copied: u64, size: u64) -> R<()> {
    if size > 0 && KEPT.get() + copied + size > MAX_KEPT {
        return fail!("value-too-large", "name" => name);
    }
    Ok(())
}

// Env is what an evaluation reads besides the tree, and where it reports each step.
struct Env<'t, 'e> {
    variables: Bound<'e>,
    /// the variables that SUBQUERYs bind and those that := gave a value, which shadow the ones passed in. There are few, and keeping a copy of all of them costs little.
    vars: Vec<(String, Rc<Kept>)>,
    /// the size of what the comparison that is being evaluated copied from vars, and of the descriptions that it made
    copied: u64,
    /// whether what is evaluated is an expression on its own, and not in a predicate
    alone: bool,
    /// the time, and the seed, which changes with each number that is made of it
    inputs: EvaluationInputs,
    host: Option<&'e dyn PredicateHost>,
    observer: &'e mut dyn PredicateObserver<'t>,
    /// the release to behave as, and its version
    release: Release,
    version: [u32; 3],
    /// the warnings known before evaluating, then those met while evaluating
    warnings: Vec<Warning>,
    /// literals the release reads differently than the newest does, by where they start
    literals: Literals,
    /// where the null arguments are, which are NSNull and not nil
    nulls: &'e [usize],
}

impl<'t, 'e> Env<'t, 'e> {
    // of_compiled is the one for a tree that already holds the literals as the release reads them.
    fn of_compiled(p: &'e NSPredicate, variables: Bound<'e>, inputs: EvaluationInputs, host: Option<&'e dyn PredicateHost>, observer: &'e mut dyn PredicateObserver<'t>) -> Env<'t, 'e> {
        Env {
            variables,
            vars: Vec::new(),
            copied: 0,
            alone: false,
            inputs,
            host,
            observer,
            release: p.release,
            version: p.release.version(),
            warnings: p.warnings.clone(),
            literals: Literals(Vec::new()),
            nulls: &p.nulls,
        }
    }

    // bind gives a variable a value, or with None takes it away, and gives the one that it had.
    fn bind(&mut self, name: &str, value: Option<Rc<Kept>>) -> Option<Rc<Kept>> {
        let at = self.vars.iter().position(|(var, _)| var == name);
        match (at, value) {
            (Some(at), Some(value)) => return Some(std::mem::replace(&mut self.vars[at].1, value)),
            (Some(at), None) => return Some(self.vars.swap_remove(at).1),
            (None, Some(value)) => self.vars.push((name.to_string(), value)),
            (None, None) => {}
        }
        None
    }

    // has says whether the release has a difference.
    fn has(&self, s: &Switch) -> bool {
        s.on(self.version)
    }

    // made notes the descriptions of collections in a value, which take room until the comparison they are made for is over.
    #[inline(never)]
    fn made(&mut self, texts: &Value) {
        self.copied += length_of(texts);
    }

    fn reads(&self) -> Reads {
        Reads {
            no_integers: self.has(&b::NUMBER_PROPERTIES),
            boolean_is_number: self.has(&b::BOOL_VALUE),
            version: self.version,
            now: self.inputs.now,
            used: KEPT.get() + self.copied,
        }
    }

    // decided notes that a switch decided this evaluation.
    fn decided(&mut self, s: &Switch) {
        decided(&mut self.warnings, s);
    }

    // raises is the exception the release raises where the newest doesn't, or raises another.
    fn raises(&mut self, s: &Switch) -> PredicateEvaluationError {
        self.decided(s);
        PredicateEvaluationError::new("release-raises", vec![("release", self.release.name()), ("difference", s.id.to_string())])
    }

    // crashes is the release ending the process.
    fn crashes(&mut self, s: &Switch) -> PredicateEvaluationError {
        self.decided(s);
        PredicateEvaluationError::new("release-crashes", vec![("release", self.release.name())])
    }

    fn now(&self) -> R<Date> {
        match self.inputs.now {
            Some(n) => Ok(n),
            None => current_time(),
        }
    }

    // random is a random number of 31 bits, as random(3) gives them. The numbers are those of SplitMix64.
    #[inline(never)]
    fn random(&mut self) -> R<i64> {
        let seed = match self.inputs.random {
            Some(seed) => seed,
            None => system_seed()?,
        }
        .wrapping_add(0x9e37_79b9_7f4a_7c15);
        self.inputs.random = Some(seed);
        let mixed = (seed ^ seed >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        Ok(((mixed ^ mixed >> 31) >> 33) as i64)
    }
}

// decided adds to warnings that a switch decided something: if its rule is a guess beyond the recorded predicates, that is the warning release-rule-unconfirmed, once per difference.
fn decided(warnings: &mut Vec<Warning>, s: &Switch) {
    if s.unconfirmed && !warnings.iter().any(|w| w.code == "release-rule-unconfirmed" && w.args[0].1 == s.id) {
        warnings.push(Warning::new("release-rule-unconfirmed", vec![("difference", s.id.to_string())]));
    }
}

// system_now is what now() reads where no time is given, or None without a clock.
pub(crate) fn system_now() -> Option<Date> {
    current_time().ok()
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
fn current_time() -> R<Date> {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    Ok(Date::new(d.as_secs() as i64 - 978_307_200, i64::from(d.subsec_nanos())))
}

// In a browser there is no system clock for std, so the caller passes PredicateOptions::now.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
fn current_time() -> R<Date> {
    fail!("now-not-supplied")
}

// std takes the keys of its hash maps from the system, and they are different each time.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
fn system_seed() -> R<u64> {
    use std::hash::{BuildHasher, Hasher};
    Ok(std::collections::hash_map::RandomState::new().build_hasher().finish())
}

// Nor are there random numbers for std in a browser: its hash maps have the same keys each time there.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
fn system_seed() -> R<u64> {
    fail!("random-not-supplied")
}

impl PredicateParseResult {
    /// evaluate evaluates the predicate against object, with variables for its $names.
    pub fn evaluate(&self, object: &Value, variables: &Variables, options: &PredicateOptions) -> PredicateResult {
        self.evaluate_observed(object, variables, options, &mut NoObserver)
    }

    /// evaluate_observed is evaluate, reporting each step to observer.
    pub fn evaluate_observed<'t>(&'t self, object: &Value, variables: &Variables, options: &PredicateOptions, observer: &mut dyn PredicateObserver<'t>) -> PredicateResult {
        let (release, mut warnings) = match resolve_release(&options.release) {
            Ok(r) => r,
            Err(e) => {
                return PredicateResult {
                    outcome: Err(PredicateEvaluationError::new(e.code, e.args)),
                    warnings: Vec::new(),
                    release: latest_stable(),
                }
            }
        };
        let literals = match before_evaluating(&self.root, self.format(), release, &mut warnings) {
            Ok(l) => l,
            Err(e) => return PredicateResult { outcome: Err(e), warnings, release },
        };
        let env = Env {
            variables: Bound::of(variables),
            vars: Vec::new(),
            copied: 0,
            alone: false,
            inputs: EvaluationInputs {
                now: options.now,
                random: options.random,
            },
            host: options.host,
            observer,
            release,
            version: release.version(),
            warnings,
            literals,
            nulls: &self.nulls,
        };
        evaluate_tree(&self.root, env, object)
    }
}

// evaluate_compiled evaluates a predicate whose tree already holds the literals as its release reads them (compiled.rs).
pub(crate) fn evaluate_compiled<'t>(
    p: &'t NSPredicate,
    object: &Value,
    variables: Bound,
    inputs: EvaluationInputs,
    host: Option<&dyn PredicateHost>,
    observer: &mut dyn PredicateObserver<'t>,
) -> PredicateResult {
    evaluate_tree(&p.tree, Env::of_compiled(p, variables, inputs, host, observer), object)
}

// evaluate_expression gives the value of an expression of a predicate, with whether it is an NSNull, and the warnings with those met on the way.
pub(crate) fn evaluate_expression(p: &NSPredicate, expression: &Expr, object: &Value, variables: Bound, inputs: EvaluationInputs) -> (R<(bool, Value)>, Vec<Warning>) {
    let mut observer = NoObserver;
    let mut env = Env::of_compiled(p, variables, inputs, None, &mut observer);
    env.alone = true;
    // one that is assigned isn't missing
    let missing = if assigns(Node::Expr(expression)) { Ok(()) } else { substitute_first(&p.tree, &mut env) };
    let value = match missing.and_then(|()| eval_held(expression, &mut env, object).map(|(v, held)| (held && v.is_nil(), v.into_owned()))) {
        Ok(v) => Ok(v),
        Err(mut e) => {
            locate(&mut e, Node::Expr(expression), &mut env, object);
            Err(e)
        }
    };
    (value, env.warnings)
}

fn evaluate_tree<'t>(root: &'t Pred, mut env: Env<'t, '_>, object: &Value) -> PredicateResult {
    let outcome = substitute_first(root, &mut env).and_then(|()| match eval_pred(root, &mut env, object) {
        (_, Some(e)) => Err(e),
        (result, None) => Ok(result),
    });
    PredicateResult {
        outcome,
        warnings: env.warnings,
        release: env.release,
    }
}

/// NOT_IGNORES is the warning of ignored_predicates.
const NOT_IGNORES: &str = "not-ignores-predicates";

// ignored_predicates warns about a NOT of several predicates, which looks only at the first. There is one warning for each number of them.
pub(crate) fn ignored_predicates(root: &Pred, warnings: &mut Vec<Warning>) {
    walk(Node::Pred(root), &mut |n| {
        let Node::Pred(Pred::Compound { op: "NOT", subs, .. }) = n else { return };
        let count = subs.len().to_string();
        if subs.len() > 1 && !warnings.iter().any(|w| w.code == NOT_IGNORES && w.args[0].1 == count) {
            warnings.push(Warning::new(NOT_IGNORES, vec![("count", count)]));
        }
    });
}

/// BARE_WORD is the warning of bare_words.
pub(crate) const BARE_WORD: &str = "bare-word";

// bare_words warns about each word that somebody with a key of that name can have meant as the key: size, first and last, but in a subscript, and a constant such as true after a dot. A word that is there more than once has one warning.
pub(crate) fn bare_words(root: &Pred, warnings: &mut Vec<Warning>) {
    walk(Node::Pred(root), &mut |n| {
        let (word, after_dot) = match n {
            Node::Expr(Expr::Bare { name, .. }) => (name, false),
            Node::Expr(Expr::Key { key, quoted: false, .. }) => (key, true),
            _ => return,
        };
        let kind = match is_position_word(word) {
            true => "symbol",
            false if after_dot && is_value_word(word) && !is_self_word(word) => "constant",
            false => return,
        };
        if !warnings.iter().any(|w| w.code == BARE_WORD && w.args[0].1 == *word) {
            warnings.push(Warning::new(BARE_WORD, vec![("word", word.clone()), ("kind", kind.to_string())]));
        }
    });
}

/// Literals are values by where their literals start in a format, in that order.
pub(crate) struct Literals(Vec<(usize, Value)>);

impl Literals {
    pub(crate) fn get(&self, start: usize) -> Option<&Value> {
        self.0.binary_search_by_key(&start, |(start, _)| *start).ok().map(|i| &self.0[i].1)
    }
}

/*
before_evaluating does what the release does with a predicate whatever it is evaluated on: refuse to parse it, or read some of its literals otherwise. It gives those literals by where they start in format, or the first refusal in source order, and adds to warnings, those of bare_words first.

This library parses the same way for every release, but for a word that a release doesn't reserve yet (lexer.rs), so a predicate the release doesn't parse is the error release-doesnt-parse.
*/
pub(crate) fn before_evaluating(root: &Pred, format: &str, release: Release, warnings: &mut Vec<Warning>) -> R<Literals> {
    bare_words(root, warnings);
    let version = release.version();
    let mut literals = Vec::new();
    let rereads = b::STRING_ESCAPES.on(version) || b::HEX_PAST_64_BITS.on(version) || b::LEAST_INTEGER.on(version);
    let refusals = [
        &b::COMPARISON_OPTIONS,
        &b::STRING_AND_BITWISE_FUNCTIONS,
        &b::LENGTH,
        &b::DISTINCT,
        &b::SET_OPERATORS_ARE_KEYS,
        &b::TERNARY,
        &b::FUNCTION,
        &b::NUMBER_CAST,
        &b::BETWEEN_PARSES,
        &b::DISTANCE,
        &b::CANONICAL,
        &b::UTI_OPERATORS,
    ];
    if !rereads && !refusals.iter().any(|s| s.on(version)) {
        return Ok(Literals(literals));
    }
    let source: Vec<char> = if rereads { format.chars().collect() } else { Vec::new() };
    let mut refused: Option<&Switch> = None;
    walk(Node::Pred(root), &mut |n| {
        let found = match n {
            Node::Pred(Pred::Comparison(c)) if !c.modifier.is_empty() && matches!(c.op.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => Some(&b::COMPARISON_OPTIONS),
            Node::Pred(Pred::Comparison(c)) if c.op == "BETWEEN" && (!c.qual.is_empty() || matches!(&c.right, Expr::Array { elems, .. } if elems.is_empty())) => Some(&b::BETWEEN_PARSES),
            Node::Pred(Pred::Comparison(c)) if c.op == UTI_EQUALS => Some(&b::UTI_OPERATORS),
            Node::Expr(Expr::Call { name, args, .. }) => match name.as_str() {
                "uppercase:" | "lowercase:" | "bitwiseAnd:with:" | "bitwiseOr:with:" | "bitwiseXor:with:" | "leftshift:by:" | "rightshift:by:" | "onesComplement:" | "noindex:" => {
                    Some(&b::STRING_AND_BITWISE_FUNCTIONS)
                }
                "length:" => Some(&b::LENGTH),
                "distinct:" => Some(&b::DISTINCT),
                "distanceToLocation:fromLocation:" => Some(&b::DISTANCE),
                "canonical:" => Some(&b::CANONICAL),
                "FUNCTION" => Some(&b::FUNCTION),
                // a constant number, boolean or date, which NSPredicate casts while it parses
                "CAST" => match cast_target(args) {
                    Some("NSNumber") if constant_number(&args[0]) => Some(&b::NUMBER_CAST),
                    Some("NSDate") if constant_date(&args[0]) => Some(&b::NUMBER_CAST),
                    // and a string, by the release's reading of it
                    Some(to @ ("NSNumber" | "NSDecimalNumber")) if rereads => match &args[0] {
                        Expr::Lit { span, val } => {
                            let text: String = source[span.start..span.end].iter().collect();
                            let old = old_literal(version, &mut Vec::new(), &text, val);
                            old.is_some_and(|v| matches!(v, Value::String(_)) && cast(&v, to, version).is_err()).then_some(&b::STRING_ESCAPES)
                        }
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            },
            Node::Expr(Expr::Arith { op, .. }) if set_operator(op).is_some() => Some(&b::SET_OPERATORS_ARE_KEYS),
            Node::Expr(Expr::Ternary(_)) => Some(&b::TERNARY),
            Node::Expr(Expr::Lit { span, val }) if rereads => {
                let text: String = source[span.start..span.end].iter().collect();
                if let Some(v) = old_literal(version, warnings, &text, val) {
                    literals.push((span.start, v));
                }
                None
            }
            _ => None,
        };
        if let Some(s) = found.filter(|s| refused.is_none() && s.on(version)) {
            refused = Some(s);
        }
    });
    if let Some(s) = refused {
        decided(warnings, s);
        return fail!("release-doesnt-parse", "release" => release.name(), "difference" => s.id);
    }
    debug_assert!(literals.is_sorted_by_key(|(start, _)| *start));
    Ok(Literals(literals))
}

// may_read_otherwise says whether the release may read a literal of the format differently than the newest does. Where it is false, before_evaluating has no literals to give and no warnings about them.
pub(crate) fn may_read_otherwise(format: &str, release: Release) -> bool {
    let version = release.version();
    let any = |of: &[&str]| of.iter().any(|s| format.contains(s));
    (b::STRING_ESCAPES.on(version) && any(&["\\u", "\\U"])) || (b::HEX_PAST_64_BITS.on(version) && any(&["0x", "0X"])) || (b::LEAST_INTEGER.on(version) && any(&["9223372036854775808"]))
}

// substitute_first is 10.4 substituting every variable before it evaluates anything, which raises for one that isn't passed in even where evaluating wouldn't reach it.
fn substitute_first(root: &Pred, env: &mut Env) -> R<()> {
    if !env.has(&b::SUBSTITUTES_FIRST) {
        return Ok(());
    }
    // it leaves a SUBQUERY alone
    fn reads_unbound(n: Node, variables: Bound) -> bool {
        match n {
            Node::Expr(Expr::Subquery(_)) => false,
            Node::Expr(Expr::Var { name, .. }) => variables.get(name).is_none(),
            _ => {
                let mut found = false;
                n.children(&mut |c| found = found || reads_unbound(c, variables));
                found
            }
        }
    }
    if reads_unbound(Node::Pred(root), env.variables) {
        return fail!("release-raises", "release" => env.release.name(), "difference" => b::SUBSTITUTES_FIRST.id);
    }
    Ok(())
}

// assigns says whether there is an assignment in a node.
pub(crate) fn assigns(n: Node) -> bool {
    let mut found = false;
    walk(n, &mut |n| found |= matches!(n, Node::Expr(Expr::Arith { op, .. }) if op == ASSIGN));
    found
}

// is_cast says whether a call is a CAST, by either of its names.
pub(crate) fn is_cast(name: &str) -> bool {
    matches!(name, "CAST" | CAST_CALL)
}

// cast_target is the class a CAST is to, where it is written in the predicate.
pub(crate) fn cast_target(args: &[Expr]) -> Option<&str> {
    match args.get(1) {
        Some(Expr::Lit { val: Value::String(to), .. }) => Some(to),
        _ => None,
    }
}

// constant_date is a constant cast to a date.
fn constant_date(e: &Expr) -> bool {
    matches!(e, Expr::Call { name, args, .. } if name == "CAST" && cast_target(args) == Some("NSDate") && constant_number(&args[0]))
}

// constant_number is a number or boolean written in the predicate, with or without a minus sign, or a constant cast to one.
fn constant_number(e: &Expr) -> bool {
    match e {
        Expr::Call { name, args, .. } if name == "CAST" && matches!(cast_target(args), Some("NSNumber" | "NSDecimalNumber")) => {
            constant_number(&args[0]) || constant_date(&args[0]) || matches!(&args[0], Expr::Lit { val: Value::String(_), .. })
        }
        Expr::Lit { val, .. } => matches!(val, Value::Int(_) | Value::Real(_) | Value::Bool(_)),
        Expr::Neg { x, .. } => constant_number(x),
        _ => false,
    }
}

// old_literal is what the release reads a literal as, where that isn't what the newest reads: a string with \u or \U, the least integer, or a hexadecimal number past 64 bits.
fn old_literal(version: [u32; 3], warnings: &mut Vec<Warning>, text: &str, val: &Value) -> Option<Value> {
    if b::STRING_ESCAPES.on(version) && matches!(val, Value::String(_) | Value::Null) && text.contains('\\') {
        let old = crate::foundation::lexer::old_string(text).map_or(Value::Null, Value::String);
        if old != *val {
            decided(warnings, &b::STRING_ESCAPES);
            return Some(old);
        }
    }
    if b::LEAST_INTEGER.on(version) && *val == Value::Int(i64::MIN) {
        // one minus sign, before a number that isn't an argument
        let number = text.strip_prefix('-')?.trim_start_matches([' ', '(']);
        if is_least(number.trim_end_matches([' ', ')'])) {
            decided(warnings, &b::LEAST_INTEGER);
            return Some(Value::Int(-i64::MAX));
        }
    }
    if b::HEX_PAST_64_BITS.on(version) && matches!(val, Value::Int(_)) {
        let digits = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"))?.trim_start_matches('0');
        if digits.len() > 16 {
            decided(warnings, &b::HEX_PAST_64_BITS);
            return Some(Value::Real(2f64.powi(64)));
        }
    }
    None
}

/*
eval_pred evaluates a predicate node: its result, and the error NSPredicate raises as an exception for it, if any.

That is a comparison's own error, or for AND, OR and NOT the first one met evaluating the clauses in order the way NSPredicate does: an AND stops at its first false clause, an OR at its first true one and a NOT at its first, so an error in a clause after that isn't raised. Every clause is still evaluated, so an observer sees them all.
*/
// object is what bare key paths and SELF read: the evaluated object, inside a SUBQUERY's predicate too.
fn eval_pred<'t>(n: &'t Pred, env: &mut Env<'t, '_>, object: &Value) -> (bool, Option<PredicateEvaluationError>) {
    env.observer.enter(PredicateNode(n));
    match n {
        Pred::Const { val, .. } => {
            env.observer.leave(PredicateNode(n), *val, None, None);
            (*val, None)
        }
        Pred::Compound { op, subs, .. } => {
            let mut results = Vec::with_capacity(subs.len());
            let mut raised = None;
            let mut decided = false;
            for s in subs {
                // what is assigned in a clause that NSPredicate skips isn't there after it
                let before = (decided && (env.vars.is_empty() || assigns(Node::Pred(s)))).then(|| env.vars.clone());
                let (r, e) = eval_pred(s, env, object);
                if let Some(before) = before {
                    env.vars = before;
                }
                if !decided {
                    decided = e.is_some()
                        || match *op {
                            "AND" => !r,
                            "OR" => r,
                            _ => true,
                        };
                    raised = e;
                }
                results.push(r);
            }
            let result = match *op {
                "NOT" => !results[0],
                "AND" => results.iter().all(|r| *r),
                _ => results.iter().any(|r| *r),
            };
            env.observer.leave(PredicateNode(n), result, None, None);
            (result, raised)
        }
        Pred::Comparison(c) => {
            let copied = env.copied;
            let (result, mut err, vals) = eval_comparison(c, env, object);
            // a copy is gone with the comparison it was made for
            env.copied = copied;
            if let Some(e) = &mut err {
                locate(e, Node::Pred(n), env, object);
            }
            env.observer.leave(PredicateNode(n), result, err.as_ref(), vals.as_ref().map(|(l, r)| (&**l, &**r)));
            (result, err)
        }
    }
}

/// Sides are the values of the two sides of a comparison.
type Sides<'a> = (Cow<'a, Value>, Cow<'a, Value>);

// eval_comparison evaluates the two sides and compares them: the result, the error, and the two values when both sides were evaluated.
#[inline(never)]
fn eval_comparison<'a, 't: 'a, 'e: 'a>(c: &'t Comparison, env: &mut Env<'t, 'e>, object: &'a Value) -> (bool, Option<PredicateEvaluationError>, Option<Sides<'a>>) {
    let l = match eval_expr(&c.left, env, object) {
        Ok(l) => l,
        Err(e) => return (false, Some(e), None),
    };
    let r = match eval_expr(&c.right, env, object) {
        Ok(r) => r,
        Err(e) => return (false, Some(e), None),
    };
    match compare_as(c, &l, &r, env) {
        Ok(b) => (b, None, Some((l, r))),
        Err(e) => (false, Some(blamed(e, l.symbol().or(r.symbol()))), Some((l, r))),
    }
}

// blamed is the error for a word that isn't a key, in place of the one that its symbol raised as a value.
fn blamed(e: PredicateEvaluationError, symbol: Option<&Symbol>) -> PredicateEvaluationError {
    match symbol {
        // not one that says what the release does, or what this library doesn't do
        Some(s)
            if !matches!(
                e.code,
                "release-crashes" | "release-raises" | "function-not-run" | "function-not-evaluated" | "cast-not-evaluated" | "function-call-method-refused"
            ) =>
        {
            word_error(&s.0)
        }
        _ => e,
    }
}

fn word_error(word: &str) -> PredicateEvaluationError {
    let e: R<()> = fail!("word-not-a-key", "name" => word);
    e.unwrap_err()
}

// word_value is what a word that isn't a key is.
fn word_value(word: &str) -> Value {
    constant_word(word).unwrap_or_else(|| Value::Symbol(Symbol(word.to_string())))
}

fn is_aggregate(k: &str) -> bool {
    matches!(k, "@sum" | "@avg" | "@min" | "@max")
}

fn is_self(e: &Expr) -> bool {
    matches!(e, Expr::Bare { name, .. } if name.eq_ignore_ascii_case("self"))
}

// bare_key is the key a bare key path starts with: #like is the key like, the # letting a reserved word be one.
fn bare_key(name: &str) -> &str {
    name.strip_prefix('#').unwrap_or(name)
}

// read_path reads a key path from base for the expression at span, asking the host first. from says what base is.
fn read_path<'v>(env: &mut Env, base: &'v Value, keys: &[&str], span: Span, from: From) -> R<Held<'v>> {
    if let Value::Symbol(s) = base {
        return read_keys(base, keys, Reads::default()).map(|v| (Cow::Owned(v.0.into_owned()), v.1)).map_err(|_| word_error(&s.0));
    }
    if let Some(r) = env.host.and_then(|h| h.key_path_at(base, &keys.join("."), span.start..span.end)) {
        return r.map(|v| (Cow::Owned(v), false));
    }
    let reads = env.reads();
    if env.has(&b::KEY_PATH_ON_NIL) {
        // NSNull gives itself for every key
        if matches!(from, From::Variable) && base.is_nil() {
            return Ok((Cow::Owned(Value::Null), false));
        }
        if matches!(from, From::Value) && base.is_nil() {
            return Err(env.raises(&b::KEY_PATH_ON_NIL));
        }
    }
    if env.has(&b::DATE_DESCRIPTION) && keys.last() == Some(&"description") {
        let read = read_keys(base, keys, reads)?;
        // the time zone in it isn't known
        if matches!(&*read.0, Value::String(s) if s.ends_with(" GMT")) {
            env.decided(&b::DATE_DESCRIPTION);
        }
        return Ok(read);
    }
    let read = read_keys(base, keys, reads)?;
    if keys.last() == Some(&DESCRIPTION) {
        env.made(&read.0);
    }
    Ok(read)
}

/// DESCRIPTION is the text of a collection in a key path.
const DESCRIPTION: &str = "@description";

// length_of is how long the texts in the lists and sets of a value are.
fn length_of(texts: &Value) -> u64 {
    match texts {
        Value::String(s) => s.len() as u64,
        Value::Array(items) => items.iter().map(length_of).sum(),
        Value::Set(set) => set.all().iter().map(length_of).sum(),
        _ => 0,
    }
}

// What a key path is read from. The nil of a variable is NSNull, and so is one that is held.
#[derive(Clone, Copy)]
enum From {
    Object,
    Variable,
    Value,
}

impl From {
    fn of(base: &Expr) -> From {
        if real_nil(base) {
            From::Value
        } else {
            From::Variable
        }
    }

    // start is of for what chain gives.
    fn start(start: Option<&Expr>) -> From {
        start.map_or(From::Object, From::of)
    }
}

// How a release reads the properties of text and numbers, where the newest does it otherwise.
#[derive(Clone, Copy, Default)]
struct Reads {
    no_integers: bool,
    boolean_is_number: bool,
    /// for the descriptions of dates and data. No release has 0, which is the newest here.
    version: [u32; 3],
    /// for how long ago a date was, or None for the system's clock
    now: Option<Date>,
    /// what is taken of MAX_KEPT already, for the descriptions of collections
    used: u64,
}

impl Reads {
    // description is the text of a collection, if there is room for it. Any other text is about as long as its value, and isn't measured.
    fn description(&self, collection: &Value) -> R<Value> {
        description::describe(collection, self.version, MAX_KEPT.saturating_sub(self.used)).map(Value::String)
    }

    // has says whether the release has a property that newer ones came with.
    fn has(&self, name: &str) -> bool {
        self.version == [0; 3] || self.version >= properties::since(name)
    }
}

// read_path_of is read_path from a value that was evaluated. A nil gives itself for every key, and so does NSNull.
fn read_path_of<'v>(env: &mut Env, (base, held): Held<'v>, keys: &[&str], span: Span, from: From) -> R<Held<'v>> {
    let nil = base.is_nil() && held;
    let from = if nil { From::Variable } else { from };
    let (v, held) = match base {
        Cow::Borrowed(v) => read_path(env, v, keys, span, from)?,
        Cow::Owned(v) => {
            let (v, held) = read_path(env, &v, keys, span, from)?;
            (Cow::Owned(v.into_owned()), held)
        }
    };
    let held = held || nil && v.is_nil();
    Ok((v, held))
}

/*
eval_expr gives a constant, a variable passed in or a part of the object as it is, without copying it, however long it is.

What is rare is in functions of its own, here and in the rest of the library, and #[inline(never)] keeps it there. That keeps the ones on the way of every evaluation small, and with them the stack that each level of a predicate takes.
*/
fn eval_expr<'a, 't: 'a, 'e: 'a>(e: &'t Expr, env: &mut Env<'t, 'e>, object: &'a Value) -> R<Cow<'a, Value>> {
    Ok(Cow::Owned(match e {
        Expr::Lit { val, span } => match env.literals.get(span.start) {
            Some(v) => v.clone(),
            None => return Ok(Cow::Borrowed(val)),
        },
        Expr::Var { name, .. } => match env.vars.iter().find(|(var, _)| var == name) {
            Some((_, kept)) => {
                room(name, env.copied, kept.size)?;
                env.copied += kept.size;
                kept.value.clone()
            }
            // 10.4 has only the variables that SUBQUERYs bind in a SUBQUERY's predicate
            None if !env.vars.is_empty() && !env.alone && env.has(&b::SUBSTITUTES_FIRST) => return Err(env.raises(&b::SUBSTITUTES_FIRST)),
            None => return env.variables.get(name).map(Cow::Borrowed).map_or_else(|| fail!("variable-not-bound", "name" => name), Ok),
        },
        // SELF is the object
        _ if is_self(e) => return Ok(Cow::Borrowed(object)),
        Expr::Ternary(t) => {
            let e = taken(t, env, object)?;
            return eval_expr(e, env, object);
        }
        Expr::Bare { .. } | Expr::Key { .. } | Expr::Read { .. } | Expr::Index { .. } => return read_expr(e, env, object).map(|read| read.0),
        Expr::Array { held: Some(v), .. } => return Ok(Cow::Borrowed(v)),
        Expr::Array { elems, .. } => {
            let mut out = Vec::with_capacity(elems.len());
            for el in elems {
                out.push(eval_expr(el, env, object)?.into_owned());
            }
            Value::Array(out)
        }
        Expr::Arith { op, left, right, .. } if op == ASSIGN => return assigned(left, right, env, object).map(|of| of.0),
        Expr::Arith { op, left, right, .. } => eval_arith(op, left, right, env, object)?,
        Expr::Neg { x, .. } => {
            let v = eval_expr(x, env, object)?;
            if v.is_nil() && env.has(&b::ARITHMETIC_CRASHES) {
                return Err(env.crashes(&b::ARITHMETIC_CRASHES));
            }
            // NSPredicate negates a constant boolean while it parses (-YES and -CAST(YES, 'NSNumber') are -1), but a boolean value raises, as in + - * and /
            if let Value::Bool(b) = *v {
                if !folded(x) {
                    return fail!("arithmetic-boolean", "name" => "-");
                }
                Value::Int(if b { -1 } else { 0 })
            } else {
                arith("-", &Value::Int(0), &v).map_err(|e| blamed(e, v.symbol()))?
            }
        }
        Expr::Call { name, args, .. } => return eval_call(e, name, args, env, object),
        Expr::Subquery(sq) => eval_subquery(sq, env, object)?,
    }))
}

// eval_arith is eval_expr for an operator between two expressions, other than an assignment.
#[inline(never)]
fn eval_arith<'t>(op: &str, left: &'t Expr, right: &'t Expr, env: &mut Env<'t, '_>, object: &Value) -> R<Value> {
    let l = eval_expr(left, env, object)?;
    let (r, held) = eval_held(right, env, object)?;
    if set_operator(op).is_some() {
        return set_of(op, &l, &r, held, Apart::of(env.version)).map(Value::Set).map_err(|e| blamed(e, l.symbol().or(r.symbol())));
    }
    // NSNull has no doubleValue
    if op == "**" && held {
        return fail!("arithmetic-with-nil");
    }
    let symbol = l.symbol().or(r.symbol()).cloned();
    old_arith(op, l.into_owned(), r.into_owned(), [real_nil(left), real_nil(right)], env).map_err(|e| blamed(e, symbol.as_ref()))
}

// eval_call is eval_expr for the function e: name with args.
#[inline(never)]
fn eval_call<'a, 't: 'a, 'e: 'a>(e: &'t Expr, name: &str, args: &'t [Expr], env: &mut Env<'t, 'e>, object: &'a Value) -> R<Cow<'a, Value>> {
    if name == "ANYKEY" {
        return fail!("any-key");
    }
    if let Some(read) = read_by_selector(e, env, object) {
        return read.map(|read| read.0);
    }
    let mut vals = Vec::with_capacity(args.len());
    let mut null = false;
    if is_cast(name) {
        let (v, held) = eval_held(&args[0], env, object)?;
        null = held && v.is_nil();
        vals.push(v.into_owned());
    }
    if let [a] = args {
        // an NSNull has no longValue to ask for, and a nil answers 0
        let (v, held) = if name == "randomn:" { eval_held(a, env, object)? } else { (eval_expr(a, env, object)?, false) };
        if held && v.is_nil() {
            return fail!("function-needs-number", "name" => name, "type" => "NSNull");
        }
        return call(name, std::slice::from_ref(&*v), env).map(Cow::Owned).map_err(|e| blamed(e, v.symbol()));
    }
    for a in &args[vals.len()..] {
        vals.push(eval_expr(a, env, object)?.into_owned());
    }
    if is_cast(name) && vals[0].is_nil() && matches!(&vals[1], Value::String(to) if to == "NSString") {
        if null {
            return Ok(Cow::Owned(Value::String("<null>".into())));
        }
        if real_nil(&args[0]) && env.has(&b::WRITTEN_NIL) {
            return Ok(Cow::Owned(Value::Null));
        }
    }
    call(name, &vals, env).map(Cow::Owned).map_err(|e| blamed(e, vals.iter().find_map(Value::symbol)))
}

// eval_subquery is eval_expr for a SUBQUERY: the items that its predicate is true for.
#[inline(never)]
fn eval_subquery<'t>(sq: &'t Subquery, env: &mut Env<'t, '_>, object: &Value) -> R<Value> {
    let (coll, held) = eval_held(&sq.coll, env, object)?;
    // what the SUBQUERYs around it bind is there, and for the rest see Var
    if env.vars.is_empty() && env.has(&b::SUBSTITUTES_FIRST) && reads_variable(Node::Expr(&sq.coll)) {
        return Err(env.raises(&b::SUBSTITUTES_FIRST));
    }
    let given = matches!(coll, Cow::Borrowed(_)) || is_given(&sq.coll, true, env);
    let node = SubqueryNode(sq);
    let arr = match coll.into_owned() {
        Value::Null if !held => {
            env.observer.subquery(node);
            return Ok(Value::Null);
        }
        Value::Array(a) => a,
        Value::Set(s) => s.into_items(Apart::of(env.version)),
        Value::Opaque(o) => return Err(unreadable("SUBQUERY", &o)),
        Value::Symbol(s) => return Err(word_error(&s.0)),
        other => return fail!("subquery-needs-collection", "type" => other.type_name()),
    };
    env.observer.subquery(node);
    let alone = std::mem::take(&mut env.alone);
    let before = alone.then(|| env.vars.clone());
    let saved = env.bind(&sq.var, None);
    let mut out = Vec::new();
    let mut raised = None;
    for item in arr {
        env.observer.subquery_item(node, &item);
        let size = if given { 0 } else { kept_size(&item, MAX_KEPT_LEVELS) };
        if let Err(e) = room(&sq.var, env.copied, size) {
            raised = Some(e);
            break;
        }
        env.bind(&sq.var, Some(Kept::new(item.clone(), size)));
        // only the variable is the item: bare key paths and SELF still read the object, as in NSPredicate
        let (result, err) = eval_pred(&sq.pred, env, object);
        if let Some(before) = &before {
            env.vars.clone_from(before);
        }
        // an exception for one item is an exception for the whole SUBQUERY, as in NSPredicate, which stops there
        if err.is_some() {
            raised = err;
            break;
        }
        if result {
            out.push(item);
        }
    }
    env.alone = alone;
    env.bind(&sq.var, saved);
    match raised {
        Some(e) => Err(e),
        None => Ok(Value::Array(out)),
    }
}

// is_given says whether all that an expression gives is a part of the object, of the caller's variables or of the format, each part once, or with items whether each item of it is.
fn is_given(e: &Expr, items: bool, env: &Env) -> bool {
    match e {
        Expr::Lit { .. } | Expr::Bare { .. } | Expr::Array { held: Some(_), .. } => true,
        Expr::Var { name, .. } => env.vars.iter().all(|(var, kept)| var != name || kept.size == 0),
        Expr::Key { base, .. } | Expr::Read { base, .. } | Expr::Index { base, .. } => is_given(base, false, env),
        Expr::Subquery(sq) => is_given(&sq.coll, items, env),
        Expr::Ternary(t) => t.of.iter().all(|e| is_given(e, items, env)),
        // a list can have a part more than once, and so can what two sets are together
        Expr::Array { elems, .. } => items && elems.iter().all(|e| is_given(e, false, env)),
        Expr::Arith { op, left, right, .. } => items && set_operator(op).is_some() && [left, right].iter().all(|e| is_given(e, true, env)),
        Expr::Call { name, args, .. } => match &args[..] {
            [of] => name == "noindex:" && is_given(of, items, env),
            [of, Expr::Lit { val: Value::Null, .. }] => is_cast(name) && is_given(of, items, env),
            _ => false,
        },
        _ => false,
    }
}

// taken is the one of a TERNARY's two expressions that its predicate picks.
fn taken<'t>(t: &'t Ternary, env: &mut Env<'t, '_>, object: &Value) -> R<&'t Expr> {
    // the predicate in an expression on its own has the variables for itself, and so has that of a SUBQUERY
    let alone = std::mem::take(&mut env.alone);
    let before = alone.then(|| env.vars.clone());
    let picked = eval_pred(&t.cond, env, object);
    if let Some(before) = before {
        env.vars = before;
    }
    env.alone = alone;
    match picked {
        (_, Some(e)) => Err(e),
        (yes, None) => Ok(&t.of[usize::from(!yes)]),
    }
}

/// Held is a value, and whether it is a nil that a collection or a dictionary holds, which is NSNull, and not the nil of a key that isn't there.
type Held<'a> = (Cow<'a, Value>, bool);

// eval_held is eval_expr, telling an NSNull from a nil. What it says of a value that isn't nil means nothing. A variable that has an NSNull gives a nil.
fn eval_held<'a, 't: 'a, 'e: 'a>(e: &'t Expr, env: &mut Env<'t, 'e>, object: &'a Value) -> R<Held<'a>> {
    match e {
        Expr::Bare { .. } | Expr::Key { .. } | Expr::Read { .. } | Expr::Index { .. } if !is_self(e) => read_expr(e, env, object),
        Expr::Ternary(t) => {
            let e = taken(t, env, object)?;
            eval_held(e, env, object)
        }
        Expr::Arith { op, left, right, .. } if op == ASSIGN => assigned(left, right, env, object),
        // a function gives back the NSNull that it is given, or has it for an item
        Expr::Call { name, args, .. } => match &args[..] {
            [of] if name == "noindex:" => eval_held(of, env, object),
            [of, Expr::Lit { val: Value::Null, .. }] if is_cast(name) => eval_held(of, env, object),
            _ => read_by_selector(e, env, object).unwrap_or_else(|| Ok((eval_expr(e, env, object)?, name == "median:"))),
        },
        Expr::Lit { val: Value::Null, span } => Ok((Cow::Owned(Value::Null), env.nulls.binary_search(&span.start).is_ok())),
        _ => Ok((eval_expr(e, env, object)?, false)),
    }
}

// assigned gives a variable the value of an expression, which is the value of the assignment too.
fn assigned<'a, 't: 'a, 'e: 'a>(var: &'t Expr, value: &'t Expr, env: &mut Env<'t, 'e>, object: &'a Value) -> R<Held<'a>> {
    let Expr::Var { name, .. } = var else { unreachable!() };
    let (v, held) = eval_held(value, env, object)?;
    // 10.4 has the values of a predicate's variables in it before it evaluates, NSNull for a nil
    let sets = env.alone || !env.has(&b::SUBSTITUTES_FIRST);
    if v.is_nil() && !held && (sets || real_nil(value)) {
        return fail!("assigned-nil", "name" => name);
    }
    if sets {
        let size = kept_size(&v, MAX_KEPT_LEVELS);
        room(name, env.copied, size)?;
        env.bind(name, Some(Kept::new(v.clone().into_owned(), size)));
    }
    Ok((v, true))
}

/*
read_by_selector is eval_held for a FUNCTION, or None for any other expression. valueForKeyPath: and valueForKey: read what their argument is from their target, and of the other methods it has those that a key path reads as properties (method_of).

valueForKey: takes all of the text as one key, which can have a dot in it. A host that reads key paths would take that for two, so with one it stays a method that isn't run.
*/
fn read_by_selector<'a, 't: 'a, 'e: 'a>(e: &'t Expr, env: &mut Env<'t, 'e>, object: &'a Value) -> Option<R<Held<'a>>> {
    let Expr::Call { name, args, span } = e else { return None };
    let [target, Expr::Lit {
        val: Value::String(selector),
        span: at,
    }, arguments @ ..] = &args[..]
    else {
        return None;
    };
    if name != "FUNCTION" {
        return None;
    }
    // a release can read the selector as another one
    let read_as = env.literals.get(at.start).cloned();
    let selector = match &read_as {
        Some(Value::String(s)) => s,
        _ => selector,
    };
    let one_key = selector == "valueForKey:";
    let mut read = || {
        let v = eval_held(target, env, object)?;
        // a message to nil is nil, whatever the argument is, and an NSNull isn't nil
        let to_nil = v.0.is_nil() && !v.1;
        if env.host.is_none() && to_nil {
            return Ok(v);
        }
        let argument = match arguments {
            [argument] if one_key || selector == KEY_PATH => argument,
            _ => {
                let mut args = vec![v.0.clone().into_owned(), Value::String(selector.clone())];
                for argument in arguments {
                    args.push(eval_expr(argument, env, object)?.into_owned());
                }
                return match env.host.and_then(|host| host.function(name, &args)) {
                    Some(r) => Ok((Cow::Owned(r?), false)),
                    None if to_nil => Ok(v),
                    None => {
                        let read = method_of(v, selector, env.reads())?;
                        if selector == "description" {
                            env.made(&read.0);
                        }
                        Ok(read)
                    }
                };
            }
        };
        let path = eval_held(argument, env, object)?;
        if let Some(host) = env.host {
            let args = [v.0.clone().into_owned(), Value::String(selector.clone()), path.0.clone().into_owned()];
            if let Some(r) = host.function(name, &args) {
                return Ok((Cow::Owned(r?), false));
            }
        }
        match &*path.0 {
            Value::String(key) if one_key && key.contains('.') => match env.host {
                Some(_) => fail!("function-not-run", "selector" => selector),
                None => read_path_of(env, v, &[key], *span, From::of(target)),
            },
            Value::Symbol(word) if !v.0.is_nil() => Err(word_error(&word.0)),
            // NSNull takes what a key path has for a key, whatever it is, and raises for anything else that isn't text
            _ if one_key && v.0.is_nil() && matches!(chain(argument), (None, keys) if !keys.is_empty()) => Ok(v),
            _ => read_path_by(env, v, path, &|| "the argument".to_string(), *span, From::of(target)),
        }
    };
    Some(read())
}

// METHODS are the methods that a FUNCTION can call: those of the properties that are objects.
const METHODS: [&str; 19] = [
    "uppercaseString",
    "lowercaseString",
    "capitalizedString",
    "lastPathComponent",
    "pathExtension",
    "stringByDeletingLastPathComponent",
    "stringByDeletingPathExtension",
    "pathComponents",
    "stringByRemovingPercentEncoding",
    "stringValue",
    "base64Encoding",
    "description",
    "self",
    "firstObject",
    "lastObject",
    "anyObject",
    "allObjects",
    "allKeys",
    "allValues",
];

// method_of is what one of METHODS gives for a value that isn't nil. Unlike a key of a key path, a list doesn't ask its items for it.
#[inline(never)]
fn method_of<'v>(target: Held<'v>, selector: &str, reads: Reads) -> R<Held<'v>> {
    if !METHODS.contains(&selector) || matches!(*target.0, Value::Opaque(_)) {
        return fail!("function-not-run", "selector" => selector);
    }
    if selector == "self" {
        return Ok(target);
    }
    let found = match &*target.0 {
        Value::Null => (selector == "description").then(|| (Value::String("<null>".into()), false)),
        Value::Symbol(s) => (selector == "description").then(|| (Value::String(s.name()), false)),
        Value::Array(_) | Value::Set(_) | Value::Dictionary(_) => of_collection(&target.0, selector, reads)?,
        other => match property_of(other, selector, reads) {
            Err(e) if e.code == "key-of-value" => None,
            read => Some((read?, false)),
        },
    };
    match found {
        Some((v, held)) => Ok((Cow::Owned(v), held)),
        None => fail!("function-no-method", "selector" => selector, "type" => type_name_of(&target)),
    }
}

// type_name_of names the class of an NSNull, and says what any other value is.
fn type_name_of((v, _): &Held) -> &'static str {
    match **v {
        Value::Null => "NSNull",
        ref v => v.type_name(),
    }
}

// of_collection is what a list, a set or a dictionary gives for a method without arguments, and whether that is an NSNull in it, or None if it has no such method. What is sorted here has the order of a hash table in NSPredicate.
#[inline(never)]
fn of_collection(v: &Value, method: &str, reads: Reads) -> R<Option<(Value, bool)>> {
    let since = |release| reads.version == [0; 3] || reads.version >= release;
    let item = |item: Option<&Value>| (item.cloned().unwrap_or(Value::Null), item.is_some());
    Ok(Some(match (v, method) {
        (_, "description") => (reads.description(v)?, false),
        (Value::Array(items), "firstObject") if since([10, 6, 0]) => item(items.first()),
        (Value::Array(items), "lastObject") => item(items.last()),
        (Value::Array(_), "allObjects") if since([10, 7, 0]) => (v.clone(), false),
        (Value::Set(s), "anyObject") => item(s.all().first()),
        (Value::Set(s), "allObjects") => (Value::Array(s.clone().into_items(Apart::of(reads.version))), false),
        (Value::Dictionary(d), "allKeys") => (keys_of(d), false),
        (Value::Dictionary(d), "allValues") => (Value::Array(d.values().cloned().collect()), false),
        (Value::Dictionary(d), "allObjects") if since([10, 6, 0]) => (Value::Array(d.values().cloned().collect()), false),
        _ => return Ok(None),
    }))
}

fn keys_of(d: &BTreeMap<String, Value>) -> Value {
    Value::Array(d.keys().cloned().map(Value::String).collect())
}

// read_expr is eval_held for a key path or a subscript.
fn read_expr<'a, 't: 'a, 'e: 'a>(e: &'t Expr, env: &mut Env<'t, 'e>, object: &'a Value) -> R<Held<'a>> {
    match e {
        // first, last and size are no keys, but symbols that are only equal to themselves
        Expr::Bare { name, .. } if is_position_word(name) => Ok((Cow::Owned(word_value(name)), false)),
        // most of them are one key, which needs no list of keys
        Expr::Bare { name, span } if !is_self(e) => {
            on_nil(env, object)?;
            read_path(env, object, &[bare_key(name)], *span, From::Object)
        }
        // a quoted key (x.'k') is a key path that is read on its own, after the one before it
        Expr::Key { base, key, quoted: true, span } => {
            let v = eval_held(base, env, object)?;
            read_path_of(env, v, &key.split('.').collect::<Vec<_>>(), *span, From::of(base))
        }
        // x.SELF reads what SELF is from x, which has to be a string then, as a key path
        Expr::Key { base, key, quoted: false, span } if is_self_word(key) => {
            let v = read_from(base, env, object)?;
            read_path_by(env, v, (Cow::Borrowed(object), false), &|| "SELF".to_string(), *span, From::of(base))
        }
        // x.size and x.nil read what the word is from x as a key path: nothing takes a symbol or a boolean as one, and nil is a key that nothing has
        Expr::Key { base, key, quoted: false, span } if is_value_word(key) => {
            let v = read_from(base, env, object)?;
            if v.0.is_nil() && !v.1 {
                return Ok(v);
            }
            if constant_word(key) != Some(Value::Null) {
                return Err(word_error(key));
            }
            read_path_by(env, v, (Cow::Owned(Value::Null), false), &|| key.clone(), *span, From::of(base)).map_err(|_| word_error(key))
        }
        // x.$key reads what $key is from x, without evaluating it for a nil
        Expr::Read { base, path, span } => {
            let mut v = read_from(base, env, object)?;
            // the null of a variable is an NSNull on 10.4
            v.1 |= !real_nil(base) && env.has(&b::SUBSTITUTES_FIRST);
            if v.0.is_nil() && !v.1 {
                return Ok(v);
            }
            let (by, held) = eval_held(path, env, object)?;
            match &*by {
                Value::Symbol(word) if !v.0.is_nil() => return Err(word_error(&word.0)),
                _ => {}
            }
            let held = held || !real_nil(path) && env.has(&b::SUBSTITUTES_FIRST);
            read_path_by(env, v, (by, held), &|| canonical::text_of(path), *span, From::of(base))
        }
        // x.a[0] reads what a[0] is from x, where a[0] is read from the object
        Expr::Index { keys: 1.., span, .. } => {
            let of = read_by(e).expect("it is of some keys");
            let v = read_from(of.from, env, object)?;
            if v.0.is_nil() && !v.1 {
                return Ok(v);
            }
            let mut path = match &of.by {
                By::Quoted(key) => (Cow::Owned(Value::String(key.to_string())), false),
                By::Object => (Cow::Borrowed(object), false),
                // neither a symbol nor a constant has items
                By::Word(word) => return Err(word_error(word)),
                By::Keys(keys) => {
                    on_nil(env, object)?;
                    read_path(env, object, keys, *span, From::Object)?
                }
            };
            for key in &of.subscripts {
                path = subscripted(&path.0, key, env, object)?;
            }
            let name = || {
                let start = match &of.by {
                    By::Quoted(key) => crate::foundation::gofmt::quote(key),
                    By::Keys(keys) => keys.join("."),
                    _ => "SELF".to_string(),
                };
                of.subscripts.iter().fold(start, |name, key| format!("{name}[{}]", subscript_name(key)))
            };
            read_path_by(env, v, path, &name, *span, From::of(of.from))
        }
        Expr::Index { base, key, .. } => {
            let b = eval_expr(base, env, object)?;
            subscripted(&b, key, env, object).map_err(|e| blamed(e, b.symbol().filter(|_| matches!(*b, Value::Symbol(_)))))
        }
        _ => {
            let (start, keys) = chain(e);
            let v = read_start(start, env, object)?;
            read_path_of(env, v, &keys, e.span(), From::start(start))
        }
    }
}

// subscripted is a value's item for a subscript.
fn subscripted<'a, 't: 'e, 'e>(of: &Value, key: &'t IndexKey, env: &mut Env<'t, 'e>, object: &Value) -> R<Held<'a>> {
    let by = match key {
        // x[c] reads c from the object
        IndexKey::Bare { name, .. } if is_self_word(name) => Some((Cow::Borrowed(object), false)),
        IndexKey::Bare { name, span } => match constant_word(name) {
            // [true] is [1]
            Some(constant) => Some((Cow::Owned(constant), env.nulls.binary_search(&span.start).is_ok())),
            None => {
                on_nil(env, object)?;
                Some(read_path(env, object, &[bare_key(name)], *span, From::Object)?)
            }
        },
        IndexKey::Expr(e) => {
            let (by, held) = eval_held(e, env, object)?;
            Some((by, held || !real_nil(e) && env.has(&b::SUBSTITUTES_FIRST)))
        }
        _ => None,
    };
    let position;
    let key = match by {
        Some((by, held)) => match &*by {
            Value::Symbol(word) => {
                position = IndexKey::Position(position_word(&word.0).expect("a symbol is one"));
                &position
            }
            // a set can have an NSNull, and no nil
            Value::Null if !held && matches!(of, Value::Set(_)) => return Ok((Cow::Owned(Value::Null), false)),
            by => return subscript_by(of, by, key, Apart::of(env.version)),
        },
        None => key,
    };
    let v = index_of(of, key, Apart::of(env.version))?;
    let held = v.is_nil()
        && match of {
            Value::Array(items) => !items.is_empty(),
            Value::Set(s) => matches!(key, IndexKey::Position(_)) && !s.all().is_empty(),
            Value::Dictionary(d) => matches!(key, IndexKey::Str(key) if d.contains_key(key)),
            _ => false,
        };
    Ok((Cow::Owned(v), held))
}

// subscript_by is a value's item for a subscript whose value is by: a string is a key of a dictionary, and a number the place in a collection.
fn subscript_by<'a>(of: &Value, by: &Value, key: &IndexKey, apart: Apart) -> R<Held<'a>> {
    if let Value::Set(s) = of {
        let item = s.find(by, apart);
        return Ok((Cow::Owned(item.cloned().unwrap_or(Value::Null)), item.is_some()));
    }
    let place = match by {
        Value::Int(i) => Some(*i),
        Value::Char(c) => Some(i64::from(*c)),
        Value::Bool(b) => Some(i64::from(*b)),
        // NaN is any large number on a Mac, which no list has a place for
        Value::Decimal(d) if d.is_nan() => Some(i64::MAX),
        by => num(by).map(|_| as_whole(by)),
    };
    match (of, by, place) {
        (Value::Null, ..) => fail!("subscript-of-nil", "key" => subscript_name(key)),
        (Value::Dictionary(d), Value::String(key), _) => Ok((Cow::Owned(d.get(key).cloned().unwrap_or(Value::Null)), d.contains_key(key))),
        (Value::Dictionary(_), ..) => Ok((Cow::Owned(Value::Null), false)),
        (Value::Opaque(o), ..) | (_, Value::Opaque(o), _) => Err(unreadable(&format!("[{}]", subscript_name(key)), o)),
        (_, _, Some(place)) => {
            let v = index_of(of, &IndexKey::Int(place), apart)?;
            let held = v.is_nil();
            Ok((Cow::Owned(v), held))
        }
        _ => fail!("subscript-by-key-path", "name" => subscript_name(key), "type" => of.type_name()),
    }
}

// read_path_by is read_path_of for a path that was evaluated too, which has to be text. A nil is a key that nothing has.
fn read_path_by<'v>(env: &mut Env, v: Held<'v>, path: Held, name: &dyn Fn() -> String, span: Span, from: From) -> R<Held<'v>> {
    fn nil_key(v: &Value) -> R<Value> {
        match v {
            Value::Null | Value::Dictionary(_) => Ok(Value::Null),
            Value::Array(a) => a.iter().map(nil_key).collect::<R<_>>().map(Value::Array),
            Value::Set(s) => {
                let mut items = Vec::new();
                for v in s.all().iter().filter(|v| !matches!(v, Value::Dictionary(_))) {
                    items.push(nil_key(v)?);
                }
                Ok(Value::Set(Set::of(items)))
            }
            Value::Opaque(o) => Err(unreadable("the key nil", o)),
            other => fail!("key-of-value", "key" => "nil", "type" => other.type_name()),
        }
    }
    match (&*path.0, path.1) {
        // NSNull is an object, which gives itself for a key and raises for what isn't one
        (path, held) if v.0.is_nil() && (!v.1 || path.is_nil() && !held) => Ok(v),
        (Value::String(path), _) => read_path_of(env, v, &path.split('.').collect::<Vec<_>>(), span, from),
        (Value::Null, false) => Ok((Cow::Owned(nil_key(&v.0)?), false)),
        (Value::Opaque(o), _) => Err(unreadable("a key path", o)),
        (other, _) => fail!("key-path-not-text", "name" => name(), "type" => other.type_name()),
    }
}

// chain is the keys at the end of an expression that NSPredicate reads as one key path, and what they are read from, or None for the object: x.a.@sum.b is a.@sum.b on x, and a key path that starts at a key, or at SELF, is read from the object.
pub(crate) fn chain(e: &Expr) -> (Option<&Expr>, Vec<&str>) {
    let mut keys = Vec::new();
    let mut e = e;
    let start = loop {
        match e {
            _ if is_self(e) => break None,
            Expr::Bare { name, .. } if !is_position_word(name) => {
                keys.push(bare_key(name));
                break None;
            }
            Expr::Key { base, key, quoted: false, .. } if !is_value_word(key) => {
                keys.push(later_key_read(key));
                e = base;
            }
            _ => break Some(e),
        }
    };
    keys.reverse();
    (start, keys)
}

// read_start is the value that the keys of chain are read from.
fn read_start<'a, 't: 'a, 'e: 'a>(start: Option<&'t Expr>, env: &mut Env<'t, 'e>, object: &'a Value) -> R<Held<'a>> {
    match start {
        Some(e) => eval_held(e, env, object),
        None => {
            on_nil(env, object)?;
            Ok((Cow::Borrowed(object), false))
        }
    }
}

// read_from is the value of base for a key path that is itself a value to read from it. On 10.4 that raises for a nil, which is looked for before a collection operator at the end of base.
fn read_from<'a, 't: 'a, 'e: 'a>(base: &'t Expr, env: &mut Env<'t, 'e>, object: &'a Value) -> R<Held<'a>> {
    if !env.has(&b::KEY_PATH_ON_NIL) {
        return eval_held(base, env, object);
    }
    match base {
        Expr::Key {
            base: before,
            key,
            quoted: false,
            span,
        } if key.starts_with('@') => {
            let (start, keys) = chain(base);
            let v = read_start(start, env, object)?;
            let of = match &keys[..keys.len() - 1] {
                [] => v.0.is_nil(),
                keys => read_path(env, &v.0, keys, *span, From::start(start))?.0.is_nil(),
            };
            if of && real_nil(before) {
                return Err(env.raises(&b::KEY_PATH_ON_NIL));
            }
            read_path_of(env, v, &keys, *span, From::start(start))
        }
        _ => {
            let v = eval_held(base, env, object)?;
            if v.0.is_nil() && !v.1 && real_nil(base) {
                return Err(env.raises(&b::KEY_PATH_ON_NIL));
            }
            Ok(v)
        }
    }
}

// real_nil says whether the nil of an expression is a nil and not NSNull, on 10.4: any but a variable's, which 10.4 replaces with NSNull.
fn real_nil(e: &Expr) -> bool {
    !matches!(e, Expr::Var { .. })
}

// reads_variable says whether an expression reads a $variable, other than in a SUBQUERY, which looks for itself.
fn reads_variable(n: Node) -> bool {
    match n {
        Node::Expr(Expr::Var { .. }) => true,
        Node::Expr(Expr::Subquery(_)) => false,
        _ => {
            let mut found = false;
            n.children(&mut |c| found = found || reads_variable(c));
            found
        }
    }
}

// on_nil is 10.4 raising for a key path read from a nil object.
fn on_nil(env: &mut Env, object: &Value) -> R<()> {
    if object.is_nil() && env.has(&b::KEY_PATH_ON_NIL) {
        return Err(env.raises(&b::KEY_PATH_ON_NIL));
    }
    Ok(())
}

// old_arith is arith, as the release does it. real says of each side whether its nil would be a nil, and not NSNull as the nil of a variable is.
#[inline(never)]
fn old_arith(op: &str, l: Value, r: Value, real: [bool; 2], env: &mut Env) -> R<Value> {
    if l.is_nil() || r.is_nil() {
        // one side is asked for its number type first, which only a number has: the right one for -, and the left one otherwise
        let first = if op == "-" { &r } else { &l };
        let asks = env.has(&b::ARITHMETIC_CRASHES) || env.has(&b::WRITTEN_NIL);
        if op != "**" && asks && !matches!(first, Value::Null | Value::Int(_) | Value::Char(_) | Value::Real(_) | Value::Decimal(_)) {
            return fail!("arithmetic-types", "left" => l.type_name(), "right" => r.type_name());
        }
        let crashes = env.has(&b::ARITHMETIC_CRASHES) || env.has(&b::WRITTEN_NIL) && (l.is_nil() && real[0] || r.is_nil() && real[1]);
        if op != "**" && crashes {
            return Err(env.crashes(if env.has(&b::WRITTEN_NIL) { &b::WRITTEN_NIL } else { &b::ARITHMETIC_CRASHES }));
        }
        if env.has(&b::WRITTEN_NIL) && (l.is_nil() && !real[0] || r.is_nil() && !real[1]) {
            return Err(env.raises(&b::WRITTEN_NIL));
        }
    }
    if (matches!(l, Value::Date(_)) || matches!(r, Value::Date(_))) && env.has(&b::DATE_ARITHMETIC) {
        return Err(env.raises(&b::DATE_ARITHMETIC));
    }
    if op == "**" {
        // the base of a power, which has to be a number from 10.11
        let base = if l.is_nil() && real[0] && env.has(&b::WRITTEN_NIL) { Value::Int(0) } else { old_number(l, env) };
        return arith(op, &base, &r);
    }
    arith(op, &l, &r)
}

// old_number is the number a release up to 10.10 reads text or nil as, where newer ones raise: its doubleValue.
fn old_number(v: Value, env: &mut Env) -> Value {
    match v {
        Value::Null if env.has(&b::NIL_POWER) => Value::Int(0),
        Value::String(s) if env.has(&b::TEXT_AS_NUMBER) => Value::Real(properties::leading_real(&s)),
        v => v,
    }
}

// compare_as compares as the release does.
fn compare_as(c: &Comparison, l: &Value, r: &Value, env: &mut Env) -> R<bool> {
    let rules = Rules::of(env, &c.modifier);
    // 10.4 and 10.5 have no [n]
    let stripped;
    let modifier = if c.modifier.contains('n') && env.has(&b::NORMALIZED_IGNORED) {
        stripped = c.modifier.replace('n', "");
        &stripped
    } else {
        &c.modifier
    };
    let op = c.op.as_str();
    if c.qual.is_empty() {
        return old_compare(op, modifier, l, r, env).unwrap_or_else(|| compare(op, modifier, l, r, &rules));
    }
    // 10.4 evaluates x CONTAINS y as y IN x, and the qualifier goes with the left side
    let (op, l, r) = if op == "CONTAINS" && env.has(&b::QUALIFIED_CONTAINS) { ("IN", r, l) } else { (op, l, r) };
    if l.is_nil() && env.has(&b::QUALIFIER_ON_NIL) {
        return Err(env.raises(&b::QUALIFIER_ON_NIL));
    }
    qualified(&c.qual, l, rules.apart, |el| {
        if el.is_nil() {
            return compare_null(op, r);
        }
        old_compare(op, modifier, el, r, env).unwrap_or_else(|| compare(op, modifier, el, r, &rules))
    })
}

// old_compare is how the release compares two values where it differs from the newest; None where it doesn't.
fn old_compare(op: &str, modifier: &str, l: &Value, r: &Value, env: &mut Env) -> Option<R<bool>> {
    let ordering = matches!(op, "<" | "<=" | ">" | ">=");
    let is_num = |v: &Value| matches!(v, Value::Int(_) | Value::Char(_) | Value::Real(_) | Value::Decimal(_));
    let empty = |v: &Value| matches!(v, Value::String(s) if s.is_empty());
    let text = |v: &Value| matches!(v, Value::String(_)) || is_num(v);
    if matches!(op, "LIKE" | "MATCHES") && text(l) && text(r) && (is_num(l) || is_num(r) || empty(r)) && env.has(&b::EMPTY_PATTERN) {
        return Some(Err(env.raises(&b::EMPTY_PATTERN)));
    }
    if matches!(op, "LIKE" | "MATCHES") && modifier.contains('n') && matches!((l, r), (Value::String(_), Value::String(_))) && env.has(&b::NORMALIZED_MATCH_RAISES) {
        return Some(Err(env.raises(&b::NORMALIZED_MATCH_RAISES)));
    }
    let options = modifier.contains(['c', 'd', 'n']);
    if (ordering || matches!(op, "==" | "!=")) && options && matches!(l, Value::String(_)) && !matches!(r, Value::String(_) | Value::Null) && env.has(&b::OPTIONS_NEED_TEXT) {
        return Some(Err(env.raises(&b::OPTIONS_NEED_TEXT)));
    }
    if op == "BETWEEN" && !matches!(r, Value::Array(_) | Value::Set(_)) && env.has(&b::BETWEEN_NULL) {
        return Some(Err(env.raises(&b::BETWEEN_NULL)));
    }
    let bounds = if op == "BETWEEN" && env.has(&b::BETWEEN_LOOSE) {
        items_of(r, Apart::of(env.version))
    } else {
        None
    };
    if let Some(bounds) = bounds {
        // x >= y[FIRST] AND x <= y[LAST]
        let mut within = |op: &str, bound: Option<&Value>| match bound {
            Some(bound) if !l.is_nil() && !bound.is_nil() => old_compare(op, "", l, bound, env).unwrap_or_else(|| compare(op, "", l, bound, &Rules::NEWEST)),
            _ => Ok(false),
        };
        return Some(match within(">=", bounds.get(0)) {
            // the last item of a set is its first one again
            Ok(true) => within("<=", bounds.get(if matches!(r, Value::Set(_)) { 0 } else { bounds.len().saturating_sub(1) })),
            other => other,
        });
    }
    if let (Value::String(ls), Value::String(rs)) = (l, r) {
        let ascii = ls.is_ascii() && rs.is_ascii();
        if ordering && !ascii && env.has(&b::ORDERS_NON_ASCII) {
            return Some(Ok(ordered(op, ls.encode_utf16().cmp(rs.encode_utf16()))));
        }
    }
    if env.has(&b::STRING_NUMBER_ORDER) {
        // a whole number is held in a pointer as a real too since 10.11
        let reals = env.has(&b::STRING_REAL_ORDER);
        match (l, r) {
            (Value::String(text), _) if ordering => return text_order(text, r, reals).map(|o| Ok(ordered(op, o))),
            // the bounds are put in order first, and each then compares itself with the value
            (_, Value::Array(bounds)) if op == "BETWEEN" && matches!(bounds[..], [Value::String(_), _] | [_, Value::String(_)]) && !bounds.iter().any(Value::is_nil) => {
                let order = |a: &Value, b: &Value| match (a, b) {
                    (Value::String(text), _) if !matches!(b, Value::String(_)) => text_order(text, b, reals).ok_or_else(|| order_err(a, b)),
                    _ => compared(a, b, &ORDERING).map(|o| o.unwrap_or(0).cmp(&0)),
                };
                return Some(order(&bounds[0], &bounds[1]).and_then(|o| {
                    let (low, high) = if o.is_gt() { (&bounds[1], &bounds[0]) } else { (&bounds[0], &bounds[1]) };
                    Ok(!l.is_nil() && order(low, l)?.is_le() && order(high, l)?.is_ge())
                }));
            }
            _ => {}
        }
    }
    None
}

// ordered is an ordering operator's answer for how the left side compares with the right one.
fn ordered(op: &str, o: Ordering) -> bool {
    match op {
        "<" => o.is_lt(),
        "<=" => o.is_le(),
        ">" => o.is_gt(),
        _ => o.is_ge(),
    }
}

/**
text_order is how text compares with a value that isn't text, from 10.10 to macOS 12: above a date and a whole number, but below a negative one. None is an exception, as on every other release.

It is an accident of how Foundation stores them. A short string and a small number are each held in a pointer, and such a string compares itself with any value held in one as if that were a string too. So a longer string raises, and so do a string that isn't ASCII, a real and a large number.
*/
fn text_order(text: &str, v: &Value, reals: bool) -> Option<Ordering> {
    // the characters of strings of 8 and more, which have 6 bits each, and those of 10 and 11, which have 5: the first 32
    const SIX_BITS: &str = "eilotrm.apdnsIc ufkMShjTRxgC4013bDNvwyUL2O856P-B79AFKEWV_zGJ/HYX";
    let held = match text.len() {
        0..=7 => text.is_ascii(),
        8 | 9 => text.chars().all(|c| SIX_BITS.contains(c)),
        10 | 11 => text.chars().all(|c| SIX_BITS[..32].contains(c)),
        _ => false,
    };
    match v {
        _ if !held => None,
        Value::Int(n) if (-(1 << 55)..1 << 55).contains(n) => Some(if *n < 0 { Ordering::Less } else { Ordering::Greater }),
        Value::Date(_) => Some(Ordering::Greater),
        // even a negative one
        Value::Real(x) if reals && x.fract() == 0.0 && x.abs() < (1_i64 << 55) as f64 => Some(Ordering::Greater),
        _ => None,
    }
}

/**
key_path reads a key path the way KVC's valueForKeyPath: does: each key in turn, mapped over a collection. A dictionary that has the whole of what is left of the path as a key gives the value of that, so `a.b` reads the key "a.b" if there is one.

@count gives the number of items of a collection and ignores the rest of the path. An aggregate (@sum, @avg, @min, @max) reads the rest of the path from each item and combines the values. On nil, any key or collection operator is nil.
*/
pub fn key_path(v: &Value, keys: &[&str]) -> R<Value> {
    read_keys(v, keys, Reads::default()).map(|read| read.0.into_owned())
}

// read_keys is key_path without copying what is at the end of a path through dictionaries alone, and says whether a nil at its end is one that a dictionary on the way holds.
fn read_keys<'v>(v: &'v Value, keys: &[&str], reads: Reads) -> R<Held<'v>> {
    // borrowed as far as the path goes through dictionaries alone
    let mut v = Cow::Borrowed(v);
    let mut held = false;
    // the whole path, made when a dictionary first needs it, and where in it the keys that are left start
    let (mut path, mut at) = (String::new(), 0);
    for (i, &k) in keys.iter().enumerate() {
        let from = at;
        at += k.len() + 1;
        // a dictionary takes all that is left of the path as one key before it takes the first of its keys, unless that is an operator
        if let (Value::Dictionary(d), true) = (&*v, i + 1 < keys.len() && !k.starts_with('@')) {
            if path.is_empty() {
                path = keys.join(".");
            }
            let rest = &path[from..];
            if let Some(value) = d.get(rest) {
                let held = value.is_nil();
                return Ok(match v {
                    Cow::Borrowed(v) => (key_of(v, rest, reads)?, held),
                    Cow::Owned(_) => (Cow::Owned(value.clone()), held),
                });
            }
        }
        if k.starts_with('@') {
            return read_operator(v, held, k, &keys[i + 1..], reads);
        }
        held = match &*v {
            Value::Null => held,
            Value::Dictionary(d) => matches!(d.get(k), Some(Value::Null)),
            _ => false,
        };
        v = match v {
            Cow::Borrowed(v) => key_of(v, k, reads)?,
            Cow::Owned(v) => Cow::Owned(key_of(&v, k, reads)?.into_owned()),
        };
    }
    Ok((v, held))
}

// read_operator is read_keys where the next key is a collection operator, and rest is what is after it.
#[inline(never)]
fn read_operator<'v>(v: Cow<'v, Value>, held: bool, k: &str, rest: &[&str], mut reads: Reads) -> R<Held<'v>> {
    if let Value::Opaque(o) = &*v {
        return Err(unreadable(k, o));
    }
    if k == "@count" {
        return match &*v {
            Value::Null => Ok((v, held)),
            Value::Array(a) => Ok((Cow::Owned(Value::Int(a.len() as i64)), false)),
            Value::Set(s) => Ok((Cow::Owned(Value::Int(s.items(Apart::of(reads.version)).len() as i64)), false)),
            // a dictionary counts itself, but not with more of the path after @count
            Value::Dictionary(_) if !rest.is_empty() => fail!("aggregate-needs-collection", "op" => k, "type" => v.type_name()),
            Value::Dictionary(m) => Ok((Cow::Owned(Value::Int(m.len() as i64)), false)),
            other => fail!("count-needs-collection", "type" => other.type_name()),
        };
    }
    let union = UNION_OPERATORS.iter().position(|op| *op == k);
    if is_aggregate(k) || union.is_some() {
        if v.is_nil() {
            return Ok((v, held));
        }
        if rest.is_empty() {
            return fail!("aggregate-without-key", "op" => k);
        }
        let Some(arr) = items_of(&v, Apart::of(reads.version)) else {
            return fail!("aggregate-needs-collection", "op" => k, "type" => v.type_name());
        };
        let in_set = matches!(*v, Value::Set(_));
        let mut vals = Vec::with_capacity(arr.len());
        let mut nulls = 0;
        for el in arr.iter() {
            let (value, held) = read_keys(el, rest, reads)?;
            if rest.last() == Some(&DESCRIPTION) {
                reads.used += length_of(&value);
            }
            let held = held || el.is_nil();
            // an item without the key counts for nothing, but a set can't be given its nil
            if union.is_some() && value.is_nil() && !held {
                if in_set && union == Some(1) {
                    return fail!("union-operator-value", "op" => k, "type" => value.type_name());
                }
                continue;
            }
            if held && union.is_none() {
                // an item that is NSNull can't be added, or compared with another one
                if matches!(k, "@sum" | "@avg") {
                    return fail!("null-element", "op" => k);
                }
                nulls += 1;
            }
            vals.push(value.into_owned());
        }
        if let Some(operator) = union {
            return joined(operator, in_set, vals, reads.version).map(|v| (Cow::Owned(v), false));
        }
        // the largest of one null is that
        if nulls > 0 && nulls + vals.iter().filter(|v| !v.is_nil()).count() > 1 {
            return fail!("null-element", "op" => k);
        }
        return Ok((Cow::Owned(aggregate(k, &vals)?), nulls > 0));
    }
    if v.is_nil() {
        return Ok((v, held));
    }
    // these are methods of a collection, and not operators, so there can't be a path after them
    let method = &k[1..];
    if !matches!(method, "firstObject" | "lastObject" | "anyObject" | "allObjects" | "allKeys" | "allValues" | "description") {
        return fail!("collection-operator-unknown", "op" => k);
    }
    let found = if matches!(*v, Value::Array(_) | Value::Set(_) | Value::Dictionary(_)) {
        of_collection(&v, method, reads)?
    } else {
        None
    };
    match found {
        Some(_) if !rest.is_empty() => fail!("collection-method-not-last", "op" => k),
        Some((v, held)) => Ok((Cow::Owned(v), held)),
        None => fail!("key-of-value", "key" => k, "type" => v.type_name()),
    }
}

// key_of_set is apart from key_of so that the keys of a dictionary take no longer. A set has no place for the nil of an item without the key.
#[inline(never)]
fn key_of_set<'v>(s: &Set, key: &str, reads: Reads) -> R<Cow<'v, Value>> {
    let mut out = Vec::new();
    for el in s.items(Apart::of(reads.version)).iter() {
        let without = match el {
            Value::Dictionary(m) => !m.contains_key(key),
            // its null is nil, and the one of a dictionary is an NSNull
            Value::Opaque(o) => matches!(o.key(key), Some(Value::Null)),
            _ => false,
        };
        if !without {
            let value = key_of(el, key, reads)?;
            // text that has no answer has a nil
            if !(value.is_nil() && matches!(el, Value::String(_))) {
                out.push(value.into_owned());
            }
        }
    }
    Ok(Cow::Owned(Value::Set(Set::of(out))))
}

fn key_of<'v>(base: &'v Value, key: &str, reads: Reads) -> R<Cow<'v, Value>> {
    match base {
        Value::Null => Ok(Cow::Borrowed(base)),
        Value::Dictionary(m) => Ok(m.get(key).map_or(Cow::Owned(Value::Null), Cow::Borrowed)),
        Value::Array(a) => {
            let mut out = Vec::with_capacity(a.len());
            for el in a {
                out.push(key_of(el, key, reads)?.into_owned());
            }
            Ok(Cow::Owned(Value::Array(out)))
        }
        Value::Set(s) => key_of_set(s, key, reads),
        // NSObject's self
        _ if key == "self" => Ok(Cow::Borrowed(base)),
        Value::Opaque(o) => o.key(key).map(Cow::Borrowed).ok_or_else(|| unreadable(&format!("the key {}", crate::foundation::gofmt::quote(key)), o)),
        _ => property_of(base, key, reads).map(Cow::Owned),
    }
}

// property_of is a property that a value has by itself, such as the length of text.
#[inline(never)]
fn property_of(base: &Value, key: &str, reads: Reads) -> R<Value> {
    if let Some(value) = special_property(base, key, reads) {
        return value;
    }
    match of_release(base, key, reads.version)
        .or_else(|| properties::property(base, key))
        .filter(|_| reads.has(key) && !(reads.no_integers && properties::since_10_5(base, key)))
    {
        Some(Value::Bool(b)) if reads.boolean_is_number => Ok(Value::Int(b.into())),
        // 0 is the newest release
        Some(Value::Char(c)) if b::SMALL_NUMBERS_ARE_INTS.on(reads.version) && (reads.version < [10, 5, 0] || (-1..=12).contains(&c)) => Ok(Value::Int(c.into())),
        Some(value) => Ok(value),
        None => fail!("key-of-value", "key" => key, "type" => base.type_name()),
    }
}

// of_release is a property of a number which had another value on older releases.
#[inline(never)]
fn of_release(base: &Value, key: &str, version: [u32; 3]) -> Option<Value> {
    match base {
        Value::Int(whole) if key == "boolValue" && b::BOOL_OF_32_BITS.on(version) => Some(Value::Bool(*whole as i32 != 0)),
        Value::Int(_) | Value::Real(_) if b::UNSIGNED_IS_SIGNED.on(version) => properties::old_integer(base, key),
        _ => None,
    }
}

// special_property is a property that depends on the release or on the time. It has a function of its own because it is rare (see eval_expr).
#[inline(never)]
fn special_property(base: &Value, key: &str, reads: Reads) -> Option<R<Value>> {
    Some(match base {
        Value::Data(_) | Value::Date(_) if key == "description" => description::describe(base, reads.version, MAX_KEPT).map(Value::String),
        Value::String(s) if s.is_empty() && key == "stringByRemovingPercentEncoding" && b::NO_PERCENTS_IN_NOTHING.on(reads.version) => Ok(Value::Null),
        Value::Date(d) if key == "timeIntervalSinceNow" => reads.now.map_or_else(current_time, Ok).map(|now| Value::Real(d.as_seconds() - now.as_seconds())),
        Value::String(s) if matches!(key, "pathExtension" | "stringByDeletingPathExtension") && b::EXTENSIONS_WITH_SPACES.on(reads.version) => Ok(Value::String(properties::old_path(s, key))),
        _ => return None,
    })
}

/// UNION_OPERATORS are the operators that join what a path gives for each item. Every second one leaves out what it has already.
const UNION_OPERATORS: [&str; 6] = [
    "@unionOfObjects",
    "@distinctUnionOfObjects",
    "@unionOfArrays",
    "@distinctUnionOfArrays",
    "@unionOfSets",
    "@distinctUnionOfSets",
];

// joined is what one of UNION_OPERATORS makes of the values: a set for the items of a set, and otherwise a list.
#[inline(never)]
fn joined(operator: usize, in_set: bool, values: Vec<Value>, version: [u32; 3]) -> R<Value> {
    let (op, distinct) = (UNION_OPERATORS[operator], operator % 2 == 1);
    if in_set && !distinct {
        return fail!("union-operator-needs-list", "op" => op);
    }
    let apart = Apart::of(version);
    let lists = match operator {
        4 => !b::UNION_OF_SETS_NEEDS_SETS.on(version),
        5 => b::DISTINCT_UNION_OF_SETS_TAKES_LISTS.on(version),
        _ => true,
    };
    let sets = operator > 3 || !b::UNION_OF_ARRAYS_NEEDS_ARRAYS.on(version);
    // whether it is the values of a dictionary that are joined, and not its keys
    let of_dictionary = match operator {
        4 => (!b::UNION_OF_SETS_NEEDS_ITEMS.on(version)).then_some(true),
        5 if b::DISTINCT_UNION_OF_SETS_TAKES_VALUES.on(version) => Some(true),
        5 => lists.then_some(false),
        // a set that joins them only takes a dictionary where a list takes its values, and then it takes the keys
        _ if in_set => b::UNION_OF_ARRAYS_TAKES_VALUES.on(version).then_some(false),
        _ if b::UNION_OF_ARRAYS_HAS_NO_DICTIONARIES.on(version) => None,
        _ => sets.then(|| b::UNION_OF_ARRAYS_TAKES_VALUES.on(version)),
    };
    let mut out = values;
    if operator > 1 {
        for value in std::mem::take(&mut out) {
            out.append(&mut match value {
                Value::Array(items) if lists => items,
                Value::Set(items) if sets || items.all().is_empty() => items.into_items(apart),
                Value::Dictionary(d) if of_dictionary == Some(true) || d.is_empty() && !sets => d.into_values().collect(),
                Value::Dictionary(d) if of_dictionary.is_some() => d.into_keys().map(Value::String).collect(),
                Value::Opaque(o) => return Err(unreadable(op, &o)),
                other => return fail!("union-operator-value", "op" => op, "type" => other.type_name()),
            });
        }
    }
    if !distinct {
        return Ok(Value::Array(out));
    }
    let set = Set::of(out);
    Ok(if in_set { Value::Set(set) } else { Value::Array(set.into_items(apart)) })
}

/// aggregate combines the values of @sum, @avg, @min or @max as KVC does: nil values are left out, except that @avg divides by the number of all items.
#[inline(never)]
fn aggregate(op: &str, vals: &[Value]) -> R<Value> {
    if op == "@min" || op == "@max" {
        return extreme(op, vals);
    }
    if vals.is_empty() && op == "@avg" {
        return Ok(Value::Null);
    }
    all_readable(op, vals)?;
    // a number that is NaN, or that is too large, makes it NaN
    let mut sum = Some(Digits::ZERO);
    // the whole numbers before any other, which have room to be added as they are
    let mut whole = 0i128;
    for x in vals {
        match x {
            Value::Null => {}
            Value::Int(_) | Value::Char(_) | Value::Bool(_) if sum == Some(Digits::ZERO) => whole += i128::from(int_of(x)),
            Value::Int(_) | Value::Char(_) | Value::Bool(_) | Value::Real(_) | Value::Decimal(_) | Value::String(_) => {
                sum = sum.and_then(|sum| sum.plus(std::mem::take(&mut whole).into())).zip(digits_of(x)).and_then(|(sum, x)| sum.plus(x));
            }
            _ => return fail!("aggregate-needs-numbers", "op" => op, "type" => x.type_name()),
        }
    }
    let sum = sum.and_then(|sum| sum.plus(whole.into()));
    if op == "@avg" {
        return match sum.and_then(|sum| sum.over(vals.len())) {
            Some(mean) => Ok(Value::Decimal(Box::new(mean.into()))),
            None => fail!("average-not-a-number", "op" => op),
        };
    }
    Ok(Value::Decimal(Box::new(sum.map_or_else(Decimal::nan, Decimal::from))))
}

// extreme is the smallest or the largest of the values.
#[inline(never)]
fn extreme(op: &str, vals: &[Value]) -> R<Value> {
    let mut best: Option<&Value> = None;
    for x in vals.iter().filter(|x| !x.is_nil()) {
        match best {
            None => best = Some(x),
            Some(b) => {
                let c = compared(x, b, &PLAIN).map_err(|e| named(e, op))?.unwrap_or(0);
                if (op == "@min" && c < 0) || (op == "@max" && c > 0) {
                    best = Some(x);
                }
            }
        }
    }
    Ok(best.cloned().unwrap_or(Value::Null))
}

// digits_of is the decimalValue of a number or of text. That of a real is read from its description. None is NaN.
fn digits_of(v: &Value) -> Option<Digits> {
    let read = match v {
        Value::Real(f) => return Digits::of_real(*f),
        Value::Decimal(d) => return d.digits(),
        Value::String(s) => scanned(s, true),
        _ => return Some(i128::from(int_of(v)).into()),
    };
    match read {
        Some(Scanned::Digits(digits)) => digits,
        _ => None,
    }
}

// subscript_name is a subscript as it is written.
fn subscript_name(key: &IndexKey) -> String {
    match key {
        IndexKey::Position(word) => word.to_string(),
        IndexKey::Str(k) => crate::foundation::gofmt::quote(k),
        IndexKey::Int(i) => i.to_string(),
        IndexKey::Bare { name, .. } => later_key_read(name).to_string(),
        IndexKey::Expr(e) => canonical::text_of(e),
    }
}

fn index_of(base: &Value, key: &IndexKey, apart: Apart) -> R<Value> {
    if base.is_nil() {
        // NSPredicate raises for any subscript of nil
        return fail!("subscript-of-nil", "key" => subscript_name(key));
    }
    if let Value::Opaque(o) = base {
        return Err(unreadable(&format!("[{}]", subscript_name(key)), o));
    }
    if let Value::Set(s) = base {
        let find = |v: Value| s.find(&v, apart).cloned().unwrap_or(Value::Null);
        return Ok(match key {
            IndexKey::Position("SIZE") => Value::Int(s.items(apart).len() as i64),
            // both are anyObject
            IndexKey::Position(_) => s.all().first().cloned().unwrap_or(Value::Null),
            IndexKey::Str(k) => find(Value::String(k.clone())),
            IndexKey::Int(i) => find(Value::Int(*i)),
            _ => unreachable!("it is evaluated first"),
        });
    }
    match key {
        IndexKey::Position(word) => {
            if let Value::Dictionary(m) = base {
                // the first and the last of its values
                return Ok(match *word {
                    "SIZE" => Value::Int(m.len() as i64),
                    "FIRST" => m.values().next().cloned().unwrap_or(Value::Null),
                    _ => m.values().next_back().cloned().unwrap_or(Value::Null),
                });
            }
            let arr = match base {
                Value::Array(a) => a,
                other => return fail!("position-needs-collection", "position" => word, "type" => other.type_name()),
            };
            Ok(match *word {
                "SIZE" => Value::Int(arr.len() as i64),
                "FIRST" => arr.first().cloned().unwrap_or(Value::Null),
                _ => arr.last().cloned().unwrap_or(Value::Null),
            })
        }
        // the key itself, and nothing that valueForKey: has besides
        IndexKey::Str(k) => match base {
            Value::Dictionary(m) => Ok(m.get(k).cloned().unwrap_or(Value::Null)),
            // a collection has positions, not keys
            Value::Array(_) => fail!("subscript-symbolic", "key" => k),
            other => fail!("key-of-value", "key" => k, "type" => other.type_name()),
        },
        IndexKey::Bare { .. } | IndexKey::Expr(_) => unreachable!("it is evaluated first"),
        IndexKey::Int(k) => {
            let arr = match base {
                Value::Array(a) => a,
                // a dictionary has no number keys: NSDictionary's objectForKey: gives nil
                Value::Dictionary(_) => return Ok(Value::Null),
                other => return fail!("index-needs-collection", "type" => other.type_name()),
            };
            if *k < 0 || *k >= arr.len() as i64 {
                return fail!("index-out-of-range", "index" => k, "count" => arr.len());
            }
            Ok(arr[*k as usize].clone())
        }
    }
}

struct Fold {
    case: bool,
    diacritics: bool,
    /// for ordering without modifiers: compare the canonical decompositions
    decompose: bool,
    /// for ordering with n: compare UTF-16 code units
    utf16: bool,
    unicode: Unicode,
    /// whether a boolean in a collection isn't equal to a number in the other
    booleans_apart: bool,
    /// whether the numbers in two collections are compared by their exact values, where -0.0 isn't 0
    numbers_exact: bool,
    /// whether an NSDecimalNumber that is NaN is before all numbers that it is compared with
    nan_first: bool,
    /// what two sets have as items of their own
    apart: Apart,
}

impl Fold {
    fn apply<'s>(&self, s: &'s str) -> Cow<'s, str> {
        let mut s = Cow::Borrowed(s);
        // ASCII has nothing to decompose
        let ascii = s.is_ascii();
        if self.case || self.diacritics && !ascii {
            s = folding::compared(&s, self.case, self.diacritics, self.unicode).into();
        }
        if self.decompose && !ascii {
            s = s.nfd().collect::<String>().into();
        }
        if self.utf16 {
            // a string whose order is its UTF-16 code units' order
            s = s.encode_utf16().map(|u| char::from_u32(u as u32 + 0x10000).unwrap()).collect::<String>().into();
        }
        s
    }

    fn order(&self, a: &str, b: &str) -> Ordering {
        // with [d], a string of nothing but marks is the same as an empty one, though not as another of marks
        if self.diacritics && (a.is_empty() || b.is_empty()) && a.chars().chain(b.chars()).all(|c| self.unicode.is_mark(c)) {
            return Ordering::Equal;
        }
        self.apply(a).as_bytes().cmp(self.apply(b).as_bytes())
    }

    // same is whether order has them as equal. It is called for every item of a list, and mostly there is nothing to fold.
    fn same(&self, a: &str, b: &str) -> bool {
        if !(self.case || self.diacritics || self.decompose || self.utf16) {
            return a == b;
        }
        self.order(a, b).is_eq()
    }

    // text is the string as LIKE and MATCHES take it.
    fn text<'s>(&self, s: &'s str) -> Cow<'s, str> {
        if !self.case && !self.diacritics {
            return s.into();
        }
        folding::text(s, self.case, self.diacritics, self.unicode).into()
    }

    // pattern is a pattern of MATCHES as it takes it. From 10.12, with [c] or [d] a full-width character stands for itself where the usual one would be an operator: ＊ is \*.
    fn pattern<'s>(&self, s: &'s str, rules: &Rules) -> Cow<'s, str> {
        const FULL_WIDTH: &str = "＄（）＊＋．？［＼＾｛｜｝";
        const OPERATORS: &str = "$()*+.?[\\^{|}";
        if !self.case && !self.diacritics || s.is_ascii() || !rules.escapes_full_width {
            return self.text(s);
        }
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            match FULL_WIDTH.chars().zip(OPERATORS.chars()).find(|&(full, _)| full == c) {
                Some((_, operator)) => out.extend(['\\', operator]),
                None => out.push(c),
            }
        }
        self.text(&out).into_owned().into()
    }
}

const PLAIN: Fold = Fold {
    case: false,
    diacritics: false,
    decompose: false,
    utf16: false,
    unicode: Unicode::NEWEST,
    booleans_apart: false,
    numbers_exact: false,
    nan_first: false,
    apart: Apart::NEWEST,
};

// items_of is the items of a list or a set.
fn items_of(v: &Value, apart: Apart) -> Option<Members<'_>> {
    match v {
        Value::Array(a) => Some(Members::of_list(a)),
        Value::Set(s) => Some(s.items(apart)),
        _ => None,
    }
}

// set_of is the set that UNION, INTERSECT or MINUS makes of a set or a list and what is on its right, where a dictionary stands for its values and nil changes nothing. Of two equal items it has the one on the left.
#[inline(never)]
fn set_of(op: &str, left: &Value, right: &Value, held: bool, apart: Apart) -> R<Set> {
    let wrong = |side: &str, v: &Value| match v {
        Value::Opaque(o) => Err(unreadable(op, o)),
        _ => fail!("set-operator-needs-collection", "op" => op, "side" => side, "type" => v.type_name()),
    };
    let Some(items) = items_of(left, apart) else { return wrong("left", left) };
    let mut all = op == "UNION";
    let others = match right {
        Value::Set(s) => s.clone(),
        other => Set::of(match other {
            Value::Array(a) => a.clone(),
            Value::Dictionary(d) => d.values().cloned().collect(),
            Value::Null if !held => {
                all = true;
                Vec::new()
            }
            _ => return wrong("right", right),
        }),
    };
    let mut out = Vec::with_capacity(items.len());
    for v in items.iter() {
        if all || others.find(v, apart).is_some() == (op == "INTERSECT") {
            out.push(v.clone());
        }
    }
    if all {
        out.append(&mut others.into_items(apart));
    }
    Ok(Set::of(out))
}

// qualified is ANY (or SOME), ALL or NONE of a collection's items.
fn qualified(qual: &str, l: &Value, apart: Apart, mut each: impl FnMut(&Value) -> R<bool>) -> R<bool> {
    let arr = match l {
        Value::Array(a) => Members::of_list(a),
        Value::Set(s) => s.items(apart),
        Value::Null => return Ok(qual == "ALL" || qual == "NONE"),
        Value::Opaque(o) => return Err(unreadable(qual, o)),
        other => return fail!("qualifier-needs-collection", "qual" => qual, "type" => other.type_name()),
    };
    for el in arr.iter() {
        let m = each(el)?;
        match qual {
            "ANY" if m => return Ok(true),
            "ALL" if !m => return Ok(false),
            "NONE" if m => return Ok(false),
            _ => {}
        }
    }
    Ok(qual != "ANY")
}

/// ORDERING is how strings are ordered without modifiers: by their canonical decomposition.
const ORDERING: Fold = Fold { decompose: true, ..PLAIN };

fn compare(op: &str, modifier: &str, l: &Value, r: &Value, rules: &Rules) -> R<bool> {
    // n says the strings are normalized already, so NSPredicate applies neither c nor d; other letters do nothing
    let has = |letter: u8| modifier.as_bytes().contains(&letter);
    let normalized = has(b'n');
    // on 10.6, == and the ordering operators take [d] as [cd] between two ASCII strings
    let ascii = || matches!((l, r), (Value::String(l), Value::String(r)) if l.is_ascii() && r.is_ascii());
    let fold = Fold {
        case: !normalized && (has(b'c') || rules.options_of_10_6 && has(b'd') && matches!(op, "==" | "!=" | "<" | "<=" | ">" | ">=") && ascii()),
        diacritics: !normalized && has(b'd'),
        decompose: false,
        utf16: false,
        unicode: rules.unicode,
        booleans_apart: rules.booleans_apart,
        numbers_exact: rules.numbers_exact,
        nan_first: rules.nan_first,
        apart: rules.apart,
    };
    // on 10.6, only the start and the end are compared with [n] as they are
    let literal = normalized && !(rules.options_of_10_6 && matches!(op, "CONTAINS" | "IN"));
    let within = Fold {
        booleans_apart: rules.booleans_apart,
        numbers_exact: rules.numbers_exact,
        apart: rules.apart,
        ..PLAIN
    };
    // for IN and CONTAINS, which only compare what is in the items as the items of two collections
    let member = |l: &Value, r: &Value| !(rules.members_apart && apart(l, r)) && equal(l, r, &within);
    // without modifiers, strings are ordered by their canonical decomposition; with any of c, d and n, by their characters as they are after c and d
    let ord_fold = Fold {
        decompose: !normalized && (!fold.case || rules.options_of_10_6) && !fold.diacritics,
        // n compares literally, by UTF-16 code units: "😀" orders before "ﬁ"
        utf16: normalized,
        ..fold
    };
    match op {
        "==" | "!=" => {
            // the options are for text, and the items of two lists or dictionaries are compared without them
            let plain = Fold {
                case: false,
                diacritics: false,
                ..fold
            };
            let eq = equal(l, r, if matches!(l, Value::Array(_) | Value::Dictionary(_)) { &plain } else { &fold });
            Ok(if op == "!=" { !eq } else { eq })
        }
        "<" | "<=" | ">" | ">=" => {
            let Some(c) = compared(l, r, &ord_fold)? else {
                return Ok(false);
            };
            Ok(match op {
                "<" => c < 0,
                "<=" => c <= 0,
                ">" => c > 0,
                _ => c >= 0,
            })
        }
        "BETWEEN" => between(l, r, &ord_fold),
        "BEGINSWITH" | "ENDSWITH" | "LIKE" | "MATCHES" | UTI_EQUALS => match_text(op, l, r, &fold, [normalized, literal], rules),
        "CONTAINS" => {
            if r.is_nil() {
                return Ok(false);
            }
            match l {
                Value::Null => Ok(false),
                Value::String(ls) => match r {
                    Value::String(rs) => Ok(finds(op, ls, rs, &fold, literal)),
                    other => {
                        readable(op, other, other)?;
                        fail!("contains-needs-string", "type" => other.type_name())
                    }
                },
                // a dictionary contains its values
                Value::Dictionary(m) => Ok(m.values().any(|el| member(el, r))),
                // [c] and [d] don't apply to membership, as in NSPredicate
                Value::Array(a) => Ok(a.iter().any(|el| member(el, r))),
                Value::Set(s) => Ok(s.find(r, rules.apart).is_some()),
                other => {
                    readable(op, other, other)?;
                    fail!("contains-needs-collection", "type" => other.type_name())
                }
            }
        }
        "IN" => {
            if l.is_nil() {
                // NSPredicate: nil is in no collection, not even {NULL}
                return Ok(false);
            }
            match r {
                Value::Null => Ok(false),
                // [c] and [d] don't apply to membership, as in NSPredicate
                Value::Array(a) => Ok(a.iter().any(|el| member(l, el))),
                Value::Set(s) => Ok(s.find(l, rules.apart).is_some()),
                Value::String(rs) => match l {
                    Value::String(ls) => Ok(finds(op, rs, ls, &fold, literal)),
                    other => {
                        readable(op, other, other)?;
                        fail!("in-needs-string", "type" => other.type_name())
                    }
                },
                Value::Dictionary(m) => Ok(m.values().any(|el| member(l, el))),
                other => {
                    readable(op, other, other)?;
                    fail!("in-needs-collection", "type" => other.type_name())
                }
            }
        }
        _ => fail!("internal-error", "detail" => format!("unknown operator {op}")),
    }
}

// between is compare for BETWEEN.
#[inline(never)]
fn between(l: &Value, r: &Value, fold: &Fold) -> R<bool> {
    if l.is_nil() || r.is_nil() {
        return Ok(false);
    }
    let bounds = match r {
        Value::Array(b) if b.len() == 2 => b,
        Value::Opaque(o) => return Err(unreadable("BETWEEN", o)),
        _ => return fail!("between-needs-pair"),
    };
    if let Some(b) = bounds.iter().find(|b| b.is_nil()) {
        // NSPredicate asks the bound to compare itself, and nil (NSNull) can't
        return Err(order_err(l, b));
    }
    let lo = compared(l, &bounds[0], fold)?;
    let hi = compared(l, &bounds[1], fold)?;
    // the bounds can come in either order, and are put in order first, which matters only for a NaN
    let swapped = compared(&bounds[0], &bounds[1], fold)?.is_some_and(|o| o > 0);
    let (low, high) = if swapped { (hi, lo) } else { (lo, hi) };
    Ok(low.is_some_and(|o| o >= 0) && high.is_some_and(|o| o <= 0))
}

// match_text is compare for the operators that take text on both sides. normalized is the [n] of its modifiers.
#[inline(never)]
fn match_text(op: &str, l: &Value, r: &Value, fold: &Fold, [normalized, literal]: [bool; 2], rules: &Rules) -> R<bool> {
    if matches!(r, Value::String(rs) if rs.is_empty()) && (op == "LIKE" || op == "MATCHES") {
        // an empty pattern matches nothing, whatever is on the left
        return Ok(false);
    }
    if l.is_nil() || r.is_nil() {
        return Ok(false);
    }
    let (Value::String(ls), Value::String(rs)) = (l, r) else {
        readable(op, l, r)?;
        return fail!("string-operator-types", "op" => op, "left" => l.type_name(), "right" => r.type_name());
    };
    match op {
        "BEGINSWITH" | "ENDSWITH" => Ok(finds(op, ls, rs, fold, literal)),
        UTI_EQUALS => Ok(type_name(ls, rules.unicode) == type_name(rs, rules.unicode)),
        "LIKE" => matches(&fold.text(ls), &fold.pattern(&like_pattern(rs)?, rules), normalized, rules),
        _ => matches(&fold.text(ls), &fold.pattern(rs, rules), normalized, rules),
    }
}

// type_name is the name of a type as UTI-EQUALS compares it: without case, but not without width as [c] has it.
fn type_name(name: &str, unicode: Unicode) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if c <= '\u{ffff}' {
            folding::lower(c, unicode, |part| out.push(part));
        } else {
            out.push(c);
        }
    }
    out
}

/**
compare_null compares an item of a collection that is nil, which is NSNull on the Mac (nil in an array literal, or the value of a key that an item of a collection hasn't): NSNull isn't equal to anything, not even nil, contains nothing and is in nothing, and ordering or matching it raises, except against nil.
*/
fn compare_null(op: &str, r: &Value) -> R<bool> {
    match op {
        "IN" => {
            return match r {
                Value::Null => Ok(false),
                // NSNull is in a collection that holds NSNull
                Value::Array(a) => Ok(a.iter().any(Value::is_nil)),
                Value::Set(s) => Ok(s.all().iter().any(Value::is_nil)),
                Value::Dictionary(m) => Ok(m.values().any(Value::is_nil)),
                Value::String(_) => fail!("in-needs-string", "type" => "nil"),
                Value::Opaque(o) => Err(unreadable(op, o)),
                other => fail!("in-needs-collection", "type" => other.type_name()),
            };
        }
        "==" | "CONTAINS" => return Ok(false),
        "!=" => return Ok(true),
        _ => {}
    }
    if r.is_nil() || (matches!(r, Value::String(s) if s.is_empty()) && (op == "LIKE" || op == "MATCHES")) {
        return Ok(false);
    }
    fail!("null-element", "op" => op)
}

// as_whole is a number as an i64, without its fraction.
fn as_whole(v: &Value) -> i64 {
    match v {
        Value::Real(f) => *f as i64,
        Value::Decimal(d) => d.as_i64(),
        _ => int_of(v),
    }
}

// is_char says whether a value is a boolean or a charValue. NSNumber has one type for both, which arithmetic doesn't take.
fn is_char(v: &Value) -> bool {
    matches!(v, Value::Bool(_) | Value::Char(_))
}

// int_of is an integer or a boolean as an i64.
fn int_of(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i,
        Value::Char(c) => i64::from(*c),
        Value::Bool(true) => 1,
        _ => 0,
    }
}

fn equal(l: &Value, r: &Value, fold: &Fold) -> bool {
    if let Some((lf, li)) = num(l) {
        return match num(r) {
            // two integers are compared exactly, as NSNumber does (9007199254740993 isn't 9007199254740992)
            Some((_, true)) if li => int_of(l) == int_of(r),
            Some((rf, _)) => match (l, r) {
                (Value::Decimal(a), Value::Decimal(b)) => a == b,
                // a NaN is itself
                _ => lf == rf || lf.is_nan() && rf.is_nan(),
            },
            None => false,
        };
    }
    match (l, r) {
        (Value::Null, r) => r.is_nil(),
        (Value::String(a), Value::String(b)) => fold.same(a, b),
        (Value::Date(a), Value::Date(b)) => a.as_seconds() == b.as_seconds() || a.is_nan() && b.is_nan(),
        (Value::Data(a), Value::Data(b)) => a == b,
        (Value::Opaque(a), Value::Opaque(b)) => a.id == b.id,
        (Value::Symbol(a), Value::Symbol(b)) => a == b,
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| equal_item(x, y, fold)),
        (Value::Set(a), Value::Set(b)) => a.equals(b, fold.apart),
        (Value::Dictionary(a), Value::Dictionary(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|other| equal_item(v, other, fold))),
        _ => false,
    }
}

// apart is whether only one of the two is a boolean.
fn apart(l: &Value, r: &Value) -> bool {
    matches!(l, Value::Bool(_)) != matches!(r, Value::Bool(_))
}

// equal_item is equal for two items of collections.
fn equal_item(l: &Value, r: &Value, fold: &Fold) -> bool {
    if fold.booleans_apart && apart(l, r) {
        return false;
    }
    let decimals = || matches!((l, r), (Value::Decimal(_), Value::Decimal(_)));
    if fold.numbers_exact && num(l).is_some_and(|(f, _)| !f.is_nan()) && num(r).is_some() && !decimals() {
        return by_value(l, true) == by_value(r, true);
    }
    equal(l, r, fold)
}

// compared is order for a comparison operator, where a NaN is between the negative numbers, of which -0.0 is one, and 0, as NSNumber's compare: has it. Between two NSDecimalNumbers it is before all numbers. The functions don't order it.
fn compared(l: &Value, r: &Value, fold: &Fold) -> R<Option<i32>> {
    if let (Some((lf, _)), Some((rf, _))) = (num(l), num(r)) {
        let decimal = matches!(l, Value::Decimal(_));
        let decimals = decimal && matches!(r, Value::Decimal(_));
        let first = decimals || decimal && fold.nan_first;
        match (lf.is_nan(), rf.is_nan()) {
            (true, false) => return Ok(Some(if !first && rf.is_sign_negative() { 1 } else { -1 })),
            (false, true) => return Ok(Some(if !decimals && lf.is_sign_negative() { -1 } else { 1 })),
            _ => {}
        }
    }
    order(l, r, fold)
}

/*
order_opaque is order for two values where one is an object that only the caller can read: two of one type that have an order can be compared. Its error says that compare: can't use it, and named or locate puts what asked for that in its place.
*/
fn order_opaque(l: &Value, r: &Value) -> R<Option<i32>> {
    if let (Value::Opaque(a), Value::Opaque(b)) = (l, r) {
        if let (Some(Value::String(x)), Some(Value::String(y)), true) = (a.order(), b.order(), a.name == b.name) {
            return Ok(Some(x.cmp(y) as i32));
        }
    }
    Err(readable("compare:", l, r).expect_err("one is opaque"))
}

// named is an error of order with what the values are put in order for.
fn named(mut e: PredicateEvaluationError, using: &str) -> PredicateEvaluationError {
    if e.code == "value-not-readable" {
        e.args[0].1 = using.into();
    }
    e
}

// steps counts what is compared or made, for the tests of how the time grows.
#[cfg(not(test))]
pub(crate) fn steps() {}
#[cfg(test)]
pub(crate) use tests::steps;

// order compares two numbers (booleans count as 1 and 0), two strings (by their characters after fold) or two dates; None when one side is nil, and two nils are the same.
fn order(l: &Value, r: &Value, fold: &Fold) -> R<Option<i32>> {
    steps();
    if l.is_nil() && r.is_nil() {
        return Ok(Some(0));
    }
    if l.is_nil() || r.is_nil() {
        return Ok(None);
    }
    if matches!(l, Value::Opaque(_)) || matches!(r, Value::Opaque(_)) {
        return order_opaque(l, r);
    }
    if let Some((lf, li)) = num(l) {
        let Some((rf, ri)) = num(r) else {
            return fail!("order-number", "type" => r.type_name());
        };
        if li && ri {
            return Ok(Some(int_of(l).cmp(&int_of(r)) as i32));
        }
        if let (Value::Decimal(a), Value::Decimal(b)) = (l, r) {
            return Ok(Some(a.order(b) as i32));
        }
        return Ok(Some(if lf < rf {
            -1
        } else if lf > rf {
            1
        } else {
            0
        }));
    }
    match l {
        Value::String(a) => match r {
            Value::String(b) => Ok(Some(fold.order(a, b) as i32)),
            _ => fail!("order-string", "type" => r.type_name()),
        },
        Value::Date(a) => match r {
            // one that isn't a number is neither before nor after any other
            Value::Date(b) => Ok(Some(a.as_seconds().partial_cmp(&b.as_seconds()).map_or(0, |o| o as i32))),
            _ => fail!("order-date", "type" => r.type_name()),
        },
        _ => fail!("order-unordered", "type" => l.type_name()),
    }
}

// by_order is order for a sort, where items that can't be ordered stay as they are.
fn by_order(a: &Value, b: &Value) -> Ordering {
    order(a, b, &PLAIN).ok().flatten().unwrap_or(0).cmp(&0)
}

// order_err is the error for ordering l against r, which can't be ordered against it.
fn order_err(l: &Value, r: &Value) -> PredicateEvaluationError {
    if let Err(e) = readable("BETWEEN", l, r) {
        return e;
    }
    let e: R<()> = match l {
        Value::Int(_) | Value::Char(_) | Value::Real(_) | Value::Decimal(_) | Value::Bool(_) => fail!("order-number", "type" => r.type_name()),
        Value::String(_) => fail!("order-string", "type" => r.type_name()),
        Value::Date(_) => fail!("order-date", "type" => r.type_name()),
        _ => fail!("order-unordered", "type" => l.type_name()),
    };
    e.unwrap_err()
}

/**
arith applies + - * / ** the way NSNumber does: whole numbers stay whole, so 7 / 2 is 3; any real makes a real.

A date plus or minus a number of seconds (or a boolean) is a date, a number plus a date too, and a date minus a date is the seconds between them. Otherwise NSPredicate's decimal arithmetic raises an exception for a boolean in + - * and /, but ** takes it as 1 or 0.
*/
fn arith(op: &str, l: &Value, r: &Value) -> R<Value> {
    // an exponent is read with doubleValue, so text can be one, and nil is 0
    if let ("**", Some((base, _)), Value::Null | Value::String(_)) = (op, num(l), r) {
        let exponent = if let Value::String(s) = r { properties::leading_real(s) } else { 0.0 };
        return Ok(Value::Real(base.powf(exponent)));
    }
    readable(op, l, r)?;
    if l.is_nil() || r.is_nil() {
        return fail!("arithmetic-with-nil");
    }
    if let Some(d) = date_arith(op, l, r) {
        return d;
    }
    if op != "**" && (is_char(l) || is_char(r)) {
        return fail!("arithmetic-boolean", "name" => op);
    }
    let (Some((lf, li)), Some((rf, ri))) = (num(l), num(r)) else {
        return fail!("arithmetic-types", "left" => l.type_name(), "right" => r.type_name());
    };
    let whole = li && ri;
    let (a, b) = (int_of(l), int_of(r));
    Ok(match op {
        "+" if whole => Value::Int(a.wrapping_add(b)),
        "+" => Value::Real(lf + rf),
        "-" if whole => Value::Int(a.wrapping_sub(b)),
        "-" => Value::Real(lf - rf),
        "*" if whole => Value::Int(a.wrapping_mul(b)),
        "*" => Value::Real(lf * rf),
        // NSNumber's integer division by zero gives 0, without an exception; a real one gives ±Inf or NaN
        "/" if whole => Value::Int(if b == 0 { 0 } else { a.wrapping_div(b) }),
        "/" => Value::Real(lf / rf),
        // a power is always a real, as in NSPredicate: 7 ** 2 / 2 is 24.5
        "**" => Value::Real(lf.powf(rf)),
        _ => return fail!("internal-error", "detail" => format!("unknown operator {op}")),
    })
}

// date_arith is arithmetic with a date on either side; None when neither side is a date.
fn date_arith(op: &str, l: &Value, r: &Value) -> Option<R<Value>> {
    if !matches!(l, Value::Date(_)) && !matches!(r, Value::Date(_)) {
        return None;
    }
    // a number of seconds; a boolean is 1 or 0 here, unlike in other arithmetic
    let seconds = |v: &Value| num(v).map(|(f, _)| f);
    Some(match (l, r) {
        (Value::Date(a), Value::Date(b)) if op == "-" => Ok(Value::Real(a.as_seconds() - b.as_seconds())),
        (Value::Date(a), _) if op == "+" || op == "-" => match seconds(r) {
            Some(f) => Ok(Value::Date(a.plus_seconds(if op == "-" { -f } else { f }))),
            None => fail!("arithmetic-types", "left" => l.type_name(), "right" => r.type_name()),
        },
        (_, Value::Date(b)) if op == "+" => match seconds(l) {
            Some(f) => Ok(Value::Date(b.plus_seconds(f))),
            None => fail!("arithmetic-types", "left" => l.type_name(), "right" => r.type_name()),
        },
        _ => fail!("arithmetic-types", "left" => l.type_name(), "right" => r.type_name()),
    })
}

// folded reports an expression that NSPredicate reduces to a constant while it parses: a literal, its negation, and CAST of those.
pub(crate) fn folded(e: &Expr) -> bool {
    match e {
        Expr::Lit { .. } => true,
        Expr::Neg { x, .. } => folded(x),
        Expr::Call { name, args, .. } => name == "CAST" && args.len() >= 2 && args[..2].iter().all(folded),
        _ => false,
    }
}

// log10 is the base-10 logarithm, exact for a power of ten.
fn log10(f: f64) -> f64 {
    let r = f.log10();
    let k = r.round();
    if r.is_finite() && 10f64.powf(k) == f {
        return k;
    }
    r
}

fn whole(f: f64, is_int: bool) -> Value {
    if is_int && f == f.trunc() {
        Value::Int(f as i64)
    } else {
        Value::Real(f)
    }
}

// call runs an NSExpression function, other than FUNCTION, which read_by_selector has.
fn call(name: &str, args: &[Value], env: &mut Env) -> R<Value> {
    if let Some(r) = env.host.and_then(|h| h.function(name, args)) {
        return r;
    }
    let need = |n: usize| -> R<()> {
        if args.len() != n {
            return fail!("function-arguments", "name" => name, "count" => n, "got" => args.len());
        }
        Ok(())
    };
    if name == "distinct:" {
        return fail!("distinct-in-memory");
    }
    if args.is_empty() && name.ends_with(':') && name != "noindex:" && env.has(&b::COUNT_SUM_CRASH) {
        return Err(env.crashes(&b::COUNT_SUM_CRASH));
    }
    if !matches!(name, "noindex:" | "CAST" | CAST_CALL) {
        all_readable(name, args)?;
    }
    match name {
        "now" => {
            need(0)?;
            Ok(Value::Date(env.now()?))
        }
        // a number below 1, of the 31 bits that random(3) has
        "random" => {
            need(0)?;
            Ok(Value::Real(env.random()? as f64 / 2_147_483_648.0))
        }
        "randomn:" => random_below(args.first().unwrap_or(&Value::Null), env),
        "CAST" | CAST_CALL => call_cast(args, env),
        "sum:" | "count:" | "min:" | "max:" | "average:" | "median:" | "mode:" | "stddev:" => {
            need(1)?;
            call_collection(name, &args[0], env)
        }
        "add:to:" | "from:subtract:" | "multiply:by:" | "divide:by:" | "raise:toPower:" => {
            need(2)?;
            let op = match name {
                "add:to:" => "+",
                "from:subtract:" => "-",
                "multiply:by:" => "*",
                "divide:by:" => "/",
                _ => "**",
            };
            old_arith(op, args[0].clone(), args[1].clone(), [false; 2], env)
        }
        "modulus:by:" => {
            need(2)?;
            modulus(&args[0], &args[1])
        }
        "sqrt:" | "log:" | "ln:" | "exp:" | "floor:" | "ceiling:" | "abs:" | "trunc:" => {
            need(1)?;
            call_number(name, &args[0], env)
        }
        "bitwiseAnd:with:" | "bitwiseOr:with:" | "bitwiseXor:with:" | "leftshift:by:" | "rightshift:by:" | "onesComplement:" => {
            need(if name == "onesComplement:" { 1 } else { 2 })?;
            call_bitwise(name, args)
        }
        // its argument; with none, nil
        "noindex:" => Ok(args.first().cloned().unwrap_or(Value::Null)),
        "length:" | "uppercase:" | "lowercase:" | "canonical:" => {
            need(1)?;
            call_text(name, &args[0], env.version)
        }
        _ => fail!("function-not-evaluated", "name" => name),
    }
}

// call_cast is call for a CAST.
#[inline(never)]
fn call_cast(args: &[Value], env: &mut Env) -> R<Value> {
    // the parser makes sure there are two; NSPredicate ignores more, and CAST to nil leaves the value as it is
    if args[1].is_nil() {
        return Ok(args[0].clone());
    }
    let to = match &args[1] {
        Value::String(s) => s.as_str(),
        _ => "",
    };
    let same = to == "NSNumber" && num(&args[0]).is_some() || to == "NSDate" && matches!(args[0], Value::Date(_));
    if same && env.has(&b::NUMBER_CAST) {
        return fail!("cast-impossible", "value" => show(&args[0], 30), "target" => to);
    }
    if to == "NSString" && args[0].is_nil() && env.has(&b::CAST_NIL_TO_STRING) {
        env.decided(&b::CAST_NIL_TO_STRING);
        return Ok(Value::String("<null>".into()));
    }
    let value = match &args[0] {
        v @ (Value::Array(_) | Value::Set(_) | Value::Dictionary(_)) if to == "NSString" => {
            let text = env.reads().description(v)?;
            env.made(&text);
            text
        }
        v => cast(v, to, env.version)?,
    };
    if matches!(to, "NSString" | "NSDecimalNumber") {
        decided_by_description(&args[0], &value, env);
    }
    Ok(value)
}

// random_below is the function randomn:, a random whole number that is less than another. NSPredicate has the remainder of a division by it, so one below a negative number is what one below its positive is, and for 0, which nil is too, the number is any.
#[inline(never)]
fn random_below(limit: &Value, env: &mut Env) -> R<Value> {
    if num(limit).is_none() && !limit.is_nil() {
        return fail!("function-needs-number", "name" => "randomn:", "type" => limit.type_name());
    }
    let whole = as_whole(limit);
    if env.has(&b::RANDOMN_OF_ZERO) && (whole == 0 || env.version < [10, 5, 0] && (whole as i32 == 0 || matches!(limit, Value::Real(_)) && whole == i64::MAX)) {
        return Err(env.crashes(&b::RANDOMN_OF_ZERO));
    }
    let number = env.random()?;
    Ok(Value::Int(number.checked_rem(whole).unwrap_or(number)))
}

// call_collection is call for a function of the items of a collection.
#[inline(never)]
fn call_collection(name: &str, of: &Value, env: &mut Env) -> R<Value> {
    // median: and mode: sort a list, which a set can't do
    let items = items_of(of, Apart::of(env.version)).filter(|_| !matches!((name, of), ("median:" | "mode:", Value::Set(_))));
    let Some(items) = items else {
        return fail!("function-needs-collection", "name" => name, "type" => of.type_name());
    };
    if name == "count:" {
        return Ok(Value::Int(items.len() as i64));
    }
    let arr = &*items.as_list();
    let every_other: Vec<Value>;
    let arr = if matches!(name, "min:" | "max:") && arr.len() > 1 && env.has(&b::EVERY_OTHER_ITEM) {
        env.decided(&b::EVERY_OTHER_ITEM);
        every_other = arr.iter().step_by(2).cloned().collect();
        &every_other
    } else {
        arr
    };
    if name == "median:" {
        return median(arr);
    }
    let (ns, all_int) = numbers(name, arr)?;
    if name == "mode:" || name == "stddev:" {
        return statistic(name, arr, &ns, all_int);
    }
    if ns.is_empty() {
        if name == "sum:" {
            return Ok(Value::Int(0));
        }
        return fail!("function-empty-collection", "name" => name);
    }
    Ok(match name {
        // whole numbers add as integers, exactly and wrapping as i64, as NSExpression does
        "sum:" if all_int => Value::Int(arr.iter().fold(0i64, |a, x| a.wrapping_add(int_of(x)))),
        "sum:" => Value::Real(ns.iter().fold(0.0, |a, b| a + b)),
        // the item itself, compared exactly, as NSExpression returns it
        "min:" | "max:" => {
            // from the last item back, taking a strictly smaller (min:) or larger (max:) one, as NSExpression does: so a NaN never wins against what comes after it, and stays when it is last
            let mut best = arr.len() - 1;
            for i in (0..best).rev() {
                // a NaN is neither smaller nor larger, also between two NSDecimalNumbers
                let c = if ns[i].is_nan() || ns[best].is_nan() {
                    0
                } else {
                    order(&arr[i], &arr[best], &PLAIN)?.unwrap_or(0)
                };
                if (name == "min:" && c < 0) || (name == "max:" && c > 0) {
                    best = i;
                }
            }
            let b = &arr[best];
            // with a real among them, the result is a real
            if all_int {
                b.clone()
            } else {
                Value::Real(num(b).unwrap().0)
            }
        }
        // whole numbers add as integers, wrapping, before the division
        _ if all_int => Value::Real(arr.iter().fold(0i64, |a, x| a.wrapping_add(int_of(x))) as f64 / ns.len() as f64),
        _ => Value::Real(ns.iter().fold(0.0, |a, b| a + b) / ns.len() as f64),
    })
}

// median is call for median: of a list.
#[inline(never)]
fn median(arr: &[Value]) -> R<Value> {
    // the lower middle item in compare: order, of any items that can be ordered
    if arr.is_empty() {
        return fail!("function-empty-collection", "name" => "median:");
    }
    if arr.len() > 1 && arr.iter().any(|el| el.is_nil()) {
        return fail!("null-element", "op" => "median:");
    }
    // the first item that can't be ordered fails against the one that would be last of those before it
    let mut last = &arr[0];
    for el in &arr[1..] {
        if order(el, last, &PLAIN).map_err(|e| named(e, "median:"))?.unwrap_or(0) >= 0 {
            last = el;
        }
    }
    // no item passes a NaN
    let mut all = Vec::new();
    for part in arr.split_inclusive(|v| num(v).is_some_and(|(f, _)| f.is_nan())) {
        all.append(&mut sorted(part.to_vec(), &by_order));
    }
    let m = all.len() / 2;
    if all.len() % 2 == 1 {
        return Ok(all[m].clone());
    }
    let s = arith("+", &all[m - 1], &all[m])?;
    // the mean is a real only when both are reals; otherwise both are read as whole numbers, whose sum can wrap
    let pair = [&all[m - 1], &all[m]];
    if !pair.iter().all(|v| matches!(v, Value::Real(_) | Value::Decimal(_))) {
        let [a, b] = pair.map(as_whole);
        return Ok(Value::Int(a.wrapping_add(b) / 2));
    }
    arith("/", &s, &Value::Int(2))
}

// numbers is the numbers of a list as doubles, for the function name, and whether all are whole numbers.
#[inline(never)]
fn numbers(name: &str, list: &[Value]) -> R<(Vec<f64>, bool)> {
    all_readable(name, list)?;
    let mut out = Vec::with_capacity(list.len());
    let mut all_int = true;
    for a in list {
        if is_char(a) {
            return fail!("arithmetic-boolean", "name" => name);
        }
        let Some((f, is_int)) = num(a) else {
            return fail!("function-needs-numbers", "name" => name, "type" => a.type_name());
        };
        all_int = all_int && is_int;
        out.push(f);
    }
    Ok((out, all_int))
}

// call_text is call for a function of text.
#[inline(never)]
fn call_text(name: &str, arg: &Value, version: [u32; 3]) -> R<Value> {
    let Value::String(s) = arg else {
        return fail!("function-needs-string", "name" => name, "type" => arg.type_name());
    };
    Ok(match name {
        "length:" => Value::Int(s.encode_utf16().count() as i64),
        "uppercase:" => Value::String(properties::uppercase(s)),
        "canonical:" => Value::String(if b::CANONICAL_KEEPS_LENGTH.on(version) {
            canonical_in_place(s, b::unicode(version))
        } else {
            canonical_text(s, b::unicode(version))
        }),
        _ => Value::String(properties::lowercase(s)),
    })
}

// canonical_text is the function canonical:, a string without case, diacritics and width, in its compatibility composition. A half-width ﾞ or ﾟ isn't put together with the letter before it, and one byte order mark at the start is dropped.
fn canonical_text(s: &str, unicode: Unicode) -> String {
    let folded = folding::text(s.strip_prefix(MARK).unwrap_or(s), true, true, unicode);
    composition(&folded, true, &HALF_WIDTH_MARKS, Hangul::Written)
}

/*
canonical_in_place is canonical: up to macOS 27.0.1, whose answer has as many UTF-16 units as the argument. NSPredicate does it in a buffer of that length and then takes all of the buffer. So what is longer is cut off, and what is shorter has the units after it that were at the end before.

The buffer is folded first and then composed, one letter with its marks at a time, or one syllable of Hangul when it is composed. When a part of it gets shorter, what follows moves to the front, and the last units stay where they are too.
*/
#[inline(never)]
fn canonical_in_place(s: &str, unicode: Unicode) -> String {
    // what is behind the end of the text, the last unit first
    let mut behind: Vec<u16> = Vec::new();
    let mut replace = |text: &str, syllables: bool, with: &dyn Fn(&str) -> String| {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut out = String::with_capacity(text.len());
        let mut chars = text.char_indices().peekable();
        while let Some((from, first)) = chars.next() {
            let mut old = first.len_utf16();
            let mut to = from + first.len_utf8();
            let mut parts = hangul_parts(first, 0);
            while let Some((at, mark)) = chars.next_if(|&(_, c)| {
                parts = hangul_parts(c, parts);
                unicode.is_mark(c) || syllables && parts > 1
            }) {
                old += mark.len_utf16();
                to = at + mark.len_utf8();
            }
            let new = with(&text[from..to]);
            let length = new.encode_utf16().count();
            if length < old {
                behind.extend(units[units.len() - (old - length)..].iter().rev());
            } else {
                behind.truncate(behind.len().saturating_sub(length - old));
            }
            out.push_str(&new);
        }
        out
    };
    let folded = replace(s, false, &|part| folding::text(part, true, true, unicode));
    let composed = replace(&folded, true, &|part| composition(part, true, &HALF_WIDTH_MARKS, Hangul::Written));
    let units: Vec<u16> = composed.encode_utf16().chain(behind.into_iter().rev()).take(s.encode_utf16().count()).collect();
    String::from_utf16_lossy(&units)
}

// modulus is the function modulus:by:.
#[inline(never)]
fn modulus(l: &Value, r: &Value) -> R<Value> {
    if is_char(l) || is_char(r) {
        return fail!("arithmetic-boolean", "name" => "modulus:by:");
    }
    let (Some((a, ai)), Some((b, bi))) = (num(l), num(r)) else {
        return fail!("modulus-arguments");
    };
    if ai && bi && b == 0.0 {
        // as with integer division, modulus 0 gives 0 in NSExpression
        return Ok(Value::Int(0));
    }
    if ai && bi {
        // whole numbers exactly, with the sign of the dividend as fmod
        return Ok(Value::Int(int_of(l).wrapping_rem(int_of(r))));
    }
    Ok(Value::Real(a % b))
}

// call_bitwise is call for a function of the bits of one or two numbers.
#[inline(never)]
fn call_bitwise(name: &str, args: &[Value]) -> R<Value> {
    // a real loses its fraction, as a cast to a 64-bit integer has it
    let mut bits = [0i64; 2];
    for (n, a) in bits.iter_mut().zip(args) {
        if num(a).is_none() {
            return fail!("function-needs-number", "name" => name, "type" => a.type_name());
        }
        *n = as_whole(a);
    }
    let [a, b] = bits;
    Ok(Value::Int(match name {
        "bitwiseAnd:with:" => a & b,
        "bitwiseOr:with:" => a | b,
        "bitwiseXor:with:" => a ^ b,
        // by the number of places modulo 64
        "leftshift:by:" => a.wrapping_shl(b as u32),
        "rightshift:by:" => a.wrapping_shr(b as u32),
        _ => !a,
    }))
}

// call_number is call for a function of one number.
#[inline(never)]
fn call_number(name: &str, arg: &Value, env: &mut Env) -> R<Value> {
    if name == "abs:" && is_char(arg) {
        return fail!("arithmetic-boolean", "name" => name);
    }
    let read;
    let of = match name {
        "abs:" => arg,
        _ => {
            read = old_number(arg.clone(), env);
            &read
        }
    };
    let Some((f, is_int)) = num(of) else {
        return fail!("function-needs-number", "name" => name, "type" => arg.type_name());
    };
    Ok(match name {
        "sqrt:" => Value::Real(f.sqrt()),
        "log:" => Value::Real(log10(f)),
        "ln:" => Value::Real(f.ln()),
        "exp:" => Value::Real(f.exp()),
        "floor:" => Value::Real(f.floor()),
        "ceiling:" => Value::Real(f.ceil()),
        "trunc:" => Value::Real(f.trunc()),
        // a whole number exactly
        _ => match arg {
            Value::Int(n) => Value::Int(n.wrapping_abs()),
            _ => whole(f.abs(), is_int),
        },
    })
}

// statistic is mode: or stddev: of the numbers of a collection, of which ns has the doubles.
fn statistic(name: &str, arr: &[Value], ns: &[f64], all_int: bool) -> R<Value> {
    if arr.is_empty() {
        return fail!("function-empty-collection", "name" => name);
    }
    if name == "stddev:" {
        let sum = if all_int {
            arr.iter().fold(0i64, |a, x| a.wrapping_add(int_of(x))) as f64
        } else {
            ns.iter().sum()
        };
        let mean = sum / ns.len() as f64;
        return Ok(Value::Real((ns.iter().map(|n| (n - mean) * (n - mean)).sum::<f64>() / ns.len() as f64).sqrt()));
    }
    // the most frequent numbers in order; where none is there twice, the smallest alone
    let sorted = sorted(arr.to_vec(), &by_order);
    let runs: Vec<&[Value]> = sorted.chunk_by(|a, b| equal(a, b, &PLAIN)).collect();
    let most = runs.iter().map(|r| r.len()).max().unwrap_or(0);
    let modes = runs.iter().filter(|r| r.len() == most).take(if most == 1 { 1 } else { usize::MAX });
    Ok(Value::Array(modes.map(|r| r[0].clone()).collect()))
}

// decided_by_description notes the switches with a rule that is a guess for the description of a value: for a date in it, and for a long list on 10.4.
#[inline(never)]
fn decided_by_description(value: &Value, description: &Value, env: &mut Env) {
    fn has_date(value: &Value) -> bool {
        match value {
            Value::Date(_) => true,
            Value::Array(items) => items.iter().any(has_date),
            Value::Set(set) => set.all().iter().any(has_date),
            Value::Dictionary(members) => members.values().any(has_date),
            _ => false,
        }
    }
    if env.has(&b::DATE_DESCRIPTION) && has_date(value) {
        env.decided(&b::DATE_DESCRIPTION);
    }
    // the longest that was recorded on one line has 50
    if env.has(&b::LONG_DESCRIPTION) && !matches!(value, Value::String(_)) && matches!(description, Value::String(s) if s.len() > 50) {
        env.decided(&b::LONG_DESCRIPTION);
    }
}

/*
date_of_text reads 2001-01-02 03:04:05 +0100, 2001-01-02 03:04:05 GMT and 2001-01-02T03:04:05Z.

Only the years 100 to 4000 are what they say. A later one gives nil, and one below 100 has two digits for NSPredicate, whatever is in front of them: 0032 to 0099 are 1932 to 1999, 0013 to 0031 give nil, and up to 0012 it is the month, so that 0003-04-05 is March 4, 2005. 0000 is the year of today, which isn't read here.
*/
fn date_of_text(s: &str) -> Option<Value> {
    let (date_time, zone) = s.split_at_checked(19)?;
    let zone = match zone {
        "Z" | " GMT" | " UTC" => "Z".to_string(),
        _ => {
            let z = zone.strip_prefix(' ')?;
            if z.len() != 5 || !z.starts_with(['+', '-']) || !z.as_bytes()[1..].iter().all(u8::is_ascii_digit) {
                return None;
            }
            format!("{}:{}", &z[..3], &z[3..])
        }
    };
    let (date, time) = date_time.split_at_checked(10)?;
    let time = time.strip_prefix([' ', 'T'])?;
    let read = |date: &str| Date::from_rfc3339(&format!("{date}T{time}{zone}"));
    let as_written = read(date)?;
    let day: u32 = date[8..].parse().ok()?;
    let date = match date[..4].parse().ok()? {
        0 => return None,
        month @ 1..=12 => read(&format!("{}-{month:02}-{}", if day < 30 { 2000 + day } else { 1900 + day }, &date[5..7]))?,
        13..=31 | 4001.. => return Some(Value::Null),
        year @ 32..=99 => read(&format!("{}{}", 1900 + year, &date[4..]))?,
        _ => as_written,
    };
    Some(Value::Date(date))
}

// cast converts like CAST(x, 'NSNumber' | 'NSString' | 'NSDate' | 'NSDecimalNumber').
fn cast(v: &Value, to: &str, version: [u32; 3]) -> R<Value> {
    if v.is_nil() {
        if to == "NSString" {
            return Ok(Value::Null);
        }
        return fail!("cast-nil", "target" => to);
    }
    match to {
        "NSNumber" => {
            if let Value::Bool(b) = v {
                // a boolean is an NSNumber already, and stays a boolean
                return Ok(Value::Bool(*b));
            }
            if num(v).is_some() {
                return Ok(v.clone());
            }
            if let Value::String(s) = v {
                if let Some(n) = number_of_text(s, false) {
                    return Ok(n);
                }
            }
            if let Value::Date(d) = v {
                return Ok(Value::Real(d.as_seconds()));
            }
        }
        "NSString" => match v {
            Value::Opaque(o) => {
                if let Some(description) = o.key("description") {
                    return Ok(description.clone());
                }
            }
            _ => return Ok(Value::String(description::describe(v, version, MAX_KEPT)?)),
        },
        "NSDate" => {
            if let Value::Date(d) = v {
                return Ok(Value::Date(*d));
            }
            if let Some((f, _)) = num(v) {
                return Ok(Value::Date(Date::from_seconds(f)));
            }
            // NSPredicate reads text as a date written in English, such as tomorrow; this library reads only what is a date and time with its time zone
            if let Value::String(s) = v {
                if s.is_empty() {
                    return Ok(Value::Null);
                }
                if let Some(d) = date_of_text(s) {
                    return Ok(d);
                }
                return fail!("cast-date-text", "value" => show(v, 30));
            }
        }
        // NSPredicate reads it from the description of what it casts, so it has 16 digits of a real
        "NSDecimalNumber" => {
            // so it is the year of a date, which its description begins with
            let number = !matches!(v, Value::Array(_) | Value::Set(_) | Value::Dictionary(_) | Value::Data(_) | Value::Opaque(_));
            if let (true, Ok(s)) = (number, description::describe(v, version, MAX_KEPT)) {
                if let Some(n) = number_of_text(&s, true) {
                    return Ok(n);
                }
            }
        }
        "NSURL" | "Class" => return fail!("cast-not-evaluated", "target" => to),
        _ => return fail!("cast-unknown-target", "target" => to),
    }
    readable("CAST", v, v)?;
    fail!("cast-impossible", "value" => show(v, 30), "target" => to)
}

/**
number_of_text is the number CAST reads text as, which is what NSScanner and NSDecimalNumber read at its start: '12abc' is 12, 0x10 is 16 and a sign or a point alone is 0. A zero in front of other digits makes it octal. With decimal it is what NSDecimalNumber reads alone, which has no hexadecimal digits, so that 0x10 is 0, and any whole number. The exponent counts without any digits before it, so e128 is too large for it. None is text that doesn't start as a number, such as inf, or a number that NSDecimalNumber can't hold.
*/
fn number_of_text(s: &str, decimal: bool) -> Option<Value> {
    match scanned(s, decimal)? {
        Scanned::Value(v) => Some(v),
        Scanned::Digits(digits) => digits.map(|d| Value::Decimal(Box::new(d.into()))),
    }
}

// Scanned is what scanned reads: a number that isn't an NSDecimalNumber, or the digits of one, without them for NaN.
enum Scanned {
    Value(Value),
    Digits(Option<Digits>),
}

fn scanned(s: &str, decimal: bool) -> Option<Scanned> {
    let s = s.trim_start();
    let (negative, digits) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    // a whole number past 64 bits is the nearest one within them
    let whole = |magnitude: Option<u128>| {
        let n = i128::try_from(magnitude.unwrap_or(1 << 64)).unwrap_or(1 << 64);
        Value::Int((if negative { -n } else { n }).clamp(i64::MIN.into(), i64::MAX.into()) as i64)
    };
    let signed = |f: f64| Value::Real(if negative { -f } else { f });
    let run = |s: &str, radix: u32| s.find(|c: char| !c.is_digit(radix)).unwrap_or(s.len());

    if let Some(hex) = digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")).filter(|_| !decimal) {
        let (n, rest) = hex.split_at(run(hex, 16));
        let fraction = rest.strip_prefix('.');
        return Some(Scanned::Value(match fraction {
            None if rest.is_empty() && !n.is_empty() => whole(u128::from_str_radix(n, 16).ok()),
            Some(f) if run(f, 16) == f.len() && !(n.is_empty() && f.is_empty()) => {
                let of = |digits: &str| digits.chars().fold(0.0, |sum, c| sum * 16.0 + f64::from(c.to_digit(16).unwrap_or(0)));
                signed(of(n) + of(f) / 16f64.powi(f.len() as i32))
            }
            // only the 0 before the x is a number
            _ => Value::Real(0.0),
        }));
    }

    let (n, mut rest) = digits.split_at(run(digits, 10));
    // with a zero in front it is octal, and not a whole number to the scanner if it has an 8 or a 9
    let radix = if n.len() > 1 && n.starts_with('0') { 8 } else { 10 };
    if rest.is_empty() && !n.is_empty() && !decimal && run(n, radix) == n.len() {
        return Some(Scanned::Value(whole(u128::from_str_radix(n, radix).ok())));
    }
    let mut fraction = "";
    let point = rest.starts_with('.');
    if point {
        (fraction, rest) = rest[1..].split_at(run(&rest[1..], 10));
    }
    let mut exponent = 0i64;
    let raised = rest.starts_with(['e', 'E']);
    if raised {
        let e = &rest[1..];
        let sign = usize::from(e.starts_with(['+', '-']));
        let end = sign + run(&e[sign..], 10);
        if end > sign {
            exponent = e[..end].parse().unwrap_or(if e.starts_with('-') { -99_999 } else { 99_999 });
            rest = &e[end..];
        } else if negative && !e.starts_with(['+', '-', '.', 'e', 'E']) && (n.to_string() + fraction).bytes().all(|digit| digit == b'0') {
            // -0e and -example: NSDecimalNumber stops at the e before it takes the sign off the 0, and a negative 0 is its NaN
            return Some(Scanned::Digits(None));
        }
    }
    if digits.len() == s.len() && n.is_empty() && !point && !raised {
        return None;
    }
    // what isn't a double as it is written is an NSDecimalNumber
    if decimal || !(point && rest.is_empty()) || n.is_empty() && fraction.is_empty() {
        return Some(Scanned::Digits(Digits::read(negative, &(n.to_string() + fraction), exponent - fraction.len() as i64)));
    }
    Some(Scanned::Value(signed(digits.parse().ok()?)))
}

/*
constant is the value of an expression that NSPredicate reduces to one while it parses, or the exception it raises then. None is any other expression.

With a version it is the constant as that release has it, where a CAST to nil is what it casts.
*/
fn constant(e: &Expr, version: Option<[u32; 3]>) -> Option<R<Value>> {
    steps();
    match e {
        Expr::Lit { val, .. } => Some(Ok(val.clone())),
        Expr::Neg { x, .. } => match constant(x, version)?.ok()? {
            Value::Bool(b) => Some(Ok(Value::Int(-i64::from(b)))),
            v @ (Value::Int(_) | Value::Real(_) | Value::Decimal(_)) => arith("-", &Value::Int(0), &v).ok().map(Ok),
            _ => None,
        },
        Expr::Call { name, args, .. } if name == "CAST" => constant_cast(args, version),
        _ => None,
    }
}

// reduced is constant as a release has it, where that raises nothing.
pub(crate) fn reduced(e: &Expr, version: [u32; 3]) -> Option<Value> {
    constant(e, Some(version))?.ok()
}

// constant_cast is constant for a CAST, by its arguments.
pub(crate) fn constant_cast(args: &[Expr], version: Option<[u32; 3]>) -> Option<R<Value>> {
    let Expr::Lit { val: to, .. } = args.get(1)? else { return None };
    let v = constant(&args[0], version)?;
    Some(match (to, v) {
        (Value::Null, v) if version.is_some() => v,
        (Value::String(to), Ok(v)) => match (v, version) {
            // it can be long, and there can be many CASTs in one another
            (v @ Value::String(_), _) if to == "NSString" => Ok(v),
            (v, version) => cast(&v, to, version.unwrap_or([u32::MAX; 3])),
        },
        (Value::String(_), e) => e,
        _ => return None,
    })
}

// finds says whether s has sub, after fold, where op says: at the start for BEGINSWITH, at the end for ENDSWITH and anywhere for CONTAINS and IN. An empty sub is nowhere, as in NSString's rangeOfString:. With [n], characters are compared as they are, without canonical equivalence.
fn finds(op: &str, s: &str, sub: &str, fold: &Fold, literal: bool) -> bool {
    // on Mac OS X 10.4 and 10.5, [d] ignores case too
    let ignores_case = fold.diacritics && !fold.case && fold.unicode < folding::DIVISIBLE;
    if literal || s.is_ascii() && sub.is_ascii() && !ignores_case {
        let (s, sub) = (fold.apply(s), fold.apply(sub));
        return !sub.is_empty()
            && match op {
                "BEGINSWITH" => s.starts_with(&*sub),
                "ENDSWITH" => s.ends_with(&*sub),
                _ => s.contains(&*sub),
            };
    }
    let place = match op {
        "BEGINSWITH" => Place::Start,
        "ENDSWITH" => Place::End,
        _ => Place::Anywhere,
    };
    folding::finds(s, sub, place, fold.case, fold.diacritics, fold.unicode)
}

// For a pattern that remembering states can't help, one with a backreference for example. NSPredicate gives up too, after about half a second.
const MATCH_STEPS: u64 = 20_000_000;

/// Hangul is which letters are composed to a syllable.
#[derive(Clone, Copy, PartialEq)]
enum Hangul {
    /// all that become its parts, as in Unicode
    Any,
    /// only the ones that are its parts as they are written
    Written,
}

/// HALF_WIDTH_MARKS are the marks that Foundation doesn't put together with the letter before them.
const HALF_WIDTH_MARKS: [char; 2] = ['ﾞ', 'ﾟ'];

// hangul_parts is how many parts of a syllable there are with c, which comes after so many.
fn hangul_parts(c: char, before: u8) -> u8 {
    match c {
        '\u{1100}'..='\u{1112}' => 1,
        '\u{1161}'..='\u{1175}' if before == 1 => 2,
        '\u{11a8}'..='\u{11c2}' if before == 2 => 3,
        _ => 0,
    }
}

/*
composition is NFKC, or NFC if it isn't compatible, with two things that Foundation does another way:

- With Hangul::Written, a syllable is only composed from two or three letters that are its parts as they are written. The ㄱ of a keyboard only becomes such a letter here, and 가 is a syllable already, so what follows those stays apart.
- The marks in apart aren't put together with the letter before them, which Foundation does with a half-width ﾞ or ﾟ.

Both are only cut off from what is before them, since a vowel or a final consonant goes together with nothing else.
*/
#[inline(never)]
fn composition(s: &str, compatible: bool, apart: &[char], hangul: Hangul) -> String {
    let mut out = String::with_capacity(s.len());
    let mut push = |part: &str| if compatible { out.extend(part.nfkc()) } else { out.extend(part.nfc()) };
    let mut from = 0;
    // how many parts of a syllable are before this character
    let mut parts = 0;
    for (at, c) in s.char_indices() {
        parts = hangul_parts(c, parts);
        let is_hangul = matches!(c, '\u{1161}'..='\u{1175}' | '\u{11a8}'..='\u{11c2}' | '\u{3131}'..='\u{3163}' | '\u{ffa1}'..='\u{ffdc}');
        if is_hangul && parts == 0 && hangul == Hangul::Written || apart.contains(&c) {
            push(&s[from..at]);
            from = at;
        }
    }
    push(&s[from..]);
    out
}

/// Rules is how a release compares text, takes the patterns of LIKE and MATCHES, and compares the items of collections.
struct Rules {
    unicode: Unicode,
    /// the version of ICU, whose regular expressions they are
    icu: u32,
    /// whether . takes a line break
    dot_all: bool,
    /// whether a full-width operator stands for itself with [c] or [d]
    escapes_full_width: bool,
    /// whether a pattern that isn't valid in its compatibility composition is taken in its canonical one
    canonical: bool,
    /// how the letters of Hangul are composed
    hangul: Hangul,
    /// whether [c], [d] and [n] do what they do on 10.6 alone
    options_of_10_6: bool,
    /// whether a boolean isn't equal to a number in == between collections, and in IN and CONTAINS
    booleans_apart: bool,
    members_apart: bool,
    /// whether the numbers in two collections are compared by their exact values, where -0.0 isn't 0
    numbers_exact: bool,
    // whether an NSDecimalNumber that is NaN is before every number
    nan_first: bool,
    apart: Apart,
}

impl Rules {
    const NEWEST: Rules = Rules {
        unicode: Unicode::NEWEST,
        icu: crate::uregex::ICU_VERSION,
        dot_all: true,
        escapes_full_width: true,
        canonical: true,
        hangul: Hangul::Written,
        options_of_10_6: false,
        booleans_apart: false,
        members_apart: false,
        numbers_exact: false,
        nan_first: false,
        apart: Apart::NEWEST,
    };

    fn of(env: &Env, modifier: &str) -> Rules {
        Rules {
            unicode: b::unicode(env.version),
            icu: b::icu(env.version),
            dot_all: !env.has(&b::DOT_AND_LINE_BREAKS),
            // 10.5 composes them with [c] alone
            escapes_full_width: !env.has(&b::FULL_WIDTH_OPERATORS) || env.version[..2] == [10, 5] && modifier.contains('d'),
            canonical: !env.has(&b::CANONICAL_PATTERNS),
            hangul: if env.has(&b::HANGUL_COMPOSED) { Hangul::Any } else { Hangul::Written },
            options_of_10_6: env.has(&b::OPTIONS_OF_10_6),
            booleans_apart: env.has(&b::BOOLEANS_APART),
            members_apart: env.has(&b::MEMBERS_APART),
            numbers_exact: env.has(&b::NUMBERS_EXACT),
            nan_first: env.has(&b::NAN_FIRST),
            apart: Apart::of(env.version),
        }
    }
}

/// KEPT_REGEXES is how many compiled patterns a thread keeps, and KEPT_PATTERN the bytes of the longest one it does, which together bound the memory they take.
const KEPT_REGEXES: usize = 32;
const KEPT_PATTERN: usize = 512;

/// A kept regular expression and what it was compiled from: the version of ICU, the flags and the pattern.
struct KeptRegex {
    icu: u32,
    flags: Flags,
    regex: Arc<Regex>,
}

thread_local! {
    /// the ones used last, the latest at the end
    static REGEXES: RefCell<Vec<KeptRegex>> = const { RefCell::new(Vec::new()) };
}

/*
regex compiles a pattern, or finds it among those this thread used last. A predicate has the same pattern for every object it is evaluated with, and a program often has the same for many strings, and compiling one with \w, \b or \p takes many times as long as matching a short text.

An error isn't kept, so an invalid pattern is compiled each time.

Apple's own characters have the properties that the release has for them.
*/
#[inline(never)]
pub(crate) fn regex(icu: u32, pattern: &str, flags: Flags) -> Result<Arc<Regex>, crate::uregex::Error> {
    let kept = REGEXES.with_borrow_mut(|all| {
        let at = all.iter().rposition(|k| k.icu == icu && k.flags == flags && k.regex.pattern() == pattern)?;
        all[at..].rotate_left(1);
        all.last().map(|k| k.regex.clone())
    });
    if let Some(regex) = kept {
        return Ok(regex);
    }
    let regex = Arc::new(Regex::for_icu(icu, pattern, flags | Flags::APPLE_CHARACTERS)?);
    if pattern.len() <= KEPT_PATTERN {
        REGEXES.with_borrow_mut(|all| {
            if all.len() == KEPT_REGEXES {
                all.remove(0);
            }
            all.push(KeptRegex { icu, flags, regex: regex.clone() });
        });
    }
    Ok(regex)
}

/**
matches is MATCHES, and LIKE with the pattern it is translated to, after [c] and [d], which apply to both sides: [c] makes the pattern itself lower case, \D included. All of the text has to match. As in NSPredicate, . takes line breaks, ^ and $ match at each line, and a match that takes too long is no match.

Both sides are compared in their compatibility composition, where ² is 2. A pattern that this makes invalid, such as [é-ſ], which becomes [é-s], is taken in its canonical composition, and so is the text then. With [n] they are compared as they are.
*/
fn matches(text: &str, pattern: &str, normalized: bool, rules: &Rules) -> R<bool> {
    let flags = if rules.dot_all { Flags::DOTALL | Flags::MULTILINE } else { Flags::MULTILINE };
    let new = |pattern: String| regex(rules.icu, &pattern, flags);
    let composed = |s: &str| if normalized { s.to_string() } else { composition(s, true, &HALF_WIDTH_MARKS, rules.hangul) };
    let (regex, text): (Arc<Regex>, String) = match new(composed(pattern)) {
        Ok(regex) => (regex, composed(text)),
        Err(e) if normalized || !rules.canonical => return fail!("matches-pattern-invalid", "error" => e),
        Err(e) => match new(composition(pattern, false, &[], rules.hangul)) {
            Ok(regex) => (regex, composition(text, false, &[], rules.hangul)),
            Err(_) => return fail!("matches-pattern-invalid", "error" => e),
        },
    };
    match regex.is_full_match(&text, Limits::default().steps(MATCH_STEPS)) {
        Ok(found) => Ok(found),
        Err(e) if e.kind == ErrorKind::TimeOut => Ok(false),
        Err(e) => fail!("matches-stack-overflow", "error" => e),
    }
}

/**
like_pattern is the regular expression for a pattern of LIKE: * is any run of characters and ? one, and a backslash makes the next character literal (one at the end raises). NSPredicate does the same, which shows: a full-width ＋ of the pattern is an operator once both sides are in their compatibility composition, so "C＋＋" isn't LIKE itself.
*/
fn like_pattern(pattern: &str) -> R<String> {
    let mut out = String::with_capacity(pattern.len() + 8);
    let mut cs = pattern.chars();
    while let Some(c) = cs.next() {
        let literal = match c {
            '*' => {
                out.push_str(".*");
                continue;
            }
            '?' => {
                out.push('.');
                continue;
            }
            '\\' => match cs.next() {
                Some(c) => c,
                // after an escaped backslash it is left out
                None if pattern.ends_with("\\\\\\") => break,
                None => return fail!("like-trailing-backslash"),
            },
            c => c,
        };
        if literal.is_ascii() && !literal.is_ascii_alphanumeric() {
            out.push('\\');
        }
        out.push(literal);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::expression::CompiledExpression;
    use crate::foundation::parser::PredicateArgument;

    thread_local!(static STEPS: Cell<usize> = const { Cell::new(0) });

    pub(crate) fn steps() {
        STEPS.set(STEPS.get() + 1);
    }

    pub(crate) fn steps_of(run: impl FnOnce()) -> usize {
        let before = STEPS.get();
        run();
        STEPS.get() - before
    }

    // median: takes a few comparisons for each item in any order, and gives what putting one item after the other in its place gives, also where one can't be ordered.
    #[test]
    fn median_sorts_by_merging() {
        let e = CompiledExpression::compile("median:(SELF)", &[], &ReleaseRequest::LatestStable).unwrap();
        let median = |items: &[Value]| e.value(&Value::Array(items.to_vec()), &Variables::new(), None);
        let n = 20_000;
        for of in [&(|i| i) as &dyn Fn(i64) -> i64, &|i| n - i, &|i| i * 7919 % n, &|i| (i % 2) * n - i] {
            let items: Vec<Value> = (0..n).map(|i| Value::Int(of(i))).collect();
            let steps = steps_of(|| assert!(median(&items).is_ok()));
            assert!(steps < 20 * n as usize, "{steps}");
        }
        let one = [
            Value::Int(1),
            Value::Int(3),
            Value::Real(2.5),
            Value::Real(2.0),
            Value::Int(2),
            Value::Real(f64::NAN),
            Value::Int(-1),
            Value::String("a".into()),
            Value::Bool(true),
        ];
        let mut random = 1u64;
        for seed in 0..20_000usize {
            // few of them have a text
            let kinds = if seed % 4 == 0 { 9 } else { 7 };
            let mut next = || {
                random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                one[(random >> 33) as usize % kinds].clone()
            };
            let items: Vec<Value> = (0..1 + seed % 8).map(|_| next()).collect();
            let (mut placed, mut first) = (items.clone(), None);
            for i in 1..placed.len() {
                for j in (1..=i).rev() {
                    let before = order(&placed[j], &placed[j - 1], &PLAIN).unwrap_or_else(|e| {
                        first.get_or_insert(e);
                        None
                    });
                    if before != Some(-1) {
                        break;
                    }
                    placed.swap(j, j - 1);
                }
            }
            let (got, m) = (median(&items), placed.len() / 2);
            match first {
                Some(e) => assert_eq!(got.unwrap_err().message, e.message, "{items:?}"),
                None if placed.len() % 2 == 1 => assert_eq!(format!("{:?}", got.unwrap()), format!("{:?}", placed[m]), "{items:?}"),
                None => {
                    let middle = Value::Array(placed[m - 1..=m].to_vec());
                    let mean = e.value(&middle, &Variables::new(), None);
                    // of two that are in this order already
                    assert_eq!(format!("{got:?}"), format!("{mean:?}"), "{items:?}");
                }
            }
        }
    }

    // What CASTs in one another make of a constant takes one pass for each of them, and a long text is no reason to take more.
    #[test]
    fn nested_casts_are_read_once_each() {
        let steps = |depth: usize| {
            let format = format!("{}'a'{} == 'a'", "CAST(".repeat(depth), ", 'NSString')".repeat(depth));
            let p = NSPredicate::predicate_with_format(&format, &[], &ReleaseRequest::LatestStable).unwrap();
            steps_of(|| {
                assert_eq!(p.predicate_format(), "\"a\" == \"a\"");
                assert_eq!(p.predicate_format_warnings(), []);
                p.view();
            })
        };
        let (some, more) = (steps(40), steps(80));
        assert!(more < 5 * some && more < 6 * 80 * 80, "{some} and {more}");
    }

    // A subscript is written as text only for an error, with every key in its own place.
    #[test]
    fn a_subscript_is_named_for_its_error_alone() {
        let object = |a: Value| Value::Dictionary([("a".to_string(), a), ("x".to_string(), Value::Dictionary([("k".to_string(), Value::Int(1))].into()))].into());
        let keys = ["%K", "b.%K", "c"].map(|key| PredicateArgument::KeyPath(key.to_string()));
        let p = NSPredicate::predicate_with_format("x.a[count:({%K, '%K', %K, %K}) - 4] == 1", &keys, &ReleaseRequest::LatestStable).unwrap();
        let mut answer = Ok(false);
        assert_eq!(
            steps_of(|| answer = p.evaluate_with_object(&object(Value::Array(vec![Value::String("k".into())])), &Variables::new())),
            0
        );
        assert_eq!(answer, Ok(true));
        let e = p.evaluate_with_object(&object(Value::Array(vec![Value::Int(7)])), &Variables::new()).unwrap_err();
        assert_eq!((e.code, &*e.args[0].1), ("key-path-not-text", "a[count:({%K, \"%K\", b.%K, c}) - 4]"));
    }

    // A pattern is found again only for the same version and flags, and the one used longest ago makes room.
    #[test]
    fn the_patterns_used_last_are_kept() {
        let newest = crate::uregex::ICU_VERSION;
        let get = |icu, pattern: &str, flags| regex(icu, pattern, flags).unwrap();
        let first = get(newest, "a.b", Flags::DOTALL);
        for i in 0..2 * KEPT_REGEXES {
            assert!(Arc::ptr_eq(&first, &get(newest, "a.b", Flags::DOTALL)), "{i}");
            assert!(!Arc::ptr_eq(&first, &get(newest, "a.b", Flags::MULTILINE)));
            assert!(!Arc::ptr_eq(&first, &get(54, "a.b", Flags::DOTALL)));
            get(newest, &format!("a.b{i}"), Flags::DOTALL);
        }
        for i in 0..KEPT_REGEXES {
            get(newest, &format!("other{i}"), Flags::DOTALL);
        }
        assert!(!Arc::ptr_eq(&first, &get(newest, "a.b", Flags::DOTALL)));

        let long = "a".repeat(KEPT_PATTERN + 1);
        assert!(!Arc::ptr_eq(&get(newest, &long, Flags::DOTALL), &get(newest, &long, Flags::DOTALL)));
        assert_eq!(REGEXES.with_borrow(Vec::len), KEPT_REGEXES);
        assert!(regex(newest, "(", Flags::DOTALL).is_err() && regex(newest, "(", Flags::DOTALL).is_err());
    }
}
