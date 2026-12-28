//! The templates of messages, and what fills them in. They are in message_table.rs, which is generated from spec/foundation/messages.yml.

use crate::foundation::gofmt;
use crate::foundation::message_table::MESSAGES;

// text returns the template of code. An unknown code is a bug in this library, so it panics.
fn text(code: &str) -> &'static str {
    MESSAGES
        .iter()
        .find(|m| m.0 == code)
        .map(|m| m.2)
        .unwrap_or_else(|| panic!("no message {code} in spec/foundation/messages.yml"))
}

// is_warning says whether spec/foundation/messages.yml gives code the level warning.
pub(crate) fn is_warning(code: &str) -> bool {
    MESSAGES.iter().any(|m| m.0 == code && m.1)
}

/*
render fills in the template of code: {name} is the value as is, {name:q} the value quoted as a Go string literal, {name:qr} its first character quoted as a Go rune literal. Any other brace is literal.

A placeholder without a value is a bug in this library, so it panics.
*/
pub fn render(code: &str, args: &[(&str, String)]) -> String {
    let text = text(code);
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '{' {
            if let Some((name, fmt, end)) = placeholder(&chars, i) {
                let v = args
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| v.as_str())
                    .unwrap_or_else(|| panic!("message {code}: no value for {{{name}}}"));
                match fmt {
                    "q" => out.push_str(&gofmt::quote(v)),
                    "qr" => match v.chars().next() {
                        Some(c) => out.push_str(&gofmt::quote_rune(c)),
                        None => out.push_str("''"),
                    },
                    _ => out.push_str(v),
                }
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

// placeholder reads {name}, {name:q} or {name:qr} at chars[i], returning the name, the format and the index after it.
fn placeholder(chars: &[char], i: usize) -> Option<(String, &'static str, usize)> {
    let mut j = i + 1;
    if j >= chars.len() || !chars[j].is_ascii_lowercase() {
        return None;
    }
    while j < chars.len() && (chars[j].is_ascii_lowercase() || chars[j] == '_') {
        j += 1;
    }
    let name: String = chars[i + 1..j].iter().collect();
    let rest: String = chars[j..chars.len().min(j + 4)].iter().collect();
    if rest.starts_with(":qr}") {
        Some((name, "qr", j + 4))
    } else if rest.starts_with(":q}") {
        Some((name, "q", j + 3))
    } else if rest.starts_with('}') {
        Some((name, "", j + 1))
    } else {
        None
    }
}

/// msg! renders a message: msg!("code", "name" => value, ...), each value written with Display.
macro_rules! msg {
    ($code:expr $(, $name:expr => $val:expr)* $(,)?) => {
        $crate::foundation::messages::render($code, &[$(($name, ($val).to_string())),*])
    };
}
pub(crate) use msg;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::{view, CompiledExpression, NSPredicate, PredicateArgument, ReleaseRequest, Value, Variables, Warning};
    use std::collections::BTreeSet;

    /*
    Every warning the library can give, each from what raises it. Warning::new refuses, in every test, a code that isn't one of the warning level, so what is left to show is that no code of that level is raised some other way.
    */
    #[test]
    fn the_warning_level_is_what_is_raised_as_a_warning() {
        let compile = |format: &str, release: &str| NSPredicate::predicate_with_format(format, &[], &ReleaseRequest::Named(release.into())).unwrap();
        let null = Variables::from([("a".to_string(), Value::Null)]);
        let substituted = compile("$a == 1", "10.4.11").predicate_with_substitution_variables(&null).unwrap();
        let mut raised: Vec<Warning> = [compile("a == 1", "99"), compile("a == 1", "10.4.5"), compile("size == 1", "27.3"), substituted]
            .iter()
            .flat_map(|p| p.warnings().to_vec())
            .collect();
        let built = |view: &str| NSPredicate::from_view(&view::decode(view, 5).unwrap(), &ReleaseRequest::Named("15.5".into())).unwrap();
        let empty = built(r#"{"nodes":[{"compound":{"compound_predicate_type":1,"subpredicates":[]}}],"root":0}"#);
        let several = built(r#"{"nodes":[{"constant":{"value":true}},{"constant":{"value":true}},{"compound":{"compound_predicate_type":0,"subpredicates":[0,1]}}],"root":2}"#);
        raised.extend(several.warnings().iter().cloned());
        raised.extend(empty.warnings().iter().cloned().chain(empty.canonical_format().warnings).chain(empty.predicate_format_warnings()));
        raised.extend(compile("CAST(now(), 'NSString') == ''", "10.5").evaluate_detailed(&Value::Null, &Variables::new(), None).warnings);
        raised.extend(CompiledExpression::compile("a", &[], &ReleaseRequest::Named("10.5".into())).unwrap().warnings().iter().cloned());
        raised.extend(compile("a == 100000000000000000000", "27.3").predicate_format_warnings());
        let two_keys = [PredicateArgument::Value(Value::Dictionary(
            [("a", 1), ("b", 2)].map(|(key, n)| (key.to_string(), Value::Int(n))).into(),
        ))];
        raised.extend(
            NSPredicate::predicate_with_format("a == %@", &two_keys, &ReleaseRequest::LatestStable)
                .unwrap()
                .predicate_format_warnings(),
        );
        let raised: BTreeSet<&str> = raised.iter().map(|w| w.code).collect();
        let listed: BTreeSet<&str> = MESSAGES.iter().filter(|m| m.1).map(|m| m.0).collect();
        assert_eq!(raised, listed);
    }
}
