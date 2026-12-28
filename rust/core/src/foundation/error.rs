//! The errors of parsing a predicate and of reading a value's JSON.

use std::fmt;

/// written is the values of a message's placeholders as text. It is one function for all of them, and not a part of the macros, since that takes far less room: there are more than 130 errors.
#[inline(never)]
pub(crate) fn written(args: &[(&'static str, &dyn fmt::Display)]) -> Vec<(&'static str, String)> {
    args.iter().map(|(name, value)| (*name, value.to_string())).collect()
}

/// PredicateParseError reports where a predicate stops making sense: code is its code in spec/foundation/messages.yml, position an offset in Unicode scalar values from 0, message the rendered text and args the values of its placeholders, so a host can render the code with its own catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PredicateParseError {
    pub code: &'static str,
    pub position: usize,
    pub message: String,
    pub args: Vec<(&'static str, String)>,
}

impl PredicateParseError {
    #[cold]
    pub(crate) fn new(position: usize, code: &'static str, args: Vec<(&'static str, String)>) -> PredicateParseError {
        let message = crate::foundation::messages::render(code, &args);
        PredicateParseError { code, position, message, args }
    }
}

impl fmt::Display for PredicateParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "at character {}: {}", self.position + 1, self.message)
    }
}

impl std::error::Error for PredicateParseError {}

/// syntax_err! makes a PredicateParseError: syntax_err!(position, "code", "name" => value, ...), each value written with Display.
macro_rules! syntax_err {
    ($pos:expr, $code:expr $(, $name:expr => $val:expr)* $(,)?) => {
        $crate::foundation::error::PredicateParseError::new($pos, $code, $crate::foundation::error::written(&[$(($name, &$val)),*]))
    };
}
pub(crate) use syntax_err;

/// WireError is a value whose JSON doesn't follow spec/foundation/wire.md.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireError {
    pub message: String,
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for WireError {}

/// PredicateEvaluationError is what NSPredicate would raise as an exception while evaluating: code is its code in spec/foundation/messages.yml, message the rendered text and args the values of its placeholders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PredicateEvaluationError {
    pub code: &'static str,
    pub message: String,
    pub args: Vec<(&'static str, String)>,
}

impl PredicateEvaluationError {
    #[cold]
    pub(crate) fn new(code: &'static str, args: Vec<(&'static str, String)>) -> PredicateEvaluationError {
        let message = crate::foundation::messages::render(code, &args);
        PredicateEvaluationError { code, message, args }
    }
}

impl fmt::Display for PredicateEvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PredicateEvaluationError {}

/// Warning is something worth knowing about an evaluation that doesn't stop it, with its code in spec/foundation/messages.yml, its rendered message and the values of its placeholders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub code: &'static str,
    pub message: String,
    pub args: Vec<(&'static str, String)>,
}

impl Warning {
    pub(crate) fn new(code: &'static str, args: Vec<(&'static str, String)>) -> Warning {
        debug_assert!(
            crate::foundation::messages::is_warning(code),
            "{code} is raised as a warning, and spec/foundation/messages.yml doesn't give it that level"
        );
        let message = crate::foundation::messages::render(code, &args);
        Warning { code, message, args }
    }
}

/// ReleaseError is a release request that names no release this library can behave as, with its code in spec/foundation/messages.yml, its rendered message and the values of its placeholders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseError {
    pub code: &'static str,
    pub message: String,
    pub args: Vec<(&'static str, String)>,
}

impl ReleaseError {
    pub(crate) fn new(code: &'static str, args: Vec<(&'static str, String)>) -> ReleaseError {
        let message = crate::foundation::messages::render(code, &args);
        ReleaseError { code, message, args }
    }
}

impl fmt::Display for ReleaseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ReleaseError {}

/// PredicateCompileError is why a predicate can't be compiled for a release: code is its code in spec/foundation/messages.yml and message the rendered text, with args the values in it, as in the other errors. phase is what failed: request (what was asked for can't be read), release (it names no release this library can behave as) or parse (the format doesn't parse, or the release doesn't parse it). position is an offset in Unicode scalar values from 0, where one place in the format is to blame. warnings are those met before it failed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PredicateCompileError {
    pub code: &'static str,
    pub message: String,
    pub phase: &'static str,
    pub position: Option<usize>,
    pub args: Vec<(&'static str, String)>,
    pub warnings: Vec<Warning>,
}

impl fmt::Display for PredicateCompileError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.position {
            Some(p) => write!(f, "at character {}: {}", p + 1, self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for PredicateCompileError {}
