/*!
The regular expression engine of ICU, ported to Rust. Parts of it are ICU's and Unicode's, see LICENSE-ICU and LICENSE-UNICODE.

This module uses nothing of the rest of this crate, and the paths in it are relative. The crate in rust/uregex is built from the same files, and has the documentation and the tests.
*/

#![forbid(unsafe_code)]

#[rustfmt::skip]
mod apple;
mod error;
mod old_set;
mod parse;
mod program;
mod property;
mod regex;
mod run;
mod segment;
mod set;
mod states;
#[rustfmt::skip]
#[allow(clippy::all)]
mod tables;

/// The version of ICU that [`Regex::new`] reads patterns as.
pub const ICU_VERSION: u32 = 78;

pub use error::{Error, ErrorKind};
pub use property::{age, fold, grapheme_break, indic_conjunct_break, is_extended_pictographic, property, property_ignoring_case, word_break};
pub use regex::{Flags, Limits, Match, Matches, Paused, Regex, Region};
pub use set::Set;
pub use tables::{GraphemeBreak, IndicConjunctBreak, WordBreak};
