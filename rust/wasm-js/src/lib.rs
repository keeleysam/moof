//! wasm-bindgen exports for the JS binding. Each takes and returns JSON text, as in spec/foundation/wire.md.
//!
//! wasm32-unknown-unknown has no system clock, so the JS wrapper always passes `now`.

use wasm_bindgen::prelude::*;

#[wasm_bindgen(js_name = parseJson)]
pub fn parse_predicate_json(request: &str) -> String {
    moof::foundation::parse_predicate_json(request)
}

#[wasm_bindgen(js_name = evaluateJson)]
pub fn evaluate_predicate_json(request: &str) -> String {
    moof::foundation::evaluate_predicate_json(request)
}

/// The raw layer of compiled predicates (spec/foundation/wire.md, "Calls on compiled predicates").
#[wasm_bindgen(js_name = callJson)]
pub fn call_json(op: &str, request: &str) -> String {
    moof::call_json(op, request)
}

#[wasm_bindgen(js_name = releasesJson)]
pub fn releases_json() -> String {
    moof::foundation::releases_json()
}
