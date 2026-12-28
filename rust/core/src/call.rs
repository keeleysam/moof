//! call_json, which has the calls of every module.

use serde::Deserialize;

use crate::foundation::json_api::{self, answered};
use crate::installerjs;

/**
call_json makes the call that op names, with its request as JSON (spec/foundation/wire.md). It never fails and always returns JSON.

This is the raw layer the language bindings build their own types on.
*/
pub fn call_json(op: &str, request: &str) -> String {
    match op {
        "installerjs_compare_versions" => answered(op, || compare_versions(request)),
        _ => json_api::call(op, request),
    }
}

fn compare_versions(request: &str) -> Result<String, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Versions {
        a: String,
        b: String,
    }
    let Versions { a, b } = serde_json::from_str(request).map_err(|e| e.to_string())?;
    Ok(format!(r#"{{"result":{}}}"#, installerjs::compare_versions(&a, &b) as i8))
}
