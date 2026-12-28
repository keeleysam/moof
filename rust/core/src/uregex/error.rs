use core::fmt;

macro_rules! kinds {
    ($($(#[$doc:meta])* $name:ident = $icu:literal,)*) => {
        /// Why a pattern was refused, or a match given up. The names are ICU's.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        #[allow(missing_docs)]
        pub enum ErrorKind {
            $($(#[$doc])* $name,)*
        }

        impl ErrorKind {
            /// The name of ICU's error code, `U_REGEX_RULE_SYNTAX` for example.
            pub fn icu_name(self) -> &'static str {
                match self {
                    $(ErrorKind::$name => $icu,)*
                }
            }
        }
    };
}

kinds! {
    InternalError = "U_REGEX_INTERNAL_ERROR",
    RuleSyntax = "U_REGEX_RULE_SYNTAX",
    BadEscapeSequence = "U_REGEX_BAD_ESCAPE_SEQUENCE",
    PropertySyntax = "U_REGEX_PROPERTY_SYNTAX",
    /// `(?{...})` or `(?(...)...)`.
    Unimplemented = "U_REGEX_UNIMPLEMENTED",
    MismatchedParen = "U_REGEX_MISMATCHED_PAREN",
    NumberTooBig = "U_REGEX_NUMBER_TOO_BIG",
    BadInterval = "U_REGEX_BAD_INTERVAL",
    MaxLessThanMin = "U_REGEX_MAX_LT_MIN",
    InvalidBackReference = "U_REGEX_INVALID_BACK_REF",
    InvalidFlag = "U_REGEX_INVALID_FLAG",
    /// A lookbehind that could match text of any length.
    LookBehindLimit = "U_REGEX_LOOK_BEHIND_LIMIT",
    MissingCloseBracket = "U_REGEX_MISSING_CLOSE_BRACKET",
    /// A set that ICU 36 or older doesn't read.
    MalformedSet = "U_MALFORMED_SET",
    /// A set without a character, for ICU 36 or older.
    EmptySet = "U_REGEX_SET_CONTAINS_STRING",
    InvalidRange = "U_REGEX_INVALID_RANGE",
    PatternTooBig = "U_REGEX_PATTERN_TOO_BIG",
    InvalidCaptureGroupName = "U_REGEX_INVALID_CAPTURE_GROUP_NAME",
    /// `\p{IsX}` with a name that doesn't exist.
    IllegalArgument = "U_ILLEGAL_ARGUMENT_ERROR",
    /// `\N{...}`: there is no table of character names here.
    Unsupported = "U_UNSUPPORTED_ERROR",
    /// A match needed more memory than [`Limits::stack`](super::Limits::stack).
    StackOverflow = "U_REGEX_STACK_OVERFLOW",
    /// A match took more steps than [`Limits::steps`](super::Limits::steps).
    TimeOut = "U_REGEX_TIME_OUT",
    /// The text is longer than 2,147,483,646 UTF-16 units.
    TextTooLong = "U_INDEX_OUTOFBOUNDS_ERROR",
}

/// A pattern that was refused, or a match that was given up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Error {
    /// What was wrong.
    pub kind: ErrorKind,
    /// How many characters of the pattern had been read. 0 for an error while matching.
    pub position: usize,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::StackOverflow | ErrorKind::TimeOut | ErrorKind::TextTooLong => f.write_str(self.kind.icu_name()),
            _ => write!(f, "{} after {} characters of the pattern", self.kind.icu_name(), self.position),
        }
    }
}

impl core::error::Error for Error {}
