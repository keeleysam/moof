//! Comparing versions as Installer does, against what it answered on a Mac (tools/record-installerjs-versions.py).

use serde_json::{json, Value as J};

use moof::{call_json, installerjs::compare_versions};

#[test]
fn versions_compare_as_installer_compares_them() {
    let answers: Vec<(String, String, i8)> = serde_json::from_str(include_str!("../../../spec/installerjs/versions.json")).unwrap();
    assert!(answers.len() > 1000);
    for (a, b, expected) in answers {
        assert_eq!(compare_versions(&a, &b) as i8, expected, "{a:?} and {b:?}");
        assert_eq!(compare_versions(&b, &a) as i8, -expected, "{b:?} and {a:?}");
        let response: J = serde_json::from_str(&call_json("installerjs_compare_versions", &json!({"a": a, "b": b}).to_string())).unwrap();
        assert_eq!(response, json!({"result": expected}));
    }
}
