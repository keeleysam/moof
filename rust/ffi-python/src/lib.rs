//! UniFFI exports for the Python binding. Each takes and returns JSON text, as in spec/foundation/wire.md.
//!
//! The release profile keeps panic = "unwind", so UniFFI can turn a panic into a Python exception.

// Plain C functions for the calls the Python package makes most: an empty call through UniFFI's generated Python costs several microseconds, which is more than a short evaluation. Naming the crate is what puts them in this library.
extern crate moof_c as _;

uniffi::setup_scaffolding!("moof");

#[uniffi::export]
pub fn parse_json(request: String) -> String {
    moof::foundation::parse_predicate_json(&request)
}

#[uniffi::export]
pub fn evaluate_json(request: String) -> String {
    moof::foundation::evaluate_predicate_json(&request)
}

/// The raw layer of compiled predicates (spec/foundation/wire.md, "Calls on compiled predicates").
#[uniffi::export]
pub fn call_json(op: String, request: String) -> String {
    moof::call_json(&op, &request)
}

#[uniffi::export]
pub fn releases_json() -> String {
    moof::foundation::releases_json()
}
