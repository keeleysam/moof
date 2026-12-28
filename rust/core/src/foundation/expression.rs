//! An expression on its own, as NSExpression has it, and its value for an object.

use crate::foundation::apple_text::AppleText;
use crate::foundation::compiled::{choose, NSPredicate};
use crate::foundation::error::{PredicateCompileError, PredicateEvaluationError, Warning};
use crate::foundation::eval::{evaluate_expression, Bound, EvaluationInputs, Variables};
use crate::foundation::messages::render;
use crate::foundation::parser::{parse_with, Expr, Node, Pred, PredicateArgument};
use crate::foundation::release::{Release, ReleaseRequest};
use crate::foundation::set::Apart;
use crate::foundation::value::Value;
use crate::foundation::view;

/// CompiledExpression is an expression compiled for one macOS release, to get the value of any number of times as that release does. It doesn't change, so threads can share it.
#[derive(Clone, Debug)]
pub struct CompiledExpression {
    /// a comparison whose left side is the expression, which is what NSExpression parses too
    predicate: NSPredicate,
}

impl CompiledExpression {
    /**
    compile is expressionWithFormat:argumentArray: for the release a request names. That came with Mac OS X 10.6, so an earlier release has the warning extension-on-release.

    It fails as compiling a predicate does, and with not-an-expression where the format is a predicate, such as `a == 1`.
    */
    pub fn compile(format: &str, arguments: &[PredicateArgument], release: &ReleaseRequest) -> Result<CompiledExpression, PredicateCompileError> {
        let is_one = |p: &NSPredicate| matches!(&p.tree, Pred::Comparison(c) if c.qual != "NONE");
        let mut predicate = match NSPredicate::predicate_with_format(&format!("{format} == 1"), arguments, release) {
            Ok(p) if is_one(&p) => p,
            Ok(p) => return Err(not_an_expression(p.warnings)),
            Err(e) if e.position.is_some() => return Err(within(format, arguments, choose(release)?.1, e)),
            Err(e) => return Err(e),
        };
        let release = predicate.release;
        if release.version() < [10, 6, 0] {
            let args = vec![("name", "expressionWithFormat:".to_string()), ("since", "10.6".to_string()), ("release", release.name())];
            predicate.warnings.push(Warning::new("extension-on-release", args));
        }
        Ok(CompiledExpression { predicate })
    }

    /// from_view makes the expression a view describes, for the release a request names. It fails as NSPredicate::from_view does.
    pub fn from_view(view: &view::NSExpression, release: &ReleaseRequest) -> Result<CompiledExpression, PredicateCompileError> {
        NSPredicate::with_expression(view, release).map(|predicate| CompiledExpression { predicate })
    }

    /// view is the expression as Apple's NSExpression shows it.
    pub fn view(&self) -> view::NSExpression {
        self.predicate.view_of(self.expression())
    }

    // written is the text of the expression.
    pub(crate) fn written(&self) -> AppleText {
        let text = self.predicate.text_at(Node::Expr(self.expression()), true, usize::MAX);
        text.expect("a compiled expression has a text")
    }

    // text_differences is NSPredicate's for the expression.
    pub(crate) fn text_differences(&self) -> Vec<Warning> {
        self.predicate.text_differences_at(Node::Expr(self.expression()))
    }

    /// value is expressionValueWithObject:context:, where the context is the variables. Its error is where NSExpression would raise an exception, date-out-of-range where the value has a date outside of the years 0000 to 9999, or value-is-symbol where it is one of the symbols FIRST, LAST and SIZE or a list with one. inputs are what now() returns and the seed of random(), or None for the system's.
    pub fn value(&self, object: &Value, variables: &Variables, inputs: impl Into<EvaluationInputs>) -> Result<Value, PredicateEvaluationError> {
        self.value_and_warnings(object, Bound::of(variables), inputs.into()).0.map(|(_, value)| value)
    }

    // value_and_warnings is value with whether it is an NSNull, and with the warnings, which are the creation warnings and then those of getting the value.
    pub(crate) fn value_and_warnings(&self, object: &Value, variables: Bound, inputs: EvaluationInputs) -> (Result<(bool, Value), PredicateEvaluationError>, Vec<Warning>) {
        let p = &self.predicate;
        let (value, warnings) = evaluate_expression(p, self.expression(), object, variables, inputs);
        let value = value.and_then(|v| match v.1.symbol() {
            Some(s) => Err(PredicateEvaluationError::new("value-is-symbol", vec![("name", s.0.clone())])),
            None if v.1.has_text() => Ok((v.0, v.1.plain(Apart::of(p.release.version())))),
            None => Err(PredicateEvaluationError::new("date-out-of-range", Vec::new())),
        });
        (value, warnings)
    }

    /// release is the release the expression behaves as.
    pub fn release(&self) -> Release {
        self.predicate.release
    }

    /// warnings are the creation warnings.
    pub fn warnings(&self) -> &[Warning] {
        &self.predicate.warnings
    }

    fn expression(&self) -> &Expr {
        match &self.predicate.tree {
            Pred::Comparison(c) => &c.left,
            _ => unreachable!("both ways to make one give a comparison"),
        }
    }
}

fn not_an_expression(warnings: Vec<Warning>) -> PredicateCompileError {
    let code = "not-an-expression";
    PredicateCompileError {
        code,
        message: render(code, &[]),
        phase: "parse",
        position: None,
        args: Vec::new(),
        warnings,
    }
}

// within is an error of parsing the format with what compile adds after it, which the caller didn't write, as one of the format.
fn within(format: &str, arguments: &[PredicateArgument], release: Release, mut e: PredicateCompileError) -> PredicateCompileError {
    let end = format.chars().count();
    match parse_with(format, arguments, false, release) {
        Ok(_) => return not_an_expression(e.warnings),
        Err(alone) if (alone.code, Some(alone.position)) == (e.code, e.position) => e.args = alone.args,
        // past the format there is only its end
        Err(_) if e.position > Some(end) => {
            e.position = Some(end);
            if let Some((_, found)) = e.args.iter_mut().find(|(name, _)| *name == "found") {
                *found = "end of predicate".to_string();
            }
        }
        Err(_) => {}
    }
    e.message = render(e.code, &e.args);
    e
}
