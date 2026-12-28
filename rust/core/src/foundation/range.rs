//! What NSRegularExpression and the comparison of strings both need from Foundation.

use std::fmt;
use std::ops::Range;

/// NSNotFound is the location of a range that isn't there: Foundation's NSIntegerMax.
#[allow(non_upper_case_globals)]
pub const NSNotFound: usize = isize::MAX as usize;

/// NSRange is a part of a string: where it starts and how long it is, both in UTF-16 units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NSRange {
    pub location: usize,
    pub length: usize,
}

impl NSRange {
    /// NOT_FOUND is `{NSNotFound, 0}`, the range of a group that took no part in a match.
    pub const NOT_FOUND: NSRange = NSRange { location: NSNotFound, length: 0 };

    pub const fn new(location: usize, length: usize) -> NSRange {
        NSRange { location, length }
    }
}

/// AskedRange is a range that may not be in the string, or in any: its numbers can be negative, or too large for a usize of 32 bits as in WebAssembly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AskedRange {
    pub(crate) location: i128,
    pub(crate) length: i128,
}

impl From<NSRange> for AskedRange {
    fn from(range: NSRange) -> AskedRange {
        AskedRange {
            location: range.location as i128,
            length: range.length as i128,
        }
    }
}

impl AskedRange {
    // The units of a range, or all of them without one. One that isn't in a string of this length is an error.
    pub(crate) fn within(range: Option<AskedRange>, length: usize) -> Result<Range<usize>, FoundationError> {
        let Some(range) = range else { return Ok(0..length) };
        let units = || {
            let (from, count) = (usize::try_from(range.location).ok()?, usize::try_from(range.length).ok()?);
            from.checked_add(count).filter(|end| *end <= length).map(|end| from..end)
        };
        units().ok_or_else(|| range.outside(length))
    }

    #[cold]
    pub(crate) fn outside(self, length: usize) -> FoundationError {
        let values = [("location", self.location.to_string()), ("count", self.length.to_string()), ("length", length.to_string())];
        FoundationError::new("range-outside-string", values.into())
    }
}

// Refuses options with a bit that isn't one of Apple's, or that this library doesn't have.
pub(crate) fn known_bits(name: &str, given: u64, known: u64) -> Result<(), FoundationError> {
    match given & !known {
        0 => Ok(()),
        others => Err(FoundationError::new("options-unknown", vec![("name", name.to_string()), ("bits", others.to_string())])),
    }
}

/// FoundationError is why NSRegularExpression or a comparison of strings has no answer: code is its code in spec/foundation/messages.yml, message the rendered text and values the ones of its placeholders. For `regex-invalid` the value of `error` is ICU's name of what is wrong with the pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FoundationError {
    pub code: &'static str,
    pub message: String,
    pub values: Vec<(&'static str, String)>,
}

impl FoundationError {
    #[cold]
    pub(crate) fn new(code: &'static str, values: Vec<(&'static str, String)>) -> FoundationError {
        let message = crate::foundation::messages::render(code, &values);
        FoundationError { code, message, values }
    }
}

impl fmt::Display for FoundationError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FoundationError {}
