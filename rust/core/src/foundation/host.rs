//! The host hook: how a caller takes over reading key paths and running functions.

use crate::foundation::error::PredicateEvaluationError;
use crate::foundation::value::Value;
use std::ops::Range;

/// PredicateHost lets a caller answer key paths and functions itself. Each method returns None to leave the read or the call to this library.
pub trait PredicateHost {
    /// key_path reads path (keys joined with ".", such as a.b or @count) from object, which is the evaluated object, a SUBQUERY's item or the value of the expression before the path.
    fn key_path(&self, object: &Value, path: &str) -> Option<Result<Value, PredicateEvaluationError>> {
        let _ = (object, path);
        None
    }

    /// key_path_at is key_path, told also where the expression that reads the path is in the format string (in Unicode scalar values from 0), so a host can answer the same path differently in different places. Unless it is implemented, it calls key_path.
    fn key_path_at(&self, object: &Value, path: &str, span: Range<usize>) -> Option<Result<Value, PredicateEvaluationError>> {
        let _ = span;
        self.key_path(object, path)
    }

    /// function runs an NSExpression function, such as now, sum: or FUNCTION (whose arguments are the target, the selector and what the method takes), with its evaluated arguments. Without an answer to a FUNCTION for valueForKeyPath:, or for valueForKey: with a key that has no dot, key_path is asked.
    fn function(&self, name: &str, args: &[Value]) -> Option<Result<Value, PredicateEvaluationError>> {
        let _ = (name, args);
        None
    }
}
