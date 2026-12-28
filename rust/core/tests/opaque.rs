//! Objects that only the caller can read, which a request has as a name and a number, and the NSNull that the value of an expression is. The answers are those of NSPredicate on macOS 27.3 for objects of classes that have an isEqual: of their own.

use moof::call_json;
use moof::foundation::{evaluate_predicate_json, Value};

use serde_json::{json, Value as J};

fn opaque(name: &str, id: i64) -> J {
    json!({"opaque": {"name": name, "id": id}})
}

fn url(id: i64, text: &str) -> J {
    json!({"opaque": {"name": "URL", "id": id, "keys": {"dictionary": {"absoluteString": text, "port": null}}}})
}

fn uuid(id: i64, order: &str) -> J {
    json!({"opaque": {"name": "UUID", "id": id, "order": order}})
}

// x and eq are equal and not the same object, and other is another one.
fn object() -> J {
    let (x, other) = (opaque("Thing", 1), opaque("Thing", 2));
    let eq = json!({"opaque": {"name": "Thing", "id": 1, "instance": 7}});
    json!({"dictionary": {
        "x": x, "eq": eq, "other": other, "nul": null, "s": "text", "i": 1, "d": {"date": "2001-01-01T00:00:00Z"},
        "l": [x, other], "lx": [x, x], "le": [eq], "lo": [other], "ln": [null, x], "mix": [1, x], "ll": [[x]],
        "dict": {"dictionary": {"k": x}}, "de": {"dictionary": {"k": eq}}, "ld": [{"dictionary": {"k": x}}, {"dictionary": {"k": other}}],
        "u": url(3, "https://a.b/c"), "us": [url(3, "https://a.b/c"), url(4, "https://a.b/d")],
        "a": uuid(5, "11"), "b": uuid(6, "22"), "ab": [{"dictionary": {"k": uuid(6, "22")}}, {"dictionary": {"k": uuid(5, "11")}}],
    }})
}

fn answer(format: &str) -> J {
    let variables = json!({"v": opaque("Thing", 1), "vl": [opaque("Thing", 2), opaque("Thing", 1)]});
    serde_json::from_str(&evaluate_predicate_json(&json!({"format": format, "object": object(), "variables": variables}).to_string())).unwrap()
}

#[test]
fn it_is_equal_to_itself_alone() {
    for (format, expected) in [
        ("x == nil", false),
        ("x != nil", true),
        ("nil == x", false),
        ("x == nul", false),
        ("x == x", true),
        ("x == eq", true),
        ("x != eq", false),
        ("x == other", false),
        ("x != other", true),
        ("x == s", false),
        ("s != x", true),
        ("i == x", false),
        ("d == x", false),
        ("l == x", false),
        ("x == dict", false),
        ("x ==[cd] eq", true),
        ("s ==[c] x", false),
        ("$v == x", true),
        ("$v == $v", true),
        // in lists and dictionaries
        ("x IN l", true),
        ("eq IN l", true),
        ("other IN lx", false),
        ("x IN {eq, 1}", true),
        ("x IN dict", true),
        ("x IN mix", true),
        ("1 IN l", false),
        ("nil IN l", false),
        ("x IN nil", false),
        ("nil IN x", false),
        ("l CONTAINS eq", true),
        ("lo CONTAINS x", false),
        ("de CONTAINS x", true),
        ("lx[0] == eq", true),
        ("le == {x}", true),
        ("lo == le", false),
        ("dict == de", true),
        ("le IN ll", true),
        ("x IN $vl", true),
        // over their items
        ("ANY l == eq", true),
        ("ANY lo == x", false),
        ("ALL lx == eq", true),
        ("NONE lo == x", true),
        ("ALL l != nil", true),
        ("ANY ln == nil", false),
        ("ANY l IN {eq}", true),
        ("l.@count == 2 AND l[SIZE] == 2 AND dict.@count == 1", true),
        ("l[FIRST] == eq AND l[LAST] == other AND dict['k'] == x", true),
        ("ld.k == l", true),
        ("SUBQUERY(l, $q, $q == eq).@count == 1", true),
        ("SUBQUERY(ld, $q, $q.k == $v).@count == 1", true),
        // where an operator doesn't look at it
        ("x <= nil", false),
        ("nil < x", false),
        ("nil BETWEEN {x, x}", false),
        ("x BETWEEN nil", false),
        ("x LIKE ''", false),
        ("x MATCHES nil", false),
        ("nil BEGINSWITH x", false),
        ("x CONTAINS nil", false),
        ("CAST(x, nil) == eq", true),
        ("noindex:(x) == eq", true),
        ("median:(le) == x", true),
        ("count:(l) == 2", true),
    ] {
        assert_eq!(answer(format)["result"], expected, "{format}: {}", answer(format));
    }
}

#[test]
fn nothing_else_reads_it() {
    let message = |using: &str, value: &str| format!("can't use {using} with {value}, which has a value of type Thing that this library can't read");
    for (format, using, value) in [
        ("x < eq", "<", "x"),
        ("5 >= x", ">=", "x"),
        ("s < x", "<", "x"),
        ("x BETWEEN {1, 2}", "BETWEEN", "x"),
        ("i BETWEEN {0, x}", "BETWEEN", "x"),
        ("i BETWEEN x", "BETWEEN", "x"),
        ("x BETWEEN {nil, 1}", "BETWEEN", "x"),
        ("i BETWEEN l", "BETWEEN", "l"),
        ("x LIKE '*'", "LIKE", "x"),
        ("s MATCHES x", "MATCHES", "x"),
        ("x BEGINSWITH ''", "BEGINSWITH", "x"),
        ("s ENDSWITH x", "ENDSWITH", "x"),
        ("x CONTAINS s", "CONTAINS", "x"),
        ("s CONTAINS x", "CONTAINS", "x"),
        ("x IN s", "IN", "x"),
        ("i IN $v", "IN", "$v"),
        ("l IN x", "IN", "x"),
        ("ANY x == 1", "ANY", "x"),
        ("NONE x == 1", "NONE", "x"),
        ("ANY l < 5", "<", "l"),
        ("ANY l.name == 1", "the key \"name\"", "l"),
        ("x.name == nil", "the key \"name\"", "x"),
        ("dict.k.name.first == nil", "the key \"name\"", "dict.k"),
        ("ld.k.name == 1", "the key \"name\"", "ld.k"),
        ("$v.name == nil", "the key \"name\"", "$v"),
        ("x.description == 'x'", "the key \"description\"", "x"),
        ("x.@count == 1", "@count", "x"),
        ("x.@max.name == 1", "@max", "x"),
        ("ld.@max.k == x", "@max", "ld"),
        ("ld.@sum.k == 1", "@sum", "ld"),
        ("x[0] == 1", "[0]", "x"),
        ("x['a'] == 1", "[\"a\"]", "x"),
        ("x[SIZE] == 1", "[SIZE]", "x"),
        ("l[1].name == 1", "the key \"name\"", "l[1]"),
        ("l[x] == 1", "[x]", "l"),
        ("SUBQUERY(x, $q, $q == 1).@count == 1", "SUBQUERY", "x"),
        ("SUBQUERY(l, $q, $q.name == 1).@count == 1", "the key \"name\"", "$q"),
        ("x + 1 == 2", "+", "x"),
        ("2 ** x == 2", "**", "x"),
        ("-x == 2", "-", "x"),
        ("sum:(l) == 1", "sum:", "l"),
        ("median:(l) == x", "median:", "l"),
        ("min:(le) == x", "min:", "le"),
        ("count:(x) == 1", "count:", "x"),
        ("abs:(x) == 1", "abs:", "x"),
        ("uppercase:(x) == 1", "uppercase:", "x"),
        ("bitwiseAnd:with:(1, x) == 1", "bitwiseAnd:with:", "x"),
        ("CAST(x, 'NSNumber') == 1", "CAST", "x"),
        ("CAST(x, 'NSString') == 'x'", "CAST", "x"),
    ] {
        let error = &answer(format)["error"];
        assert_eq!(error["code"], "value-not-readable", "{format}: {error}");
        assert_eq!(error["message"], message(using, value), "{format}");
    }
}

// The sender gives what it knows of an object: the values of its keys, and where it is among those of its type.
#[test]
fn what_the_sender_knows_is_read() {
    for (format, expected) in [
        ("u.absoluteString == 'https://a.b/c' AND u.port == nil", true),
        ("us.absoluteString == {'https://a.b/c', 'https://a.b/d'}", true),
        ("ANY us.absoluteString ENDSWITH 'd'", true),
        ("us.@max.absoluteString ENDSWITH 'd'", true),
        ("SUBQUERY(us, $q, $q.absoluteString.length > 3).@count == 2", true),
        ("a < b AND b > a AND a <= a AND NOT b < a", true),
        ("a BETWEEN {b, a}", true),
        ("ab.@max.k == b AND ab.@min.k == a", true),
        ("ab.@max.k == a", false),
        ("a == b", false),
    ] {
        assert_eq!(answer(format)["result"], expected, "{format}: {}", answer(format));
    }
    for format in ["u.host == nil", "u < u", "a < x", "a < 5", "a < s"] {
        assert_eq!(answer(format)["error"]["code"], "value-not-readable", "{format}");
    }
}

#[test]
fn a_description_is_what_a_cast_to_text_gives() {
    let object = json!({"opaque": {"name": "URL", "id": 1, "keys": {"dictionary": {"description": "https://a.b"}}}});
    let answer = evaluate_predicate_json(&json!({"format": "CAST(SELF, 'NSString') == 'https://a.b'", "object": object}).to_string());
    assert!(answer.starts_with(r#"{"result":true"#), "{answer}");
}

// It is nothing that a predicate can keep, so it isn't in an argument, a view, an encoding or a value that is filled in.
#[test]
fn it_is_in_objects_and_variables_only() {
    let thing = opaque("Thing", 1);
    let call = |op: &str, request: J| serde_json::from_str::<J>(&call_json(op, &request.to_string())).unwrap();
    let view = json!({"nodes": [{"constant_value": {"constant_value": thing}}], "root": 0});
    let compiled = call("compile", json!({"format": "a == $v"}))["compiled"].as_str().unwrap().to_string();
    for (what, answer) in [
        ("an argument", call("compile", json!({"format": "a == %@", "arguments": [{"value": thing}]}))),
        (
            "an argument of evaluate_predicate_json",
            serde_json::from_str(&evaluate_predicate_json(&json!({"format": "a == %@", "arguments": [{"value": [thing]}]}).to_string())).unwrap(),
        ),
        ("a view", call("expression_value", json!({"view": view}))),
        (
            "a value filled in",
            call("with_substitution_variables", json!({"compiled": compiled, "variables": {"v": {"dictionary": {"k": thing}}}})),
        ),
        (
            "an encoding",
            call("decode", json!({"compiled": compiled.replace(r#"{"variable":"v"}"#, &format!(r#"{{"literal":{thing}}}"#))})),
        ),
    ] {
        let message = answer["error"]["message"].as_str().unwrap_or_else(|| panic!("{what}: {answer}"));
        assert!(message.contains("an opaque value outside of an object and variables"), "{what}: {message}");
    }
    assert!(Value::from_wire(&thing).is_err());
}

#[test]
fn what_isnt_one_is_refused() {
    for bad in [
        json!({"opaque": "URL"}),
        json!({"opaque": {}}),
        json!({"opaque": {"name": "URL"}}),
        json!({"opaque": {"id": 1}}),
        json!({"opaque": {"name": 1, "id": 1}}),
        json!({"opaque": {"name": "URL", "id": 1.5}}),
        json!({"opaque": {"name": "URL", "id": 1, "instance": "1"}}),
        json!({"opaque": {"name": "URL", "id": 1, "order": 1}}),
        json!({"opaque": {"name": "URL", "id": 1, "keys": []}}),
        json!({"opaque": {"name": "URL", "id": 1, "keys": {"a": 1}}}),
        json!({"opaque": {"name": "URL", "id": 1, "keys": {"dictionary": {"a": 1.5}}}}),
        json!({"opaque": {"name": "URL", "id": 1, "other": 1}}),
    ] {
        let answer: J = serde_json::from_str(&evaluate_predicate_json(&json!({"format": "TRUEPREDICATE", "object": bad}).to_string())).unwrap();
        assert_eq!(answer["error"]["code"], "request-invalid", "{bad}");
    }
}

// One predicate over many objects, with the variables read once for all of them. The numbers are the caller's, so they hold across the objects of a batch.
#[test]
fn numbers_hold_across_a_batch() {
    let made: J = serde_json::from_str(&call_json("compile", &json!({"format": "SELF == $v OR k IN $l"}).to_string())).unwrap();
    let objects = json!([opaque("A", 1), opaque("A", 2), {"dictionary": {"k": opaque("B", 3)}}, {"dictionary": {"k": 1}}]);
    let request = json!({"compiled": made["compiled"], "objects": objects, "variables": {"v": opaque("A", 1), "l": [opaque("B", 3)]}}).to_string();
    let results = || {
        let answer: J = serde_json::from_str(&call_json("evaluate_many", &request)).unwrap();
        answer["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["result"].as_bool().or(r["error"]["message"].as_str().map(|_| false)))
            .collect::<Vec<_>>()
    };
    let expected = vec![Some(true), Some(false), Some(true), Some(false)];
    std::thread::scope(|s| (0..4).for_each(|_| _ = s.spawn(|| (0..50).for_each(|_| assert_eq!(results(), expected)))));
}

fn value(format: &str) -> J {
    let made: J = serde_json::from_str(&call_json("expression", &json!({"format": format}).to_string())).unwrap();
    let request = json!({"view": made["view"], "object": object(), "variables": {"v": opaque("Thing", 1), "z": null}});
    serde_json::from_str(&call_json("expression_value", &request.to_string())).unwrap()
}

// An object comes back as the one that it was, even where another one is equal to it.
#[test]
fn a_value_has_the_object_that_was_given() {
    let (x, other) = (opaque("Thing", 1), opaque("Thing", 2));
    let eq = json!({"opaque": {"name": "Thing", "id": 1, "instance": 7}});
    for (format, expected) in [
        ("x", &x),
        ("eq", &eq),
        ("$v", &x),
        ("noindex:(eq)", &eq),
        ("le[0]", &eq),
        ("{eq, 1}", &json!([eq, 1])),
        ("SUBQUERY(l, $q, $q != eq)", &json!([other])),
        ("de", &json!({"dictionary": {"k": eq}})),
        // without what the sender said of it
        ("u", &opaque("URL", 3)),
    ] {
        assert_eq!(&value(format)["value"], expected, "{format}");
    }
    let error = &value("noindex:(x.name)")["error"];
    assert_eq!(error["message"], "can't use the key \"name\" with x, which has a value of type Thing that this library can't read");
}

#[test]
fn an_nsnull_is_told_from_a_nil() {
    for format in [
        "nul",
        "nul.name",
        "ln[0]",
        "ln[FIRST]",
        "{nil}[0]",
        "noindex:(nul)",
        "CAST(nul, nil)",
        "nul.@count",
        "nul.@max.k",
        "median:({nil})",
    ] {
        let answer = value(format);
        assert_eq!((&answer["value"], &answer["null"]), (&J::Null, &json!("NSNull")), "{format}: {answer}");
    }
    for format in [
        "missing",
        "missing.name",
        "nil",
        "$z",
        "$z.name",
        "noindex:($z)",
        "noindex:(missing)",
        "dict['zz']",
        "missing.@count",
        "ld.@max.zz",
        "u.port",
        "x",
        "i",
    ] {
        let answer = value(format);
        assert!(answer["error"].is_null() && answer.get("null").is_none(), "{format}: {answer}");
    }
}

fn call(op: &str, request: &J) -> J {
    serde_json::from_str(&call_json(op, &request.to_string())).unwrap()
}

#[test]
fn variables_are_kept_until_they_are_forgotten() {
    let ids: Vec<J> = (1..=3).map(|id| uuid(id, "a")).collect();
    let kept = call("keep_variables", &json!({"variables": {"ids": ids, "one": 1}}))["kept"].clone();
    let other = call("keep_variables", &json!({"variables": {"ids": []}}))["kept"].clone();
    assert!(kept.is_i64() && other.is_i64() && kept != other);

    let compiled = call("compile", &json!({"format": "id IN $ids AND $one == n"}))["compiled"].clone();
    let compiled: J = serde_json::from_str(compiled.as_str().unwrap()).unwrap();
    let id = json!({"id": compiled["derived"]["id"]});
    let object = |id: i64, n: i64| json!({"dictionary": {"id": uuid(id, "a"), "n": n}});
    let evaluate = |compiled: &J, object: J, kept: &J| call("evaluate", &json!({"compiled": compiled, "object": object, "kept": kept}));
    for compiled in [&compiled, &id] {
        assert_eq!(evaluate(compiled, object(2, 1), &kept)["result"], true);
        assert_eq!(evaluate(compiled, object(4, 1), &kept)["result"], false);
        // an object that the plain reader takes
        assert_eq!(evaluate(compiled, json!({"dictionary": {"id": 1}}), &kept)["result"], false);
        // the variables of the call go first
        let both = call("evaluate", &json!({"compiled": compiled, "object": object(2, 7), "kept": kept, "variables": {"one": 7}}));
        assert_eq!(both["result"], true, "{both}");
        assert_eq!(evaluate(compiled, object(2, 1), &J::Null)["error"]["code"], "variable-not-bound");
        assert_eq!(evaluate(compiled, object(2, 1), &other)["result"], false);
        let many = call("evaluate_many", &json!({"compiled": compiled, "objects": [object(1, 1), object(9, 1)], "kept": kept}));
        assert_eq!((&many["results"][0]["result"], &many["results"][1]["result"]), (&json!(true), &json!(false)));
        let all = call("evaluate_all", &json!({"compiled": [compiled], "object": object(1, 1), "kept": kept}));
        assert_eq!(all["results"][0]["result"], true);
    }
    let view = call("expression", &json!({"format": "$ids[1]"}))["view"].clone();
    assert_eq!(call("expression_value", &json!({"view": view, "kept": kept}))["value"], opaque("UUID", 2));

    assert_eq!(call("forget_variables", &json!({"kept": kept})), json!({"result": true}));
    assert_eq!(call("forget_variables", &json!({"kept": kept})), json!({"result": false}));
    for compiled in [&compiled, &id] {
        let error = &evaluate(compiled, object(2, 1), &kept)["error"];
        assert_eq!((&error["code"], &error["phase"]), (&json!("request-invalid"), &json!("request")));
        assert_eq!(error["message"].as_str().unwrap().split(": ").last().unwrap(), format!("no variables are kept as {kept}"));
    }
    for request in [json!({}), json!({"kept": "1"}), json!({"kept": null}), json!({"kept": 1.5})] {
        assert_eq!(call("forget_variables", &request)["error"]["code"], "request-invalid", "{request}");
    }
    assert_eq!(call("keep_variables", &json!({"variables": 1}))["error"]["code"], "request-invalid");
    call("forget_variables", &json!({"kept": other}));
}

// In a set it is found by its number, and two that are equal are one item, of which the first stays.
#[test]
fn sets_hold_it() {
    let (x, other) = (opaque("Thing", 1), opaque("Thing", 2));
    let eq = json!({"opaque": {"name": "Thing", "id": 1, "instance": 7}});
    let object = json!({"dictionary": {
        "x": x, "eq": eq, "other": other, "s": {"set": [other, x, 1]}, "same": {"set": [eq, x]}, "turned": {"set": [1, eq, other]}, "one": {"set": [x]},
        "deep": {"set": [{"set": [x]}, [other], {"dictionary": {"k": x}}]}, "of": {"set": [{"dictionary": {"k": x}}, {"dictionary": {"k": eq}}, {"dictionary": {"k": other, "j": 1}}]},
    }});
    let ask = |op: &str, request: J| serde_json::from_str::<J>(&call_json(op, &request.to_string())).unwrap();
    for (format, expected) in [
        ("s == turned", true),
        ("s != one", true),
        ("x IN s AND eq IN s AND s CONTAINS other AND 1 IN s", true),
        ("other IN one", false),
        ("same.@count == 1 AND same == one", true),
        ("ANY s == eq", true),
        ("ALL one == eq", true),
        ("NONE one == other", true),
        ("s[SIZE] == 3", true),
        ("one[FIRST] == eq", true),
        ("SUBQUERY(s, $q, $q == eq).@count == 1", true),
        ("one IN deep AND NOT s IN deep AND {other} IN deep", true),
        ("of.k.@count == 2 AND of.k CONTAINS eq", true),
        ("s == $v", true),
    ] {
        let request = json!({"format": format, "object": object, "variables": {"v": {"set": [1, other, eq]}}});
        let answer: J = serde_json::from_str(&evaluate_predicate_json(&request.to_string())).unwrap();
        assert_eq!(answer["result"], expected, "{format}: {answer}");
    }
    let made = ask("expression", json!({"format": "same"}));
    assert_eq!(ask("expression_value", json!({"view": made["view"], "object": object}))["value"], json!({"set": [eq]}));
    // a predicate can't keep one in a set either
    let kept = ask("compile", json!({"format": "a == %@", "arguments": [{"value": {"set": [x]}}]}));
    assert!(kept["error"]["message"].as_str().unwrap().contains("an opaque value outside of an object and variables"), "{kept}");
}

/*
A null in the keys of an object is nil and not NSNull. A set of the values of a key has no place for a nil, and a list has an NSNull there. A dictionary's null is an NSNull, which stays in both. @avg divides by all of the objects. All of these are NSPredicate's answers on macOS 27.3.
*/
#[test]
fn a_nil_key_is_left_out_of_a_set() {
    let of = |id: i64, k: J| json!({"opaque": {"name": "Thing", "id": id, "keys": {"dictionary": {"k": k}}}});
    let (none, one) = (of(1, J::Null), of(2, json!(1)));
    let record = |k: J| json!({"dictionary": {"k": k}});
    let object = json!({"dictionary": {
        "s": {"set": [none, one]},
        "n": {"set": [none]},
        "l": [none, one],
        "d": {"set": [record(J::Null), record(json!(1))]},
        "t": {"set": [of(3, none.clone()), of(4, one.clone())]},
        "tl": [of(3, none.clone()), of(4, one.clone())],
        "ls": {"set": [[none, one]]},
    }});
    for (format, expected) in [
        ("s.k.@count == 1", true),
        ("ALL s.k == 1", true),
        ("ANY s.k == nil", false),
        ("FUNCTION(s, 'valueForKey:', 'k').@count == 1", true),
        ("FUNCTION(s, 'valueForKeyPath:', 'k').@count == 1", true),
        ("n.k.@count == 0", true),
        ("n.k == nil", false),
        ("ALL n.k == 1", true),
        ("t.k.@count == 2", true),
        ("t.k.k.@count == 1", true),
        ("t.@sum.k.k == 1", true),
        ("ls.k.@count == 1", true),
        ("s.@count.k == 2", true),
        ("s.@sum.k == 1", true),
        ("s.@avg.k == 0.5", true),
        ("s.@min.k == 1", true),
        ("s.@max.k == 1", true),
        ("n.@sum.k == 0", true),
        ("n.@max.k == nil", true),
        ("SUBQUERY(s, $x, $x.k == nil).@count == 1", true),
        ("l.k.@count == 2", true),
        ("tl.k.k.@count == 2", true),
        ("l.@avg.k == 0.5", true),
        ("d.k.@count == 2", true),
    ] {
        let answer: J = serde_json::from_str(&evaluate_predicate_json(&json!({"format": format, "object": object}).to_string())).unwrap();
        assert_eq!(answer["result"], expected, "{format}: {answer}");
    }
}

/*
Two objects are one item of a set when they are equal, and the operators that join take what the sender says of an object's keys. A nil is left out, but @distinctUnionOfObjects can't put it in a set, and raises. The answers are NSPredicate's on macOS 27.3. What would need more than the sender says raises here.
*/
#[test]
fn unions_hold_it() {
    let of = |id: i64, keys: J| json!({"opaque": {"name": "Thing", "id": id, "keys": {"dictionary": keys}}});
    let (x, other) = (opaque("Thing", 1), opaque("Thing", 2));
    let eq = json!({"opaque": {"name": "Thing", "id": 1, "instance": 7}});
    let (one, two) = (
        of(3, json!({"k": x, "l": [x, eq], "s": {"set": [x]}, "n": null})),
        of(4, json!({"k": eq, "l": [other], "s": {"set": [eq, other]}, "n": 1})),
    );
    let object = json!({"dictionary": {
        "x": x, "eq": eq, "other": other, "s": {"set": [x, 1]}, "t": {"set": [eq, other]}, "l": [other, eq, x], "d": {"dictionary": {"a": eq}},
        "rows": [one, two], "crowd": {"set": [one, two]},
    }});
    let ask = |format: &str| -> J { serde_json::from_str(&evaluate_predicate_json(&json!({"format": format, "object": object}).to_string())).unwrap() };
    for (format, expected) in [
        ("(s UNION t).@count == 3 AND (s UNION l) == (t UNION s)", true),
        ("(s INTERSECT t).@count == 1 AND x IN (s INTERSECT t) AND NOT other IN (s INTERSECT t)", true),
        ("(s INTERSECT d).@count == 1 AND (s MINUS d) == ({1} UNION {})", true),
        ("(l MINUS {x}) == ({other} UNION {})", true),
        ("rows.@unionOfObjects.k == {x, x} AND rows.@unionOfArrays.l == {x, x, other} AND count:(rows.@unionOfSets.s) == 3", true),
        ("count:(rows.@distinctUnionOfObjects.k) == 1 AND count:(rows.@distinctUnionOfArrays.l) == 2", true),
        ("crowd.@distinctUnionOfObjects.k == ({x} UNION {}) AND crowd.@distinctUnionOfArrays.l == ({x, other} UNION {})", true),
        ("crowd.@distinctUnionOfSets.s == t", true),
        ("rows.@unionOfObjects.n == {1} AND rows.@distinctUnionOfObjects.n == {1}", true),
    ] {
        assert_eq!(ask(format)["result"], expected, "{format}: {}", ask(format));
    }
    for (format, code) in [
        ("x UNION s == s", "value-not-readable"),
        ("s MINUS x == s", "value-not-readable"),
        ("x.@unionOfObjects.k == nil", "value-not-readable"),
        ("rows.@unionOfArrays.k == nil", "value-not-readable"),
        ("crowd.@distinctUnionOfSets.k == nil", "value-not-readable"),
        ("l.@unionOfObjects.k == nil", "value-not-readable"),
        ("crowd.@distinctUnionOfObjects.n == nil", "union-operator-value"),
        ("crowd.@unionOfObjects.k == nil", "union-operator-needs-list"),
    ] {
        assert_eq!(ask(format)["error"]["code"], code, "{format}: {}", ask(format));
    }
}
