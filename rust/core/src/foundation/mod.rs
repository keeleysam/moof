/*!
Classes of Apple's Foundation: NSPredicate and NSExpression, NSRegularExpression, and the comparison of strings that NSString has.

[`NSPredicate`] parses, evaluates and serializes predicates. [`NSRegularExpression`] searches in strings, and [`compare`] is compare:options:.
*/

mod apple_text;
mod behavior;
mod cache;
mod canonical;
mod compiled;
mod date;
mod decimal;
mod description;
mod encoding;
mod error;
mod eval;
mod expression;
mod folding;
mod gofmt;
mod host;
pub(crate) mod json_api;
mod kept;
mod lexer;
mod message_table;
mod messages;
mod observe;
// Some of the parse tree (walk, Node, every span, truncated) is for tools that read the tree, not for evaluation.
#[allow(dead_code)]
mod parser;
mod plain;
mod properties;
mod range;
mod regular_expression;
mod release;
mod release_table;
mod set;
#[cfg(any(test, target_arch = "wasm32"))]
mod sha256;
mod string_comparison;
mod strings_json;
mod value;
pub mod view;

/*
ast is the parse tree, for tools built on this library that read it, such as a linter or a renderer. It isn't a stable interface: it changes as the parser does.

It has the tree's nodes (with their spans in the format string, in Unicode scalar values from 0), key_path, which reads a key path from a value the way the evaluator does (KVC's valueForKeyPath:, with collection operators), and is_reserved, which tells NSPredicate's reserved words.
*/
#[doc(hidden)]
pub mod ast {
    pub use crate::foundation::eval::key_path;
    pub use crate::foundation::lexer::is_reserved;
    pub use crate::foundation::parser::{Comparison, Expr, IndexKey, Pred, Span, Subquery};
}

pub use apple_text::AppleText;
pub use canonical::CanonicalFormat;
pub use compiled::{NSPredicate, PredicateSource, RULES_VERSION};
pub use date::Date;
pub use error::{PredicateCompileError, PredicateEvaluationError, PredicateParseError, ReleaseError, Warning, WireError};
pub use eval::{EvaluationInputs, PredicateOptions, PredicateResult, Variables};
pub use expression::CompiledExpression;
pub use host::PredicateHost;
pub use json_api::{evaluate_predicate_json, parse_predicate_json, releases_json};
pub use observe::{PredicateNode, PredicateObserver, SubqueryNode};
pub use parser::{parse_predicate, parse_predicate_with_arguments, PredicateArgument, PredicateParseResult, MAX_PREDICATE_NESTING};
pub use range::{FoundationError, NSNotFound, NSRange};
pub use regular_expression::{Matches, NSMatchingOptions, NSRegularExpression, NSRegularExpressionOptions, NSTextCheckingResult};
pub use release::{releases, resolve_release, Channel, Release, ReleaseRequest};
pub use set::Set;
pub use string_comparison::{compare, NSComparisonResult, NSStringCompareOptions};
pub use value::Value;
