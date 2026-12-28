// An evaluation gets only what its predicate reads, except for the first one of a predicate, which gets a small object whole. Every answer has to be the same both ways, so these ask each predicate for a small object, a large one and the small one again, by every call there is.
import Foundation
import Testing

@testable import _NSPredicateFormatCore

private struct Asked: Equatable, CustomStringConvertible {
    let result: Bool?
    let error: String?
    let warnings: Set<String>

    init(_ e: CompiledPredicate.Evaluation) { (result, error, warnings) = (e.result, e.error.map { "\($0.code.rawValue): \($0.message)" }, Set(e.warnings.map(\.message))) }

    // of a value that this package can't give the library
    init(_ e: CompiledPredicate.ValueError) { (result, error, warnings) = (nil, e.message, []) }

    var description: String { result.map { "\($0)" } ?? error! }
}

// The answer for all of the object and the variables, which no evaluation sends unless they are small.
private func whole(_ p: CompiledPredicate, _ object: Any?, _ variables: [String: Any]) throws -> Asked {
    var request = Request("{\"compiled\":")
    request.append(p.json)
    let isWritten = request.append(short: object, variables: variables, upTo: .max)
    #expect(isWritten)
    request.append("}")
    return Library.call("evaluate", request.bytes) { Asked(Library.decode(Evaluated.self, from: $0).evaluation) }
}

// The answers for each object by every call, one after the other with the same predicate, and those that aren't what is expected.
private func different(_ format: String, _ objects: [Any], _ variables: [String: Any], _ expected: [Asked], areObjects: Bool = false) throws -> [String] {
    var wrong: [String] = []
    func check(_ call: String, _ answers: [Asked], _ expected: [Asked]) {
        for (i, (answer, should)) in zip(answers, expected).enumerated() where answer != should { wrong.append("\(format), \(call) \(i): \(answer), not \(should)") }
    }
    // each with a predicate that nothing has asked yet
    var p = try CompiledPredicate(format: format)
    check("evaluate", try objects.map { Asked(try p.evaluateDetailed(with: $0, substitutionVariables: variables)) }, expected)
    p = try CompiledPredicate(format: format)
    check("evaluateMany", try p.evaluateMany(objects, substitutionVariables: variables).map(Asked.init), expected)
    p = try CompiledPredicate(format: format)
    let other = try CompiledPredicate(format: "n == 1")
    for (object, should) in zip(objects, expected) { check("evaluateAll", try CompiledPredicate.evaluateAll([p, other, p], with: object, substitutionVariables: variables).enumerated().filter { $0.offset != 1 }.map { Asked($0.element) }, [should, should]) }
    // and by what Apple's classes use, which an object isn't a dictionary to
    if areObjects { return wrong }
    p = try CompiledPredicate(format: format)
    for (i, (object, should)) in zip(objects, expected).enumerated() {
        var answer: Bool?
        do { answer = try p.appleResult(with: object, substitutionVariables: variables) } catch is CompiledPredicate.Error {}
        if answer != should.result { wrong.append("\(format), appleResult \(i): \(String(describing: answer)), not \(should)") }
    }
    return wrong
}

@Test func itemsOfListsAreCounted() throws {
    let object: [String: Any] = ["ll": [[1, 2], [3]], "ld": [["a": 1, "b": 2], ["a": 3]], "d": ["ll": [[[1, 2], [3]], [[4, 5, 6]]]], "l": [["t": [1, 2]], ["t": [3]]], "s": [Set([1, 2]), Set([3])]]
    let large = object.merging(["pad": String(repeating: "x", count: 600)]) { $1 }
    for format in [
        "SUBQUERY(ll, $x, $x.@count == 2).@count == 1", "SUBQUERY(ld, $x, $x.@count == 2).@count == 1", "SUBQUERY(s, $x, $x.@count == 2).@count == 1", "(ll)[0].@count == 2", "(ll)[LAST].@count == 1", "(ld)[FIRST].@count == 2", "$l[0].@count == 2", "(ll)[0][SIZE] == 2",
        "SUBQUERY(ll, $x, $x[SIZE] == 2)[SIZE] == 1", "(d.ll)[0].@count == 2 AND ((d.ll)[1])[0].@count == 3", "SUBQUERY(d.ll, $x, SUBQUERY($x, $y, $y.@count == 2).@count == 1).@count == 1", "SUBQUERY(d.ll, $x, $x.@count == 1)[0][0].@count == 3", "(noindex:(ll))[0].@count == 2",
        "({ll, $l})[1].@count == 2", "FUNCTION((ll)[0], 'valueForKeyPath:', '@count') == 2", "(l.t)[0].@count == 2", "l.@max.t.@count == 2", "l.@sum.@count == 2", "SUBQUERY(l, $x, $x.t.@count == 1).@count == 1", "ll.@count == 2 AND ld.@count == 2",
    ] {
        let variables: [String: Any] = ["l": [[1, 2], [3]]]
        #expect(try different(format, [object, large, object], variables, [object, large, object].map { try whole(CompiledPredicate(format: format), $0, variables) }) == [], "\(format)")
        for given in [object, large] where format != "l.@max.t.@count == 2" && format != "l.@sum.@count == 2" { #expect(try CompiledPredicate(format: format).evaluate(with: given, substitutionVariables: variables), "\(format)") }
    }
    // what is only counted, or asked for whether it is there, can be out of range
    let outside: [String: Any] = ["ll": [[UInt64.max, Date.distantPast.addingTimeInterval(-1e12)], [1]] as [[Any]], "n": UInt64.max, "large": String(repeating: "x", count: 600)]
    for format in ["(ll)[0].@count == 2", "SUBQUERY(ll, $x, $x.@count == 2).@count == 1", "n != nil AND ll != nil", "count:(ll) == 2", "count:((ll)[0]) == 2", "SUBQUERY(ll, $x, count:($x) == 1).@count == 1"] {
        let p = try CompiledPredicate(format: format)
        for _ in 0..<2 { #expect(try p.evaluate(with: outside), "\(format)") }
    }
}

// Each of these reads something of the object that only the expression around it, or one before it, leads to.
@Test func whatTheOtherFormsRead() throws {
    let object: [String: Any] = [
        "n": 1, "k": "b", "s": Set([1, 2]), "l": [2, 3], "d": ["a": 1, "b": ["c": 5, "l": [7, 8]]] as [String: Any], "ld": [["a": 1, "b": 2], ["a": 3, "b": 2]], "o": ["x": ["a": 1], "y": ["a": 2, "l": [4]]] as [String: Any],
        "rows": [["l": [1, 2], "d": ["a": 1]], ["l": [2], "d": ["a": 2]]] as [[String: Any]], "sd": NSSet(array: [["a": 1, "b": 2], ["a": 3, "b": 2]]), "flags": 6,
    ]
    let large = object.merging(["pad": String(repeating: "x", count: 600)]) { $1 }, variables: [String: Any] = ["i": 1, "name": "l", "s": Set([5, 6]), "d": ["a": 9, "l": [1, 2]] as [String: Any]]
    for format in [
        "(s UNION l).@count == 3 AND (s INTERSECT l) == {2} OR (s MINUS l).@count == 1", "(s UNION $d).@count == 4 AND (s UNION o.x).@count == 2", "(sd MINUS ld).@count == 0 AND (sd UNION {d}).@count == 3", "ANY (sd UNION {d}).b == 2 AND (sd INTERSECT ld).a.@count == 2", "SUBQUERY(sd UNION {o.x}, $x, $x.b == nil).@count == 1",
        "($s UNION d.b.l).@count == 4 AND 7 IN ($s UNION d.b.l)", "TERNARY(n == 1, d, o).a == 1 AND TERNARY(n == 2, d, o).y.a == 2", "TERNARY(d.b.c == 5, d.b, o.y).l.@count == 2", "TERNARY(n == 1, TERNARY(k == 'a', o.x, o.y), d).l.@count == 1", "TERNARY(ld.@count == 2, ld, rows)[1].b == 2", "SUBQUERY(rows, $r, TERNARY($r.d.a == 1, $r.l, s).@count == 2).@count == 2",
        "(d)[k].c == 5 AND (d.b)[$name].@count == 2", "(l)[n] == 3 AND (l)[$i - 1] == 2 AND (rows)[$i].d.a == 2", "((o)['y'])[$name][0] == 4", "(rows)[TERNARY(n == 1, 0, 1)].l.@count == 2", "(ld)[(l)[0] - 1].a == 3", "FUNCTION(d, 'valueForKeyPath:', TERNARY(n == 1, 'b.c', 'a')) == 5",
        "count:(rows.@unionOfObjects.d) == 2 AND ANY rows.@unionOfObjects.d.a == 2", "count:(rows.@unionOfArrays.l) == 3 AND count:(rows.@distinctUnionOfArrays.l) == 2", "count:(ld.@distinctUnionOfObjects.b) == 1 AND 3 IN ld.@unionOfObjects.a", "SUBQUERY(rows.@unionOfObjects.d, $x, $x.a == 2).@count == 1",
        "(flags & 4) == 4 AND (flags | d.a) == 7 AND (flags ^ d.b.c) == 3 AND ~n == -2 AND (n << $i) == 2 AND (flags >> n) == 3",
        "($x := d).b.c == 5 AND $x.b.l.@count == 2", "($x := d.b) != nil AND $x.c == 5", "($x := o) != nil AND ($y := $x.y) != nil AND $y.l.@count == 1", "($x := $d).a == 9 AND $x.l.@count == 2", "($x := ld)[1].b == 2 AND ANY $x.a == 3", "SUBQUERY(rows, $r, ($x := $r.d).a == 2 AND $x.a == $r.d.a).@count == 1",
        "($x := k) == 'b' AND (d)[$x].c == 5", "(($x := s) UNION l).@count == 3 AND ($x MINUS $s) == s", "($x := 'b.c') != nil AND FUNCTION(d, 'valueForKeyPath:', $x) == 5", "TERNARY(($x := n) == 1, d, o).b.c == 5 AND $x == 1",
    ] {
        #expect(try different(format, [object, large, object], variables, [object, large, object].map { try whole(CompiledPredicate(format: format), $0, variables) }) == [], "\(format)")
        for given in [object, large] {
            let answer = Result { try CompiledPredicate(format: format).evaluate(with: given, substitutionVariables: variables) }
            #expect((try? answer.get()) == true, "\(format): \(answer)")
        }
        // with a PredicateObject in the place of each dictionary there is the same to read
        for given in [object, large, object] {
            let answer = Result { try CompiledPredicate(format: format).evaluate(with: recorded(given), substitutionVariables: variables.mapValues(recorded)) }
            #expect((try? answer.get()) == true, "\(format): \(answer)")
        }
        #if canImport(ObjectiveC)
        #expect(NSPredicate(format: format).evaluate(with: object, substitutionVariables: variables), "\(format)")
        #endif
    }
}

// What is read of a value inside of others is found once, or each level would take twice as long as the one in it.
@Test func formsInsideOfEachOther() throws {
    let object: [String: Any] = ["s": Set([1, 2]), "l": [2, 3], "d": ["a": [1]] as [String: Any], "n": 0], large = object.merging(["pad": String(repeating: "x", count: 600)]) { $1 }
    for (inner, around, end) in [
        ("l", "(s UNION %)", ".@count == 3"), ("s", "(% UNION l)", ".@count == 3"), ("l", "(s INTERSECT %)", ".@count == 1"), ("s", "TERNARY(n == 0, %, l)", ".@count == 2"), ("s", "TERNARY(n == 1, l, %)", ".@count == 2"), ("s", "TERNARY(n == 1, l, (% UNION l))", ".@count == 3"),
        ("n", "(l)[%]", " == 2"), ("l", "({s, %})[n + 1]", ".@count == 2"), ("n", "FUNCTION(d, 'valueForKeyPath:', TERNARY(% == 1, 'b', 'a'))", ".@count == 1"), ("n", "(1 - (% & 1))", " == 0"),
    ] {
        let isOnce = around == "(l)[%]" || around.hasPrefix("FUNCTION")
        let format = (0..<(isOnce ? 1 : 28)).reduce(inner) { made, _ in around.replacingOccurrences(of: "%", with: made) } + end
        let p = try CompiledPredicate(format: format)
        // it would be hundreds of millions
        #expect(Readings(p.tree).steps < 1000, "\(around): \(Readings(p.tree).steps)")
        for given in [object, large, object] {
            let answer = Result { try p.evaluate(with: given) }
            #expect((try? answer.get()) == true, "\(around): \(answer)")
        }
    }
}

// Everything that has the name of a function that something is known about, with and without an operand and with any number of arguments. What the library doesn't run is an error, and the same one every time.
@Test func functionsWithAnyArguments() throws {
    let object: [String: Any] = ["d": ["a": 1], "l": [1, 2], "n": 1], large = object.merging(["pad": String(repeating: "x", count: 600)]) { $1 }, variables: [String: Any] = ["v": "a"]
    let values: [CompiledPredicate.Expression] = [.keyPath("d"), .constantValue("a"), .variable("v"), .keyPath("l")]
    var (errors, answered) = (0, 0)
    for name in Predicates.functions {
        for operand in [nil, values[0], values[3]] {
            for count in 0...3 {
                for start in 0..<4 {
                    let arguments = (0..<count).map { values[(start + $0) % 4] }
                    let made = CompiledPredicate.Expression.function(operand.map { .init($0, selectorName: name, arguments: arguments) } ?? .init(name, arguments: arguments))
                    func value(_ object: Any) -> String { (try? made.expressionValue(with: object, context: variables)).map { "\(String(describing: $0))" } ?? "error" }
                    #expect(value(large) == value(object), "\(made)")
                    let node = CompiledPredicate.Node.comparison(.init(leftExpression: made, rightExpression: .constantValue(1), type: .equalTo))
                    guard let p = try? CompiledPredicate(node: node) else { continue }
                    let all = try everyAnswer({ try CompiledPredicate(json: p.json) }, [object, large, object], variables)
                    // with the variables filled in an error has their values in its text
                    for (call, answer) in all { #expect(call.hasPrefix("filled") ? answer.result == all[0].answer.result : answer == all[0].answer, "\(node), \(call): \(answer), not \(all[0].answer)") }
                    (errors, answered) = (errors + (all[0].answer.error == nil ? 0 : 1), answered + 1)
                }
            }
        }
    }
    #expect(answered > 100 && errors > 50, "\(answered), \(errors)")
    let p = try CompiledPredicate(format: "FUNCTION(d, 'objectFrom:withIndex:', 'a') == 1")
    for given in [object, large, object] { #expect(throws: CompiledPredicate.Error.self) { try p.evaluate(with: given) } }
}

// The type of a CAST can be read of anything too.
@Test func theTypeOfACastIsRead() throws {
    let object: [String: Any] = ["n": 5, "a": "1.5", "t": "NSNumber", "s": "NSString", "d": ["t": "NSString"], "l": ["NSString", "NSNumber"]], variables: [String: Any] = ["t": "NSString", "v": ["t": "NSNumber"]]
    for (format, expected) in [
        ("CAST(n, $t) == '5'", true), ("CAST(a, t) == 1.5", true), ("CAST(n, s) == 5", false), ("CAST(n, d.t) == '5' AND CAST(a, $v.t) == 1.5", true), ("CAST(n, (l)[0]) == '5' AND CAST(a, (l)[LAST]) == 1.5", true), ("SUBQUERY(l, $x, CAST(n, $x) == '5').@count == 1", true),
        ("CAST(n, TERNARY(n == 5, s, t)) == '5'", true), ("CAST(CAST(n, $t), t) == 5", true),
    ] {
        for (call, answer) in try everyAnswer(format, [object, padded(object), object], variables) { #expect(answer.result == expected, "\(format), \(call): \(answer)") }
        #if canImport(ObjectiveC)
        #expect(NSPredicate(format: format).evaluate(with: object, substitutionVariables: variables) == expected, "\(format)")
        #endif
    }
}

// The library has only strings as keys. So a dictionary with others can only be where nothing needs one of those.
@Test func subscriptsThatAreKeysOfAnotherKind() throws {
    let m: NSDictionary = [1: ["k": 2, "l": [1, 2]] as [String: Any], "a": ["k": 3]], object: [String: Any] = ["m": m, "n": 1, "d": ["m": m], "lm": [m], "sm": NSSet(object: m)], variables: [String: Any] = ["i": 1, "m": m]
    for (format, isRight) in [
        ("(m)[1].k == 2", true), ("(m)[1] == nil", false), ("(m)[1] != nil", true), ("(m)[1].l.@count == 2", true), ("ANY (m)[1].l == 2", true), ("(m)[1 + 0] != nil", true), ("(m)[1 + 0].k == 2", true), ("(m)[n & 1].k == 2", true), ("(m)[$i].k == 2", true), ("(m)[$i] == nil", false), ("(m)[$i].l.@count == 2", true), ("ANY (m)[$i].l == 2", true),
        ("($m)[1].k == 2", true), ("(d.m)[1].k == 2", true), ("((lm)[0])[1].k == 2", true), ("SUBQUERY(lm, $x, $x[1].k == 2).@count == 1", true), ("SUBQUERY(sm, $x, $x[1] != nil).@count == 1", true), ("(m)[2] == nil", true), ("(m)[1.0].k == 2", true), ("count:((m)[1].l) == 2", true), ("(m)[1] == 'a'", false), ("TERNARY(n == 1, m, d)[1].k == 2", true),
    ] {
        for (call, answer) in try everyAnswer(format, [object, padded(object), object], variables) { #expect(answer.error?.contains(keysAreNoStrings) == true, "\(format), \(call): \(answer)") }
        #if canImport(ObjectiveC)
        #expect(NSPredicate(format: format).evaluate(with: object, substitutionVariables: variables) == isRight, "\(format)")
        #endif
    }
    for format in ["(m)['a'].k == 3", "m.a.k == 3", "m.@count == 2 AND (m)[SIZE] == 2", "m != nil AND lm.@count == 1", "(lm)[0].a.k == 3", "(m)['b'] == nil"] {
        for (call, answer) in try everyAnswer(format, [object, padded(object), object], [:]) where !call.hasPrefix("filled") { #expect(answer.result == true, "\(format), \(call): \(answer)") }
        #if canImport(ObjectiveC)
        #expect(NSPredicate(format: format).evaluate(with: object), "\(format)")
        #endif
    }
}

// A number that is a place in a list says nothing of the dictionaries in there, and those can have any keys.
@Test func subscriptsOfListsAreNoKeys() throws {
    let (x, y) = ([7: 1, "x": "a"] as NSDictionary, [0: 1, 1: 2, "x": "b"] as NSDictionary)
    let object: [String: Any] = ["ll": [[x, y], [y]], "lm": [["m": x, "k": 1], ["m": y, "k": 2]] as [[String: Any]], "n": 1, "d": ["ll": [[x, y]]]], variables: [String: Any] = ["i": 0, "ll": [[x, y], [y]]]
    for format in [
        "(ll)[0][0] != nil", "(ll)[0][1].x == 'b'", "SUBQUERY(ll, $x, $x[0] != nil).@count == 2", "(lm.m)[0] != nil", "(lm.m)[1].x == 'b'", "(lm.m)[0].@count == 2", "(SUBQUERY(lm, $x, $x.k == 2).m)[0].x == 'b'",
        "(ll)[0][$i] != nil", "(ll)[$i][n].x == 'b'", "(lm.m)[n].x == 'b'", "(lm.m)[$i] != nil", "($ll)[0][n & 1] != nil", "($ll)[$i][0].x == 'a'", "(d.ll)[0][$i].x == 'a'", "ANY (ll)[0].x == 'b'", "(ll.x)[0][1] == 'b'", "SUBQUERY(ll, $x, $x[$i].x == 'a').@count == 1",
    ] {
        for (call, answer) in try everyAnswer(format, [object, padded(object), object], variables) where !(call.hasPrefix("filled") && format.contains("$ll")) { #expect(answer.result == true, "\(format), \(call): \(answer)") }
        #if canImport(ObjectiveC)
        #expect(NSPredicate(format: format).evaluate(with: object, substitutionVariables: variables), "\(format)")
        #endif
    }
    // one more, and it's the dictionary that has it
    for format in ["(ll)[0][1][1] == 2", "(lm.m)[1][1] == 2", "((lm)[1].m)[1] == 2", "(ll)[0][1][n] == 2", "(lm.m)[n][$i] == 1", "SUBQUERY(ll, $x, $x[0][1] == 2).@count == 1", "SUBQUERY(lm.m, $x, $x[1] == 2).@count == 1", "SUBQUERY(lm, $x, ($x.m)[1] == 2).@count == 1"] {
        for (call, answer) in try everyAnswer(format, [object, padded(object), object], variables) { #expect(answer.error?.contains(keysAreNoStrings) == true, "\(format), \(call): \(answer)") }
        #if canImport(ObjectiveC)
        #expect(NSPredicate(format: format).evaluate(with: object, substitutionVariables: variables), "\(format)")
        #endif
    }
}

// On a Mac what the items of a set have under a key is a set, so of two equal objects one is gone before anything is read of it.
@Test func equalObjectsWithOtherValuesInASet() throws {
    func holder(_ id: Int, _ boss: Any) -> Twin { Twin(id, ["boss": boss, "bosses": [boss]]) }
    let (a, b, c) = (Twin(7, ["k": 1]), Twin(7, ["k": 2]), Twin(8, ["k": 3])), items = [holder(1, a), holder(2, b), holder(3, c)]
    let object: [String: Any] = ["s": NSSet(array: items), "l": items, "sd": NSSet(array: [["boss": a, "z": 1], ["boss": b, "z": 2], ["boss": c, "z": 3]] as [[String: Any]]), "outer": NSSet(array: [holder(4, holder(9, a)), holder(5, holder(10, b))])]
    for format in [
        "s.boss.@count == 2", "s.boss.k.@count == 2", "(l UNION l).boss.k.@count == 2", "TERNARY(1 == 1, s.boss, l).k.@count == 2", "sd.boss.k.@count == 2", "s.bosses.k.@count == 2", "outer.boss.boss.k.@count == 1", "SUBQUERY(s.boss, $x, $x.k > 0).@count == 2", "$s.boss.k.@count == 2", "l.boss.k.@count == 3", "count:(l.@distinctUnionOfObjects.boss.k) == 3",
        "(s)[SIZE] == 3 AND s.boss.k.@count == 2",
    ] {
        let p = try CompiledPredicate(format: format)
        for given in [object, padded(object), object] { #expect(try p.appleResult(with: given, substitutionVariables: ["s": NSSet(array: items)]), "\(format)") }
        #if canImport(ObjectiveC)
        #expect(NSPredicate(format: format).evaluate(with: object, substitutionVariables: ["s": NSSet(array: items)]), "\(format)")
        #endif
    }
}

// The values for good are a part of the predicate, so they are in its text and its JSON, and tell it from another one, whatever it reads of them.
@Test func valuesForGoodAreWhole() throws {
    for (format, value, text) in [
        ("$d.k == 1", ["k": 1, "z": 2], #"{"k" = 1, "z" = 2}.k == 1"#), ("$d.@count == 3", [1, 2, 3], "{1, 2, 3}.@count == 3"), ("$d == nil", ["k": 1], #"{"k" = 1} == nil"#), ("$d != nil", Data([1, 2, 3]), "{length = 3, bytes = 0x010203} != nil"),
        ("SUBQUERY($d, $x, $x.@count == 1).@count == 1", [[1, 2], [3]], "SUBQUERY({{1, 2}, {3}}, $x, $x.@count == 1).@count == 1"),
    ] as [(String, Any, String)] {
        let p = try CompiledPredicate(format: format)
        let filled = try p.withSubstitutionVariables(["d": value, "unread": Unreadable()])
        #expect(filled.predicateFormat == text && filled.json != p.json, "\(format)")
        #expect(try CompiledPredicate(json: filled.json).predicateFormat == text)
        // the keys of a dictionary have another order on a Mac
        #expect(NSPredicate(format: format).withSubstitutionVariables(["d": value]).predicateFormat.sorted() == text.sorted())
    }
    let p = try CompiledPredicate(format: "$l.@count == 3")
    #expect(try p.withSubstitutionVariables(["l": [1, 2, 3]]) != p.withSubstitutionVariables(["l": [7, 8, 9]]) && p.withSubstitutionVariables(["l": [1, 2, 3]]) == p.withSubstitutionVariables(["l": [1, 2, 3]]))
    // what an argument of a format is refused for, a value for good is too
    for value in [["k": 1, "large": UInt64.max], ["k": 1, "own": Unreadable()], ["k": 1, "keys": [1: 2]]] as [[String: Any]] {
        let argument = #expect(throws: CompiledPredicate.ValueError.self) { try CompiledPredicate(format: "%@.k == 1", value) }
        let filled = #expect(throws: CompiledPredicate.ValueError.self) { try CompiledPredicate(format: "$d.k == 1").withSubstitutionVariables(["d": value]) }
        #expect(argument.map { $0.message.replacingOccurrences(of: "argument 1", with: "variable $d") } == filled?.message)
        // and in the evaluation it is fine, since nothing reads it there
        #expect(try CompiledPredicate(format: "$d.k == 1").evaluate(with: nil, substitutionVariables: ["d": value]))
    }
}

private struct Unreadable {}

// Makes predicates about records that have numbers, texts, lists of both, lists of lists, other records and lists of those.
private struct Predicates {
    // how many twins there are, none of which has the number of another one
    var made = 0
    var random: Seeded

    mutating func one<T>(_ items: [T]) -> T { items.randomElement(using: &random)! }
    mutating func number(_ range: ClosedRange<Int>) -> Int { Int.random(in: range, using: &random) }

    mutating func record(_ depth: Int, isLarge: Bool = false) -> [String: Any] {
        var made: [String: Any] = ["n": number(0...3), "k": number(1...2), "s": one(["a", "ab", ""]), "l": numbers(), "ll": lists(), "ns": Set(numbers()), "ty": one(["NSString", "NSNumber", "NSDate"]), "data": Data(count: number(0...3))]
        if depth > 0 {
            made["d"] = record(depth - 1)
            made["ld"] = records(depth - 1)
            made["dl"] = (0..<number(0...2)).map { _ in records(depth - 1) }
            made["m"] = numbered()
        }
        if number(0...5) == 0 { made["d.n"] = 7 }
        if number(0...5) == 0 { made["none"] = NSNull() }
        return made
    }

    // A dictionary with the keys 0 and 1, which has the answers of a list of the same two.
    mutating func numbered() -> NSDictionary { [0: record(0), 1: record(0)] }
    static func asList(_ value: Any) -> Any {
        if let items = value as? [Any] { return items.map(asList) }
        if let members = value as? NSDictionary, let first = members[0], let last = members[1] { return [first, last] }
        return (value as? [String: Any]).map { $0.mapValues(asList) } ?? value
    }

    mutating func numbers() -> [Int] { (0..<number(0...3)).map { _ in number(0...3) } }
    mutating func lists() -> [[Int]] { (0..<number(0...3)).map { _ in numbers() } }
    mutating func records(_ depth: Int) -> [[String: Any]] { (0..<number(0...3)).map { _ in record(depth) } }

    mutating func variables() -> [String: Any] { ["r": record(1), "rs": records(1), "l": numbers(), "ll": lists(), "n": number(0...3), "ns": Set(numbers()), "ty": one(["NSString", "NSNumber"]), "m": numbered()] }

    // x is the variable of the subquery around it, and what kind of thing that is.
    typealias Around = [(name: String, kind: Kind)]
    enum Kind: CaseIterable { case number, record, numbers, records, lists, listsOfRecords }

    static let ofRecord: [Kind: [String]] = [.number: ["n", "k", "s.length", "data.length", "d.n"], .record: ["d"], .numbers: ["l", "d.l"], .records: ["ld", "d.ld"], .lists: ["ll", "d.ll"], .listsOfRecords: ["dl"]]
    static let ofRecords: [Kind: [String]] = [.number: ["@sum.n", "@max.k", "@min.n", "@max.l.@count", "@sum.ll.@count", "@max.@count"], .numbers: ["n", "k", "d.n", "@unionOfArrays.l", "@unionOfObjects.k"], .records: ["d", "@unionOfArrays.ld", "@unionOfObjects.d"], .lists: ["l", "d.l", "@unionOfObjects.l"], .listsOfRecords: ["ld", "@unionOfObjects.ld"]]
    static let ofVariables: [Kind: String] = [.number: "$n", .record: "$r", .numbers: "$l", .records: "$rs", .lists: "$ll"]
    static let items: [Kind: Kind] = [.numbers: .number, .records: .record, .lists: .numbers, .listsOfRecords: .records]
    // in the same order each time, which a dictionary doesn't have
    static let pairs = Kind.allCases.compactMap { list in items[list].map { (list, $0) } }

    mutating func path(_ base: String, _ path: String) -> String {
        switch number(0...5) {
        case 0: "FUNCTION(\(base), 'valueForKeyPath:', '\(path)')"
        case 1 where !path.contains("."): "FUNCTION(\(base), 'valueForKey:', '\(path)')"
        default: "\(base).\(path)"
        }
    }

    mutating func expression(_ kind: Kind, _ depth: Int, _ around: Around) -> String {
        if depth <= 0 || number(0...3) == 0 {
            if let x = around.filter({ $0.kind == kind }).randomElement(using: &random), number(0...2) > 0 { return x.name }
            if let x = around.filter({ $0.kind == .record }).randomElement(using: &random), number(0...2) > 0, let paths = Self.ofRecord[kind] { return "\(x.name).\(one(paths))" }
            if number(0...2) == 0, let name = Self.ofVariables[kind] { return name }
            return kind == .record && number(0...1) == 0 ? "SELF" : one(Self.ofRecord[kind]!)
        }
        let list = Self.items.first { $0.value == kind }?.key
        switch number(0...11) {
        case 10:
            guard kind == .number else { break }
            return "CAST(\(expression(.number, depth - 1, around)), \(one(["ty", "$ty", "d.ty", "$r.ty", "TERNARY(k == 1, ty, $ty)"])))"
        case 11:
            if kind == .record { return "(\(one(["m", "$m", "d.m"])))[\(one(["0", "1", "1 - 1", "0 + 1", "$n & 1", "k - 1"]))]" }
            return function(depth, around)
        case 0, 1:
            guard let list else { break }
            return "(\(expression(list, depth - 1, around)))[\(one(["0", "FIRST", "LAST", "1", "$n", "n - k", "TERNARY(k == 1, 0, 1)"]))]"
        case 2, 3:
            guard let item = Self.items[kind] else {
                if kind == .record { return "(\(expression(.record, depth - 1, around)))['d']" }
                let counted = expression(one(Kind.allCases.filter { $0 != .number }), depth - 1, around)
                return number(0...2) == 0 ? "(\(counted))[SIZE]" : path(counted, "@count")
            }
            let name = "$x\(around.count)"
            return "SUBQUERY(\(expression(kind, depth - 1, around)), \(name), \(predicate(depth - 1, around + [(name, item)])))"
        case 4:
            guard let item = Self.items[kind] else { break }
            return "{\(expression(item, depth - 1, around)), \(expression(item, depth - 1, around))}"
        case 8: return "TERNARY(\(predicate(depth - 1, around)), \(expression(kind, depth - 1, around)), \(expression(kind, depth - 1, around)))"
        case 9:
            if kind == .number { return "(\(expression(.number, depth - 1, around)) \(one(["|", "&", "^"])) \(expression(.number, depth - 1, around)))" }
        case 5: return "noindex:(\(expression(kind, depth - 1, around)))"
        case 6:
            guard let paths = Self.ofRecords[kind] else { break }
            return path(expression(.records, depth - 1, around), one(paths))
        default: break
        }
        return path(expression(.record, depth - 1, around), one(Self.ofRecord[kind]!))
    }

    // The names that something is known about, with any number of arguments. Most of these are errors, and the same one each time.
    static let functions = ["objectFrom:withIndex:", "castObject:toType:", "valueForKey:", "valueForKeyPath:", "noindex:", "count:", "sum:", "average:", "stddev:", "min:", "add:to:", "onesComplement:", "distinct:"]
    mutating func ofFunction() -> String { "\(function(2, Around())) \(one(["==", "!=", "IN"])) \(expression(one(Kind.allCases), 1, Around()))" }

    mutating func function(_ depth: Int, _ around: Around) -> String {
        let name = one(Self.functions), arguments = (0..<number(0...3)).map { _ in number(0...1) == 0 ? one(["'n'", "'l'", "0", "'NSString'", "s"]) : expression(one(Kind.allCases), depth - 1, around) }
        return number(0...1) == 0 ? "\(name)(\(arguments.joined(separator: ", ")))" : "FUNCTION(\(([expression(one(Kind.allCases), depth - 1, around), "'\(name)'"] + arguments).joined(separator: ", ")))"
    }

    /*
    How many there are under a key that no two have the same for, of objects that are equal to others with other values. Which of two equal ones a set keeps isn't known, so their number is all that can be asked.
    */
    mutating func ofTwins(_ depth: Int = 2) -> String {
        func path() -> String { String(repeating: ".d", count: number(0...2)) }
        func set(_ depth: Int) -> String {
            switch depth > 0 ? number(0...6) : 0 {
            case 3: "(\(set(depth - 1)) \(one(["UNION", "INTERSECT", "MINUS"])) \(one([set(depth - 1), "l", "$l"])))"
            case 4: "TERNARY(\(one(["1 == 1", "1 == 2"])), \(set(depth - 1)), \(set(depth - 1)))"
            case 5: "(\(one(["l", "$l", "s"])) UNION \(one(["l", "$l", "$s"]))).d"
            default: one(["s", "$s", "o.s", "$o.s"]) + path()
            }
        }
        let made = set(depth), end = path() + ".u"
        return one(["(\(made))\(end).@count == \(number(0...4))", "SUBQUERY(\(made), $x, $x\(end) != nil).@count == \(number(0...4))", "\(made)\(end).@count > \(number(0...3))", "count:(l.@distinctUnionOfObjects\(path()).d) == \(number(1...3))", "count:(\(made)\(end)) == \(number(0...3))"])
    }

    // Those of two equal ones are equal too, so it's the same number whichever a set keeps.
    mutating func twins() -> [String: Any] {
        func twin(_ id: Int, _ depth: Int = 8) -> Twin {
            made += 1
            return Twin(id, ["u": made, "n": number(0...3), "d": depth > 0 ? twin(id / 2, depth - 1) : nil])
        }
        func some(_ count: ClosedRange<Int>) -> [Any] { (0..<number(count)).map { _ in twin(number(0...4)) } }
        return ["s": NSSet(array: some(1...4)), "l": some(0...4), "o": ["s": NSSet(array: some(0...3))] as [String: Any]]
    }

    // The order of what is in a set isn't the same everywhere, so these are only made where it makes no difference.
    mutating func set(_ depth: Int, _ around: Around) -> String {
        let left = depth <= 0 || number(0...1) == 0 ? one(["ns", "d.ns", "$ns", "$r.ns"]) : set(depth - 1, around)
        return "(\(left) \(one(["UNION", "INTERSECT", "MINUS"])) \(depth > 0 && number(0...3) == 0 ? set(depth - 1, around) : expression(.numbers, depth - 1, around)))"
    }

    mutating func predicate(_ depth: Int, _ around: Around = []) -> String {
        let equals = one(["==", "!=", "=="]), any = one(["", "ANY ", "ALL ", "NONE "])
        func not(_ kinds: [Kind]) -> [Kind] { Kind.allCases.filter { !kinds.contains($0) } }
        switch number(0...(depth > 0 ? 12 : 5)) {
        case 0, 1: return "\(expression(.number, depth, around)) \(one(["==", "!=", "<", ">="])) \(expression(.number, depth - 1, around))"
        case 2: return "\(any)\(expression(one(Kind.allCases), depth, around)) \(equals) nil".replacingOccurrences(of: any.isEmpty ? "\u{0}" : any + "$n", with: "$n")
        case 3:
            let kind = one(Kind.allCases)
            return "\(expression(kind, depth, around)) \(equals) \(expression(kind, depth - 1, around))"
        case 4:
            let (list, item) = one(Self.pairs)
            return "\(expression(item, depth, around)) IN \(expression(list, depth - 1, around))"
        case 5:
            let (list, item) = one(Self.pairs)
            return "\(one(["ANY", "ALL", "NONE"])) \(expression(list, depth, around)) \(equals) \(expression(item, depth - 1, around))"
        case 6: return "NOT (\(predicate(depth - 1, around)))"
        case 7: return "(\(predicate(depth - 1, around)) OR \(predicate(depth - 1, around)))"
        case 8: return "(\(predicate(depth - 1, around)) AND \(predicate(depth - 1, around)))"
        case 9: return "\(set(depth, around)) \(equals) \(set(depth - 1, around))"
        case 10: return one(["\(set(depth, around)).@count \(equals) \(number(0...3))", "\(expression(.number, depth - 1, around)) IN \(set(depth, around))", "\(one(["ANY", "ALL", "NONE"])) \(set(depth, around)) \(equals) \(number(0...3))"])
        case 11:
            let kind = one(Kind.allCases), name = "$y\(around.count)"
            return "((\(name) := \(expression(kind, depth - 1, around))) != nil AND \(predicate(depth - 1, around + [(name, kind)])))"
        default: return "\(expression(one(not([.number, .record])), depth, around)).@count \(equals) \(number(0...3))"
        }
    }
}

// The same with Foundation's collections, or with objects in the place of the records.
private func foundation(_ value: Any) -> Any {
    if let items = value as? [Any] { return NSArray(array: items.map(foundation)) }
    return (value as? [String: Any]).map { NSDictionary(dictionary: $0.mapValues(foundation)) } ?? value
}

private struct Record: PredicateObject { let predicateValues: [String: Any?] }

private func recorded(_ value: Any) -> Any {
    if let items = value as? [Any] { return items.map(recorded) }
    return (value as? [String: Any]).map { Record(predicateValues: $0.mapValues(recorded)) } ?? value
}

// The record with much more in it, and in every record of it.
private func padded(_ value: Any) -> Any {
    if let items = value as? [[String: Any]] { return items.map(padded) }
    if let items = value as? [[[String: Any]]] { return items.map(padded) }
    guard let record = value as? [String: Any] else { return value }
    var made = record.mapValues(padded)
    for i in 0..<14 { made["pad\(i)"] = i == 0 ? String(repeating: "x", count: 600) : i }
    return made
}

// Equal to any other of the same id, whatever else is in it.
/*
Lists, and dictionaries with and without keys that are numbers, inside of each other, and a question about what is in there.

All items of a list are of one kind, so it's known without an evaluation whether a dictionary with such keys has a number as its subscript, or is in one that is read in full. Those are the questions that have to end in an error, and all others have a Mac's answer.
*/
private struct Nested {
    indirect enum Kind {
        case text, list(Kind), named(Kind), numbered(Kind)

        var hasNumbered: Bool {
            switch self {
            case .text: false
            case .numbered: true
            case .list(let kind), .named(let kind): kind.hasNumbered
            }
        }
        // what m is of this, which is a list for a list
        var m: Kind? {
            switch self {
            case .text: nil
            case .named(let kind), .numbered(let kind): kind
            case .list(let kind): kind.m.map { .list($0) }
            }
        }
    }

    var random: Seeded
    /// Whether a number is a key of such a dictionary.
    private(set) var hasKey = false
    /// Whether one is in a dictionary that is read in full, since only the evaluation knows its subscript: for a key, and for a variable that isn't filled in.
    private(set) var isInFull = false, isFilledIn = false

    init(_ random: Seeded) { self.random = random }

    mutating func one<T>(_ items: [T]) -> T { items.randomElement(using: &random)! }

    mutating func kind(_ depth: Int) -> Kind {
        if depth == 0 { return .text }
        let inner = kind(depth - 1)
        return one([.list(inner), .list(inner), .named(inner), .numbered(inner), .numbered(inner)])
    }

    mutating func value(_ kind: Kind) -> Any {
        switch kind {
        case .text: one(["a", "b"])
        case .list(let kind): [value(kind), value(kind)] as [Any]
        case .named(let kind): ["m": value(kind), "x": one(["a", "b"])] as [String: Any]
        case .numbered(let kind): [0: value(kind), 1: value(kind), "m": value(kind), "x": one(["a", "b"])] as NSDictionary
        }
    }

    // A comparison with what steps lead to from this.
    mutating func question(_ start: String, _ kind: Kind, _ steps: Int, _ name: Int = 0) -> String {
        let end = switch kind {
        case .text: "== '\(one(["a", "b"]))'"
        case .list(.named), .list(.numbered): one(["!= nil", ".@count == 2", "[SIZE] == 2", ".x != nil"])
        case .list: one(["!= nil", ".@count == 2", "[SIZE] == 2"])
        case .named, .numbered: one(["!= nil", ".@count > 3", "[SIZE] == 2", ".x == 'a'", "['x'] == 'b'", ".m != nil"])
        }
        func ended() -> String { end.hasPrefix(".") || end.hasPrefix("[") ? "(\(start))\(end)" : "\(start) \(end)" }
        if steps == 0 { return ended() }
        let number = one(["0", "1", "1 - 1", "n & 1", "$i", "n"]), step = one([0, 0, 0, 1, 2])
        if step == 1, let m = kind.m { return question("\(start.hasPrefix("(") || !start.contains("[") ? start : "(\(start))").m", m, steps - 1, name) }
        switch kind {
        case .text: return ended()
        case .list(let item):
            if step == 2 { return "SUBQUERY(\(start), $x\(name), \(question("$x\(name)", item, steps - 1, name + 1))).@count == \(one([0, 1, 2]))" }
            return question("(\(start))[\(number)]", item, steps - 1, name)
        case .named(let inner):
            // it has no such key
            isInFull = isInFull || number == "n" && inner.hasNumbered
            isFilledIn = isFilledIn || number == "$i" && inner.hasNumbered
            return "(\(start))[\(number)] == nil"
        case .numbered(let inner):
            hasKey = true
            return question("(\(start))[\(number)]", inner, steps - 1, name)
        }
    }
}

private final class Twin: NSObject, PredicateObject {
    let id: Int
    let predicateValues: [String: Any?]
    init(_ id: Int, _ values: [String: Any?]) { (self.id, predicateValues) = (id, values) }
    override func isEqual(_ object: Any?) -> Bool { (object as? Twin)?.id == id }
    override var hash: Int { id }
    #if canImport(ObjectiveC)
    override func value(forKey key: String) -> Any? { predicateValues[key] ?? nil }
    #endif
}

private let keysAreNoStrings = "the keys of a dictionary have to be strings"

private struct Seeded: RandomNumberGenerator {
    var state: UInt64
    mutating func next() -> UInt64 {
        state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
        return state ^ (state >> 29)
    }
}

// An answer of each call, with the predicate that it is asked of for each kind of call: a small object, a large one and the small one again, all of them at once, and the same with the variables filled in.
private func everyAnswer(_ format: String, _ objects: [Any], _ variables: [String: Any]) throws -> [(call: String, answer: Asked)] { try everyAnswer({ try CompiledPredicate(format: format) }, objects, variables) }

private func everyAnswer(_ made: () throws -> CompiledPredicate, _ objects: [Any], _ variables: [String: Any]) throws -> [(call: String, answer: Asked)] {
    func asked(_ evaluation: () throws -> CompiledPredicate.Evaluation) throws -> Asked {
        do { return Asked(try evaluation()) } catch let e as CompiledPredicate.ValueError { return Asked(e) }
    }
    let p = try made(), q = try made(), other = try CompiledPredicate(format: "n == 1")
    var all: [(String, Asked)] = []
    for (i, object) in objects.enumerated() { all.append(("evaluate \(i)", try asked { try p.evaluateDetailed(with: object, substitutionVariables: variables) })) }
    for i in objects.indices { all.append(("evaluateMany \(i)", try asked { try q.evaluateMany(objects, substitutionVariables: variables)[i] })) }
    for (i, object) in objects.enumerated() { all.append(("evaluateAll \(i)", try asked { try CompiledPredicate.evaluateAll([other, q], with: object, substitutionVariables: variables)[1] })) }
    guard let filled = try? p.withSubstitutionVariables(variables) else { return all }
    for (i, object) in objects.enumerated() { all.append(("filled \(i)", try asked { try filled.evaluateDetailed(with: object) })) }
    return all
}

@Test func whatIsReadHasTheAnswerOfAllOfIt() throws {
    var predicates = Predicates(random: Seeded(state: 5))
    var (asked, isTrue, failed, refused, ofTwins, ofLists, noKeys) = (0, 0, 0, 0, 0, 0, 0)
    for turn in 0..<1200 {
        // everything of the objects is read with an assignment
        let twins = predicates.twins(), others = predicates.twins(), count = predicates.ofTwins()
        let q = try CompiledPredicate(format: count), whole2 = try CompiledPredicate(format: "(\(count)) AND ($everything := 1) == 1").appleResult(with: twins, substitutionVariables: others)
        for i in 0..<3 { #expect(try q.appleResult(with: i == 1 ? padded(twins) : twins, substitutionVariables: others) == whole2, "\(count), \(i)") }
        ofTwins += whole2 ? 1 : 0
        #if canImport(ObjectiveC)
        #expect(NSPredicate(format: count).evaluate(with: twins, substitutionVariables: others) == whole2, "\(count)")
        #endif

        var nested = Nested(Seeded(state: UInt64(turn)))
        let kind = nested.kind(1 + turn % 5), value = nested.value(kind), start = turn % 2 == 0 ? "v" : "$v", question = nested.question(start, kind, 1 + turn % 4)
        let holder: [String: Any] = ["v": value, "n": turn % 2], given: [String: Any] = ["v": value, "i": turn / 2 % 2]
        #if canImport(ObjectiveC)
        let right: Bool? = NSPredicate(format: question).evaluate(with: holder, substitutionVariables: given)
        #else
        let right: Bool? = nil
        #endif
        // a value for good is a part of the predicate, which has no such keys at all
        for (call, answer) in try everyAnswer(question, [holder, holder.merging(["pad": String(repeating: "x", count: 600)]) { $1 }, holder], given) where !(call.hasPrefix("filled") && start == "$v") {
            // a variable that is filled in is a number
            let isError = nested.hasKey || nested.isInFull || nested.isFilledIn && !call.hasPrefix("filled")
            #expect(isError ? answer.error?.contains(keysAreNoStrings) == true : answer.error == nil && (right == nil || answer.result == right), "\(question), \(call): \(answer), \(value)")
        }
        (ofLists, noKeys) = (ofLists + (nested.hasKey || nested.isInFull || nested.isFilledIn || !kind.hasNumbered ? 0 : 1), noKeys + (nested.hasKey ? 1 : 0))

        let format = turn % 3 == 0 ? predicates.ofFunction() : predicates.predicate(3)
        var object = predicates.record(2), variables = predicates.variables()
        guard let p = try? CompiledPredicate(format: format) else {
            // some functions have to have the right number of arguments to be parsed
            if !Predicates.functions.contains(where: { format.contains($0 + "(") || format.contains("'\($0)'") }) { Issue.record("\(format)") }
            continue
        }
        if ["(m)", "($m)", "(d.m)"].contains(where: format.contains) {
            // the library has no such keys, so what needs one is an error, and what has an answer has that of a list
            let list = try whole(p, Predicates.asList(object), variables.mapValues(Predicates.asList))
            for (call, answer) in try everyAnswer(format, [object, padded(object), object], variables) {
                if answer.error?.contains(keysAreNoStrings) == true { refused += 1 } else { #expect(answer.result == list.result, "\(format), \(call): \(answer), not \(list)") }
            }
            continue
        }
        (object, variables) = (Predicates.asList(object) as! [String: Any], variables.mapValues(Predicates.asList))
        let large = padded(object), hasFunction = Predicates.functions.contains { format.contains($0 + "(") || format.contains("'\($0)'") && !$0.hasPrefix("valueForKey") }
        let small = try whole(p, object, variables), expected = [small, try whole(p, large, variables), small]
        let wrong = try different(format, [object, large, object], variables, expected)
        #expect(wrong == [], "\(object) \(variables)")
        #expect(try different(format, [foundation(object), foundation(large), foundation(object)], variables.mapValues(foundation), expected) == [], "\(object) \(variables)")
        #expect(try different(format, [recorded(object), recorded(large), recorded(object)], variables.mapValues(recorded), expected, areObjects: true) == [], "\(object) \(variables)")
        (asked, isTrue, failed) = (asked + 1, isTrue + (small.result == true ? 1 : 0), failed + (small.error == nil ? 0 : 1))
        // a value for good is a part of the predicate, with everything that is in it
        let filled = try p.withSubstitutionVariables(variables)
        #expect(try filled.evaluateDetailed(with: object).result == small.result, "\(format)")
        #if canImport(ObjectiveC)
        // those raise an exception for a null on a Mac
        if small.error != nil || hasFunction || ["@max", "@min", "@sum"].contains(where: format.contains) { continue }
        let theirs = NSPredicate(format: format)
        for (given, answer) in zip([object, large], expected) { #expect(theirs.evaluate(with: given, substitutionVariables: variables) == answer.result, "\(format)") }
        // the keys of a dictionary have another order there
        #expect(filled.predicateFormat.sorted() == theirs.withSubstitutionVariables(variables).predicateFormat.sorted(), "\(filled)")
        #endif
    }
    #expect(asked > 500 && isTrue > asked / 5 && failed > asked / 20 && failed < asked / 2 && refused > 100 && ofTwins > 100 && ofLists > 200 && noKeys > 200, "\(asked), \(isTrue), \(failed), \(refused), \(ofTwins), \(ofLists), \(noKeys)")
}

// The first value of a dictionary, and all of them, are of keys that the predicate doesn't name.
@Test func theValuesOfADictionaryAreRead() throws {
    let object: [String: Any] = ["d": ["k": ["name": "a", "n": 1]], "e": ["k": 7], "l": [["d": ["x": 1]], ["d": ["y": 1]]], "ll": [["k": 7], ["j": 7]]]
    let formats = [
        "d[FIRST] != nil", "d[LAST].name == 'a'", "$d[FIRST].n == 1", "$e[LAST] == 7", "ll[0][FIRST] == 7", "ll[LAST][LAST] == 7",
        "ANY $e.@allObjects == 7", "$d.@allKeys == {'k'}", "ll.@unionOfObjects.k == {7}",
        "FUNCTION(e, 'allValues') == {7}", "FUNCTION($e, 'allKeys') == {'k'}", "FUNCTION(d, 'allValues').name == {'a'}", "FUNCTION(e, 'description') CONTAINS 'k = 7'", "CAST($e, 'NSString') CONTAINS 'k = 7'", "e.@description CONTAINS 'k'", "l.@distinctUnionOfArrays.d == {'x', 'y'}",
    ]
    for format in formats {
        let p = try CompiledPredicate(format: format), all = try whole(p, object, object), large = padded(object), ofLarge = try whole(p, large, object)
        #expect(all.result == true, "\(format): \(all)")
        for (call, answer) in try everyAnswer(format, [object, large, object], object) {
            let expected = call.hasSuffix(" 1") ? ofLarge : all
            #expect(answer.result == expected.result && answer.error == expected.error, "\(format), \(call): \(answer), not \(expected)")
        }
        #if canImport(ObjectiveC)
        #expect(NSPredicate(format: format).evaluate(with: object, substitutionVariables: object), "\(format)")
        #endif
    }
}
