//! call_json, which has the calls of every module.


use crate::foundation::json_api;

/**
call_json makes the call that op names, with its request as JSON (spec/foundation/wire.md). It never fails and always returns JSON.

This is the raw layer the language bindings build their own types on.
*/
pub fn call_json(op: &str, request: &str) -> String {
    match op {
        _ => json_api::call(op, request),
    }
}
