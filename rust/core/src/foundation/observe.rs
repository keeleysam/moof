//! The observer: what an evaluation reports about each node of the tree it walks.

use crate::foundation::error::PredicateEvaluationError;
use crate::foundation::parser::{Pred, Subquery};
use crate::foundation::value::Value;
use std::ops::Range;

/// PredicateNode is a node of the parse tree that is true or false: a comparison, AND, OR, NOT, TRUEPREDICATE or FALSEPREDICATE.
#[derive(Clone, Copy, Debug)]
pub struct PredicateNode<'t>(pub(crate) &'t Pred);

/// SubqueryNode is a SUBQUERY expression of the parse tree.
#[derive(Clone, Copy, Debug)]
pub struct SubqueryNode<'t>(pub(crate) &'t Subquery);

impl PredicateNode<'_> {
    /// span is where the node is in the format string, in Unicode scalar values from 0.
    pub fn span(&self) -> Range<usize> {
        let s = self.0.span();
        s.start..s.end
    }
}

impl SubqueryNode<'_> {
    /// span is where the SUBQUERY is in the format string, in Unicode scalar values from 0.
    pub fn span(&self) -> Range<usize> {
        self.0.span.start..self.0.span.end
    }
}

/*
PredicateObserver receives each step of an evaluation, in order. Every method does nothing unless it is implemented.

Each predicate node is entered, then left with its result. Between the two come its children (the clauses of AND, OR and NOT) and, for a comparison, the SUBQUERYs in its expressions: subquery when one starts filtering its collection (also when the collection is nil, so it has no items), then for each item subquery_item followed by the evaluation of the SUBQUERY's predicate on it. A SUBQUERY whose collection is neither nil nor a collection fails before it starts, so it isn't reported. The predicate of a TERNARY in an expression is entered and left there too, like the predicate of a SUBQUERY but without a call that says so.

Every clause is evaluated, even after an AND or OR has its answer, so an observer sees them all; the evaluation's outcome is still the first error NSPredicate would raise, honoring that short circuit.
*/
pub trait PredicateObserver<'t> {
    fn enter(&mut self, node: PredicateNode<'t>) {
        let _ = node;
    }

    /// leave gives the node's result, its own error (a comparison's, never a clause's), and for a comparison whose sides were both evaluated the left and right values.
    fn leave(&mut self, node: PredicateNode<'t>, result: bool, error: Option<&PredicateEvaluationError>, values: Option<(&Value, &Value)>) {
        let _ = (node, result, error, values);
    }

    fn subquery(&mut self, node: SubqueryNode<'t>) {
        let _ = node;
    }

    /// subquery_item is the next item of the SUBQUERY. Its predicate is evaluated on it, unless that ends with value-too-large first.
    fn subquery_item(&mut self, node: SubqueryNode<'t>, item: &Value) {
        let _ = (node, item);
    }
}

/// NoObserver is the observer of an evaluation nobody watches.
pub(crate) struct NoObserver;

impl PredicateObserver<'_> for NoObserver {}
