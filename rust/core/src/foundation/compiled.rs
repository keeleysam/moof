//! A predicate compiled for one release: parsed once, with what that release reads otherwise already in its tree, so that evaluating it again costs only the evaluation.

use crate::foundation::behavior::{SUBQUERY_KEEPS_VARIABLES, SUBSTITUTES_FIRST, WRITTEN_NIL};
use crate::foundation::canonical::{self, CanonicalFormat};
use crate::foundation::encoding::{check_bound, refused};
use crate::foundation::error::{PredicateCompileError, PredicateEvaluationError, Warning};
use crate::foundation::eval::{bare_words, before_evaluating, evaluate_compiled, folded, ignored_predicates, is_cast, Bound, EvaluationInputs, PredicateResult, Variables};
use crate::foundation::host::PredicateHost;
use crate::foundation::observe::{NoObserver, PredicateObserver};
use crate::foundation::parser::{exprs_mut, hold_lists, parse_with, Expr, Pred, PredicateArgument, Scope, ASSIGN, CAST_CALL};
use crate::foundation::release::{resolve_release, Release, ReleaseRequest};
use crate::foundation::value::Value;
use crate::foundation::view::drop_options;
use std::collections::BTreeMap;

/// RULES_VERSION is the version of the rules this library compiles a predicate by. It goes up when the same format, arguments and release would compile to another tree.
pub const RULES_VERSION: u32 = 1;

/// PredicateSource is what a predicate was compiled from: its format string and arguments, and the values of the variables substituted into it since (None if there was no substitution, and empty if none replaced anything).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PredicateSource {
    pub format: String,
    pub arguments: Vec<PredicateArgument>,
    pub variables: Option<Variables>,
}

/// NSPredicate is a predicate compiled for one macOS release, to evaluate any number of times as that release does. It doesn't change, so threads can share it.
#[derive(Clone, Debug)]
pub struct NSPredicate {
    /// with the literals as the release reads them, and the lists of constants holding their values
    pub(crate) tree: Pred,
    pub(crate) release: Release,
    /// the release as it was asked for, or None for the latest stable: the warnings about the choice depend on it
    pub(crate) requested: Option<String>,
    pub(crate) source: Option<PredicateSource>,
    /// the RULES_VERSION it was compiled by
    pub(crate) rules_version: u32,
    /// the creation warnings: about the release chosen, then about what the release reads otherwise, then about a null that a substitution wrote
    pub(crate) warnings: Vec<Warning>,
    /// where in the format the %@ are that a null filled: NSPredicate has an NSNull there, and the tree the nil that is also written
    pub(crate) nulls: Vec<usize>,
}

impl NSPredicate {
    /// predicate_with_format is predicateWithFormat:argumentArray: for the release a request names. It fails where the release can't be resolved, the format doesn't parse, or the release doesn't parse it.
    pub fn predicate_with_format(format: &str, arguments: &[PredicateArgument], release: &ReleaseRequest) -> Result<NSPredicate, PredicateCompileError> {
        NSPredicate::compile_with(format, arguments, release, false)
    }

    /// predicate_with_value is predicateWithValue:, which answers value for every object. It fails only where the release can't be resolved.
    pub fn predicate_with_value(value: bool, release: &ReleaseRequest) -> Result<NSPredicate, PredicateCompileError> {
        NSPredicate::predicate_with_format(if value { "TRUEPREDICATE" } else { "FALSEPREDICATE" }, &[], release)
    }

    // any_cast is taking a constant that CAST can't cast, and ANYKEY anywhere, which a predicate read from an encoding can have.
    fn compile_with(format: &str, arguments: &[PredicateArgument], release: &ReleaseRequest, any_cast: bool) -> Result<NSPredicate, PredicateCompileError> {
        let (requested, release, mut warnings) = choose(release)?;
        let (mut tree, key_arguments, nulls) = match parse_with(format, arguments, any_cast, release) {
            Ok(p) => (p.root, p.key_arguments, p.nulls),
            Err(e) => {
                return Err(PredicateCompileError {
                    code: e.code,
                    message: e.message,
                    phase: "parse",
                    position: Some(e.position),
                    args: e.args,
                    warnings,
                })
            }
        };
        let literals = match before_evaluating(&tree, format, release, &mut warnings) {
            Ok(l) => l,
            Err(e) => {
                return Err(PredicateCompileError {
                    code: e.code,
                    message: e.message,
                    phase: "parse",
                    position: None,
                    args: e.args,
                    warnings,
                })
            }
        };
        exprs_mut(&mut tree, &mut Scope::default(), &mut |e, _| {
            if let Expr::Lit { span, val } = e {
                if let Some(v) = literals.get(span.start) {
                    *val = v.clone();
                }
            }
        });
        hold_lists(&mut tree);
        // a string that filled a %K is kept as the key path it is, so that it makes the same predicate as one
        let mut arguments = arguments.to_vec();
        for i in key_arguments {
            if let PredicateArgument::Value(Value::String(path)) = &mut arguments[i] {
                arguments[i] = PredicateArgument::KeyPath(std::mem::take(path));
            }
        }
        Ok(NSPredicate {
            tree,
            release,
            requested,
            source: Some(PredicateSource {
                format: format.to_string(),
                arguments,
                variables: None,
            }),
            rules_version: RULES_VERSION,
            warnings,
            nulls,
        })
    }

    /*
    with_release is the predicate for another release: what its source compiles to there, with the same variables substituted. It fails as compiling and substituting do, and with compiled-source-mismatch where the tree isn't what the source gives for the present release.

    A predicate without a source keeps its tree, whose literals stay as the release it was compiled for read them, and fails where the new release doesn't parse it.

    It fails with compiled-too-large where the result's encoding would be longer than decode reads.
    */
    pub fn with_release(&self, release: &ReleaseRequest) -> Result<NSPredicate, PredicateCompileError> {
        let moved = self.moved(release)?;
        moved.check_length()?;
        Ok(moved)
    }

    // moved is with_release without measuring the result's encoding.
    pub(crate) fn moved(&self, release: &ReleaseRequest) -> Result<NSPredicate, PredicateCompileError> {
        match &self.source {
            Some(source) => {
                self.check_source()?;
                NSPredicate::recompile(source, release)
            }
            None => self.revalidated(release),
        }
    }

    // built is a predicate without a source, of a tree that is checked for the release. The warnings given are those about the release, and those about its words come after them.
    pub(crate) fn built(mut tree: Pred, release: Release, requested: Option<String>, rules_version: u32, warnings: Vec<Warning>) -> Result<NSPredicate, PredicateCompileError> {
        drop_options(&mut tree, release);
        let mut made = NSPredicate {
            tree,
            release,
            requested,
            source: None,
            rules_version,
            warnings,
            nulls: Vec::new(),
        };
        made.validate()?;
        ignored_predicates(&made.tree, &mut made.warnings);
        bare_words(&made.tree, &mut made.warnings);
        Ok(made)
    }

    // revalidated is the predicate's own tree for another release.
    fn revalidated(&self, release: &ReleaseRequest) -> Result<NSPredicate, PredicateCompileError> {
        let (requested, release, warnings) = choose(release)?;
        NSPredicate::built(self.tree.clone(), release, requested, self.rules_version, warnings)
    }

    /*
    predicate_with_substitution_variables is predicateWithSubstitutionVariables:, the predicate with each free $variable that substitution_variables has replaced by its value, as the release does it. A variable a SUBQUERY binds isn't free in that SUBQUERY's predicate, and up to 10.6 every variable in a SUBQUERY stays. So does one without a value, for which 10.4 raises: variable-not-bound.

    A value goes where the variable was and changes nothing around it, so -$x with 5 is 0 - 5, and with a boolean raises as it did. On 10.4 a null is NSNull, which Value doesn't have. Where that would make another answer it fails with substitution-changes-answer, and elsewhere the result has the warning substitution-unconfirmed.

    The source records the value of every free variable that has one, so that with_release can replace what this release doesn't. It fails with compiled-too-large where the encoding would be longer than decode reads.
    */
    pub fn predicate_with_substitution_variables(&self, substitution_variables: &Variables) -> Result<NSPredicate, PredicateCompileError> {
        let substituted = self.substituted(substitution_variables)?;
        substituted.check_length()?;
        Ok(substituted)
    }

    // substituted is predicate_with_substitution_variables without measuring the result's encoding: decode's text is already within the limit, and with_release, which comes here through recompile, measures afterward.
    pub(crate) fn substituted(&self, variables: &Variables) -> Result<NSPredicate, PredicateCompileError> {
        let version = self.release.version();
        let stays = |scope: &Scope| scope.subqueries > 0 && SUBQUERY_KEEPS_VARIABLES.on(version);
        // replaced is the name of a variable that the release replaces, if it has a value
        let replaced = |e: &Expr, scope: &Scope| match e {
            Expr::Var { name, .. } if !scope.bound.contains(name) && !stays(scope) => Some(name.clone()),
            _ => None,
        };
        let given = |e: &Expr, scope: &Scope| replaced(e, scope).filter(|name| variables.contains_key(name));
        // how many times each value is used, the free variables that have one, and the first variable without one or with a null where it matters
        let (mut uses, mut used) = (BTreeMap::new(), Variables::new());
        let (mut missing, mut null, mut assigned) = (None, None, None);
        let mut tree = self.tree.clone();
        exprs_mut(&mut tree, &mut Scope::default(), &mut |e, scope| {
            if let Expr::Var { name, .. } = e {
                match variables.get(name) {
                    Some(_) if scope.bound.contains(name) => {}
                    Some(value) => {
                        used.entry(name.clone()).or_insert_with(|| value.clone());
                    }
                    None => missing = missing.take().or_else(|| replaced(e, scope)),
                }
            }
            if let Some(name) = given(e, scope) {
                *uses.entry(name).or_insert(0u64) += 1;
            }
            if WRITTEN_NIL.on(version) {
                let nil = nil_matters(e).into_iter().filter_map(|x| given(x, scope)).find(|name| variables[name].is_nil());
                null = null.take().or(nil);
            }
            // what the parser would make a constant of, with the value there, stays what it is
            match e {
                Expr::Arith { op, left, .. } if op == ASSIGN => assigned = assigned.take().or(given(left, scope)),
                Expr::Neg { span, x } if given(x, scope).is_some() => {
                    let zero = Expr::Lit { span: *span, val: Value::Int(0) };
                    let x = std::mem::replace(&mut **x, zero.clone());
                    *e = Expr::Arith {
                        span: *span,
                        op: "-".to_string(),
                        left: Box::new(zero),
                        right: Box::new(x),
                    };
                }
                Expr::Call { name, args, .. } if name == "CAST" && args[..2].iter().all(|a| folded(a) || given(a, scope).is_some()) && !args[..2].iter().all(folded) => {
                    *name = CAST_CALL.to_string();
                }
                _ => {}
            }
        });
        let mut warnings: Vec<Warning> = self.warnings.iter().filter(|w| w.code != UNCONFIRMED).cloned().collect();
        let fails = |code, name: Option<String>| PredicateCompileError {
            warnings: warnings.clone(),
            ..refused(code, &[("name", name.unwrap_or_default())])
        };
        if missing.is_some() && SUBSTITUTES_FIRST.on(version) {
            return Err(fails("variable-not-bound", missing));
        }
        if null.is_some() {
            return Err(fails("substitution-changes-answer", null));
        }
        // from 10.7 NSPredicate puts the value there too, and raises when it is evaluated
        if assigned.is_some() && version >= [10, 7, 0] {
            return Err(fails("assigned-variable-has-value", assigned));
        }
        check_bound(variables, &uses).map_err(|e| PredicateCompileError { warnings: warnings.clone(), ..e })?;
        exprs_mut(&mut tree, &mut Scope::default(), &mut |e, scope| {
            if let Some(name) = given(e, scope) {
                *e = Expr::Lit {
                    span: e.span(),
                    val: variables[&name].clone(),
                };
            }
        });
        // a list may have become one of constants
        hold_lists(&mut tree);
        let nulls = used.values().any(Value::is_nil);
        let mut source = self.source.clone();
        if let Some(s) = &mut source {
            // one that is recorded already is replaced on some release, so the first value stays
            let recorded = s.variables.get_or_insert_with(Variables::new);
            used.into_iter().for_each(|(name, value)| _ = recorded.entry(name).or_insert(value));
        }
        if WRITTEN_NIL.on(version) && (nulls || has_nulls(source.as_ref())) {
            warnings.push(unconfirmed());
        }
        let substituted = NSPredicate {
            tree,
            release: self.release,
            requested: self.requested.clone(),
            source,
            rules_version: self.rules_version,
            warnings,
            nulls: self.nulls.clone(),
        };
        substituted.validate()?;
        Ok(substituted)
    }

    // recompile compiles a source for a release, and substitutes into it the variables the source records.
    pub(crate) fn recompile(source: &PredicateSource, release: &ReleaseRequest) -> Result<NSPredicate, PredicateCompileError> {
        let compiled = NSPredicate::compile_with(&source.format, &source.arguments, release, true)?;
        match &source.variables {
            Some(v) => compiled.substituted(v),
            None => Ok(compiled),
        }
    }

    /// canonical_format writes the predicate as a format string and arguments that from_canonical compiles, for its release, back to the same tree (same_tree). The same tree is always written alike. One output reads correctly only for its own release: a FUNCTION selector of Mac OS X 10.5 written with \u003a.
    pub fn canonical_format(&self) -> CanonicalFormat {
        canonical::print(&self.tree, self.source.is_none())
    }

    /// from_canonical compiles what canonical_format wrote. It is predicate_with_format, except for a constant that CAST can't cast: predicate_with_format refuses it, as NSPredicate does, but a predicate read from an encoding can have one, and evaluating it raises.
    pub fn from_canonical(format: &str, arguments: &[PredicateArgument], release: &ReleaseRequest) -> Result<NSPredicate, PredicateCompileError> {
        NSPredicate::compile_with(format, arguments, release, true)
    }

    /// evaluate_with_object is evaluateWithObject:substitutionVariables:. Its error is where NSPredicate would raise an exception. evaluate_detailed also gives the warnings.
    pub fn evaluate_with_object(&self, object: &Value, substitution_variables: &Variables) -> Result<bool, PredicateEvaluationError> {
        self.evaluate_detailed(object, substitution_variables, None).outcome
    }

    /// evaluate_detailed is evaluate_with_object with the warnings, which are the creation warnings and then its own. inputs are what now() returns and the seed of random(), or None for the system's.
    pub fn evaluate_detailed(&self, object: &Value, substitution_variables: &Variables, inputs: impl Into<EvaluationInputs>) -> PredicateResult {
        self.evaluate_bound(object, Bound::of(substitution_variables), inputs.into())
    }

    // evaluate_bound is evaluate_detailed where some of the variables can be kept ones.
    pub(crate) fn evaluate_bound(&self, object: &Value, variables: Bound, inputs: EvaluationInputs) -> PredicateResult {
        evaluate_compiled(self, object, variables, inputs, None, &mut NoObserver)
    }

    /**
    evaluate_observed is evaluate_detailed with a host, which can answer key paths and functions itself, and an observer, which is told each step.

    The places both are given are those in the format the predicate was compiled from. A predicate read from an encoding has no places: they are all empty.
    */
    pub fn evaluate_observed<'t>(
        &'t self,
        object: &Value,
        substitution_variables: &Variables,
        inputs: impl Into<EvaluationInputs>,
        host: Option<&dyn PredicateHost>,
        observer: &mut dyn PredicateObserver<'t>,
    ) -> PredicateResult {
        evaluate_compiled(self, object, Bound::of(substitution_variables), inputs.into(), host, observer)
    }

    /// release is the release the predicate behaves as.
    pub fn release(&self) -> Release {
        self.release
    }

    /// warnings are the creation warnings: those about the release chosen, about what it reads otherwise and about a null that a substitution wrote.
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// source is what the predicate was compiled from, where that is known.
    pub fn source(&self) -> Option<&PredicateSource> {
        self.source.as_ref()
    }
}

// choose resolves the release a request names, giving also the request as a predicate keeps it.
pub(crate) fn choose(release: &ReleaseRequest) -> Result<(Option<String>, Release, Vec<Warning>), PredicateCompileError> {
    let requested = match release {
        ReleaseRequest::LatestStable => None,
        ReleaseRequest::Named(s) => Some(s.clone()),
    };
    let (release, warnings) = resolve_release(release).map_err(|e| PredicateCompileError {
        code: e.code,
        message: e.message,
        phase: "release",
        position: None,
        args: e.args,
        warnings: Vec::new(),
    })?;
    Ok((requested, release, warnings))
}

pub(crate) const UNCONFIRMED: &str = "substitution-unconfirmed";

// unconfirmed is the warning of a predicate that 10.4 has an NSNull in, from a substitution.
pub(crate) fn unconfirmed() -> Warning {
    Warning::new(UNCONFIRMED, Vec::new())
}

// has_nulls says whether a source has a null among the values substituted into it.
pub(crate) fn has_nulls(source: Option<&PredicateSource>) -> bool {
    source.and_then(|s| s.variables.as_ref()).is_some_and(|v| v.values().any(Value::is_nil))
}

// nil_matters is the parts of an expression for which 10.4 tells the nil of a variable, an NSNull, from one that is written: what a key path, a subscript, arithmetic and CAST take.
fn nil_matters(e: &Expr) -> Vec<&Expr> {
    match e {
        Expr::Key { base: x, .. } | Expr::Index { base: x, .. } | Expr::Neg { x, .. } => vec![x],
        Expr::Read { base: left, path: right, .. } | Expr::Arith { left, right, .. } => vec![left, right],
        Expr::Call { name, args, .. } if is_cast(name) => args.first().into_iter().collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // decode refuses a source that doesn't give its tree, so only a predicate read for evaluating can have one to move.
    #[test]
    fn with_release_rejects_mismatched_source() {
        let text = NSPredicate::predicate_with_format("a == 1", &[], &ReleaseRequest::LatestStable)
            .unwrap()
            .encode()
            .replace(r#""format":"a == 1""#, r#""format":"a == 2""#);
        let p = NSPredicate::decode_structure(&text).unwrap();
        for release in ["27", "10.4.11"] {
            assert_eq!(p.with_release(&ReleaseRequest::Named(release.into())).unwrap_err().code, "compiled-source-mismatch");
        }
    }

    // Parentheses around an AND in an AND change nothing about the answer, but the tree keeps them. NSPredicate's doesn't, which is_equal follows.
    #[test]
    fn grouping_is_kept() {
        let object = Value::Dictionary([("a", 1), ("b", 2), ("c", 3)].map(|(k, v)| (k.to_string(), Value::Int(v))).into());
        let formats = ["a == 1 AND b == 2 AND c == 3", "(a == 1 AND b == 2) AND c == 3", "a == 1 AND (b == 2 AND c == 3)"];
        let compiled = formats.map(|f| NSPredicate::predicate_with_format(f, &[], &ReleaseRequest::LatestStable).unwrap());
        // the trees without their spans, which differ by the parentheses alone
        let [flat, left, right] = compiled.each_ref().map(|c| {
            let tree = format!("{:?}", c.tree);
            let mut parts = tree.split("span: Span {");
            let first = parts.next().unwrap().to_string();
            parts.fold(first, |tree, part| tree + part.split_once("}, ").unwrap().1)
        });
        assert_ne!(flat, left);
        assert_ne!(flat, right);
        assert_ne!(left, right);
        for c in &compiled {
            assert_eq!(c.evaluate_with_object(&object, &Variables::new()), Ok(true));
        }
    }
}
