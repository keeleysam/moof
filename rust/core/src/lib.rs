/*!
Some of Apple's frameworks and tools, with the behavior they have on a Mac. Each has a module of its own.

[`foundation`] has NSPredicate and NSExpression, NSRegularExpression and the comparison of strings of Foundation.

[`call_json`] makes its calls with JSON, which is what the other languages build on.
*/

// for uregex, which doesn't need std
extern crate alloc;

mod call;
pub mod foundation;
// Not all of the engine is used here. The crate rust/uregex has the same files, and warns about code that nothing uses.
#[allow(dead_code, unused_imports)]
mod uregex;

pub use call::call_json;

// runs the examples of the README
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
