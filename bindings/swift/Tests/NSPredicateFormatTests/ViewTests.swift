// What a predicate is made of: CompiledPredicate.Node and CompiledPredicate.Expression, taken apart and put together.
import Foundation
import Testing

@testable import _NSPredicateFormatCore

private typealias Code = CompiledPredicate.Error.Code
private typealias Node = CompiledPredicate.Node
private typealias Expression = CompiledPredicate.Expression

private func parsed(_ format: String, _ arguments: Any?..., release: String? = nil) throws -> CompiledPredicate { try CompiledPredicate(format: format, argumentArray: arguments, release: release) }
private func equal(_ left: Expression, _ right: Expression, _ type: CompiledPredicate.Comparison.Operator = .equalTo) -> Node { .comparison(.init(leftExpression: left, rightExpression: right, type: type)) }
private func both(_ all: Node...) -> Node { .compound(.init(andPredicateWithSubpredicates: all)) }

private func refused(_ code: Code, _ body: () throws -> Any?) {
    do {
        let made = try body()
        Issue.record("it gave \(String(describing: made)) and not \(code.rawValue)")
    } catch let e as CompiledPredicate.Error {
        #expect(e.code == code)
    } catch {
        Issue.record(error)
    }
}

private func read(_ text: String) throws -> Tree {
    try Array(text.utf8).withUnsafeBufferPointer {
        var json = JSONReader($0)
        return try Tree.read(&json)
    }
}

private func text(_ tree: Tree) throws -> String { String(decoding: try tree.view(), as: UTF8.self) }

@Test func theSamePredicateFromAFormatAndFromParts() throws {
    let p = try parsed("age >= 18 AND name BEGINSWITH[c] 'a'")
    let node = both(
        equal(.keyPath("age"), .constantValue(18), .greaterThanOrEqualTo),
        .comparison(.init(leftExpression: .keyPath("name"), rightExpression: .constantValue("a"), modifier: .direct, type: .beginsWith, options: .caseInsensitive))
    )
    #expect(p.node == node && p.node.hashValue == node.hashValue)
    let q = try CompiledPredicate(node: node)
    #expect(q.node == node)
    for object in [["age": 20, "name": "Anna"], ["age": 17, "name": "Anna"], ["age": 20, "name": "Bo"]] as [[String: Any]] {
        #expect(try q.evaluate(with: object) == p.evaluate(with: object))
    }
    #expect(q.isEqual(to: p) && q.hasSameTree(as: p) && q != p && p != q)
    #expect(q.description == p.description)
}

@Test func everyPartOfAFormat() throws {
    let p = try parsed("NONE a.b[0] IN[cd] {$x, SELF, SUBQUERY(l, $y, $y.k == uppercase:('a'))}")
    guard case .compound(let not) = p.node, not.compoundPredicateType == .not, case .comparison(let inner) = not.subpredicates.first else { throw Missing() }
    #expect(inner.comparisonPredicateModifier == .any && inner.options == [.caseInsensitive, .diacriticInsensitive] && inner.predicateOperatorType == .in)
    guard case .function(let left) = inner.leftExpression, case .function(let at) = left.arguments.first else { throw Missing() }
    #expect(left.function == "valueForKeyPath:" && left.operand == .keyPath("a") && at.arguments == [.keyPath("b"), .constantValue(0)])
    guard case .aggregate(let list) = inner.rightExpression, list.collection.count == 3, case .subquery(let subquery) = list.collection[2] else { throw Missing() }
    #expect(Array(list.collection.prefix(2)) == [.variable("x"), .evaluatedObject])
    #expect(subquery.collection == .keyPath("l") && subquery.variable == "y")
    guard case .comparison(let compared) = subquery.predicate, case .function(let key) = compared.leftExpression, case .function(let upper) = compared.rightExpression else { throw Missing() }
    #expect(key.arguments == [.unnamed(className: "NSKeyPathSpecifierExpression", expressionType: .init(rawValue: 10), text: "k")])
    #expect(key.arguments[0].expressionType.rawValue == 10 && key.operand?.expressionType == .variable)
    #expect(upper.function == "uppercase:" && upper.operand == nil)
    #expect(try CompiledPredicate(node: p.node).isEqual(to: p))
    #expect(try parsed("TRUEPREDICATE").node == .constant(true))
}

private struct Missing: Error {}

@Test func partsInAnotherOrderAndOneInTwoPlaces() throws {
    guard case .compound(let all) = try parsed("(a == 1 OR b == 2) AND (c == 3 OR d == 4)").node, case .compound(let first) = all.subpredicates[0] else { throw Missing() }
    let second = all.subpredicates[1]
    let q = try CompiledPredicate(node: .compound(.init(orPredicateWithSubpredicates: [second, first.subpredicates[1], second])))
    #expect(q.canonicalFormat.format == "(c == 3 OR d == 4) OR b == 2 OR (c == 3 OR d == 4)")
    #expect(try [[0, 0], [2, 0], [0, 3]].map { try q.evaluate(with: ["a": 0, "b": $0[0], "c": $0[1], "d": 0]) } == [false, true, true])
}

@Test func everyConstructor() throws {
    let items: Expression = .aggregate([.constantValue(1), .keyPath("b"), .variable("v")])
    let above: Expression = .subquery(.init(items, usingIteratorVariable: "x", predicate: equal(.variable("x"), .constantValue(1), .greaterThan)))
    let two: Expression = .function(.init("add:to:", arguments: [.constantValue(1), .constantValue(1)]))
    let p = try CompiledPredicate(node: equal(.function(.init("count:", arguments: [above])), two))
    #expect(p.description == "count:(SUBQUERY({1, b, $v}, $x, $x > 1)) == 1 + 1")
    #expect(try p.evaluate(with: ["b": 2], substitutionVariables: ["v": 3]))
    let length: Expression = .function(.init(.variable("v"), selectorName: "valueForKeyPath:", arguments: [.constantValue("a.length")]))
    #expect(try CompiledPredicate(node: equal(length, .constantValue(3))).evaluate(with: nil, substitutionVariables: ["v": ["a": "abc"]]))
    let (a, yes) = (Expression.keyPath("a"), Node.constant(true))
    let sets: [Expression] = [.unionSet(.init(a, with: items)), .intersectSet(.init(a, with: items)), .minusSet(.init(a, with: items))]
    for (e, count) in zip(sets, [4, 1, 1]) {
        let counted = try CompiledPredicate(node: equal(.function(.init("count:", arguments: [e])), .constantValue(try CompiledPredicate.Constant(count))))
        #expect(try counted.evaluate(with: ["a": [1, 5] as Set, "b": 2], substitutionVariables: ["v": 3]), "\(e)")
    }
    let either: Expression = .conditional(.init(yes, trueExpression: a, falseExpression: items))
    #expect(try CompiledPredicate(node: equal(either, .constantValue(3))).evaluate(with: ["a": 3]))
    #expect(try CompiledPredicate(node: equal(.anyKey, a)).predicateFormat == "ANYKEY == a")
    // one that only a format makes
    let assignment: Expression = .unnamed(className: "NSVariableAssignmentExpression", expressionType: .init(rawValue: 12), text: "$x := 1")
    refused(.viewNotModelled) { try CompiledPredicate(node: equal(assignment, a)) }
    guard case .minusSet(let set) = sets[2], case .conditional(let conditional) = either else { throw Missing() }
    #expect(set.left == a && set.right == items && conditional.predicate == yes && conditional.true == a && conditional.false == items)
}

@Test func compoundsThatNoFormatHas() throws {
    let one = equal(.keyPath("a"), .constantValue(1))
    #expect(try [both(), .compound(.init(orPredicateWithSubpredicates: [])), both(one)].map { try CompiledPredicate(node: $0).evaluate(with: ["a": 1]) } == [true, false, true])
    let p = try CompiledPredicate(node: both(.compound(.init(orPredicateWithSubpredicates: []))), release: "27.3")
    #expect(p.canonicalFormat.format == "FALSEPREDICATE" && p.canonicalWarnings.map(\.code) == [.canonicalApproximate] && p.warnings.isEmpty)
    #expect(try parsed("a == 1").canonicalWarnings.isEmpty)
    #expect(try p.withRelease("12.7.6").warnings.map(\.code) == [])
    refused(.notWithoutPredicate) { try CompiledPredicate(node: .compound(.init(type: .not, subpredicates: []))) }
    // a NOT of several answers for the first
    let several = try CompiledPredicate(node: .compound(.init(type: .not, subpredicates: [equal(.keyPath("a"), .constantValue(2)), one])))
    #expect(try several.evaluate(with: ["a": 1]) && several.warnings.map(\.code) == [.notIgnoresPredicates])
    #expect(several.canonicalFormat.format == "NOT a == 2" && several.canonicalWarnings.map(\.code) == [.canonicalApproximate])
    refused(.constructorUnavailable) { try CompiledPredicate(node: equal(.keyPath("a"), .constantValue("b"), .contains), release: "10.4.11") }
    refused(.operatorTypeUnknown) { try CompiledPredicate(node: equal(.keyPath("a"), .constantValue(1), .init(rawValue: 77))) }
    refused(.viewInvalid) { try CompiledPredicate(node: equal(.function(.init("nonsense:", arguments: [.keyPath("a")])), .constantValue(1))) }
}

@Test func constants() throws {
    let values: [CompiledPredicate.Constant] = [1, 1.0, true, "1", nil, .init(tokens: [.init(real: .nan)]), -0.0, 0.0, 0, [1], [1.0], ["a": 1], ["a": 1.0], [], [:], 9_007_199_254_740_993, 9_007_199_254_740_992, try .init(Data([49])), try .init(Date(timeIntervalSinceReferenceDate: 0)), "é", "e\u{301}"]
    #expect(Set(values).count == values.count)
    #expect(Set(values.map(Expression.constantValue)).count == values.count)
    for (i, a) in values.enumerated() { for (j, b) in values.enumerated() { #expect((Expression.constantValue(a) == .constantValue(b)) == (i == j), "\(a) \(b)") } }
    #expect(Expression.keyPath("é") != .keyPath("e\u{301}") && Expression.keyPath("a") != .variable("a"))
    #expect(try CompiledPredicate.Constant(-Double.nan) == CompiledPredicate.Constant(Double(nan: 5, signaling: false)))
    #expect(try CompiledPredicate.Constant(["b": 1, "": 2, "a": [1.5, nil]] as [String: Any?]) == ["": 2, "a": [1.5, nil], "b": 1])
    let nested = try CompiledPredicate.Constant([1, ["x": Date(timeIntervalSinceReferenceDate: 0.5), "y": ["z": nil]] as [String: Any?], "s"] as [Any]).value as? [Any?]
    #expect(nested?.count == 3 && nested?[0] as? Int == 1 && nested?[2] as? String == "s")
    let inner = nested?[1] as? [String: Any?]
    #expect(inner?["x"] as? Date == Date(timeIntervalSinceReferenceDate: 0.5) && inner?["y"] as? [String: Int?] == ["z": nil])
    #expect(throws: CompiledPredicate.ValueError.self) { try CompiledPredicate.Constant(UInt64.max) }
    // whole numbers past 2^53 stay as they are
    let p = try CompiledPredicate(node: equal(.keyPath("a"), .constantValue(9_007_199_254_740_993)))
    #expect(try [9_007_199_254_740_993, 9_007_199_254_740_992].map { try p.evaluate(with: ["a": $0]) } == [true, false])
}

// The digits of a real are the library's, or a view wouldn't be written the same.
@Test func realsAreWrittenAsTheLibraryWritesThem() throws {
    var reals = [0.1, 1e-6, 9.99e-7, 1e-7, 1.5e-7, 1e15, 1e16, 1.5e16, 123456789012345680, 1e20, 9.999999999999999e20, 1e21, 1.25e21, .leastNonzeroMagnitude, .greatestFiniteMagnitude, .pi, 100, -2.5, 0.00012, -0.0, 0, .infinity, -.infinity, .nan, 4]
    var generator = SystemRandomNumberGenerator()
    reals += (0..<2000).map { _ in Double(bitPattern: generator.next()) }
    let p = try CompiledPredicate(format: "a IN %@", argumentArray: [reals])
    // the encoding has the list that the library wrote
    let node = try text(p.node.tree)
    let list = node[node.range(of: "{\"constant_value\":{\"constant_value\":")!.upperBound..<node.range(of: "}},{\"comparison\"")!.lowerBound]
    #expect(list.hasPrefix("[") && p.json.contains(list))
}

@Test func equalityOfBuiltPredicates() throws {
    let node = equal(.keyPath("a"), .constantValue(1))
    let a = try CompiledPredicate(node: node)
    func same(_ x: CompiledPredicate, _ y: CompiledPredicate) { #expect(x == y && y == x && x.hashValue == y.hashValue) }
    func different(_ x: CompiledPredicate, _ y: CompiledPredicate) { #expect(x != y && y != x) }
    same(a, try CompiledPredicate(node: node))
    same(a, try CompiledPredicate(json: a.json))
    same(a, try CompiledPredicate(node: node, release: ""))
    same(a, try a.withRelease(nil))
    let real = try CompiledPredicate(node: equal(.keyPath("a"), .constantValue(1.0)))
    different(a, real)
    #expect(a.isEqual(to: real))
    let old = try CompiledPredicate(node: node, release: "10.9")
    same(old, try CompiledPredicate(json: old.json))
    same(old, try a.withRelease("10.9"))
    #expect(try CompiledPredicate(json: old.json).node == node)
    different(a, old)
    // the release is as it was given, whatever it is found to be
    different(old, try CompiledPredicate(node: node, release: old.release))
    // one with a format is another, whichever way it is made
    let p = try parsed("a == 1")
    different(a, p)
    different(a, try p.withSubstitutionVariables([:]))
    same(try CompiledPredicate(node: both(p.node)), try CompiledPredicate(node: both(a.node)))
    #expect(try !CompiledPredicate(node: both(both(node, node), node)).isEqual(to: parsed("(a == 1 AND a == 1) AND a == 1")))
    #expect(try CompiledPredicate(node: both(node, node, node)).isEqual(to: parsed("a == 1 AND a == 1 AND a == 1")))
    // a format that looks like the encoding of one without
    let odd = try parsed("a == ',\"source\":null,'")
    different(odd, try CompiledPredicate(node: odd.node))
}

@Test func substitutionInBuiltPredicates() throws {
    let p = try CompiledPredicate(node: equal(.function(.init("from:subtract:", arguments: [.constantValue(0), .variable("v")])), .keyPath("a"))).withSubstitutionVariables(["v": 5])
    let expected = equal(.function(.init("from:subtract:", arguments: [.constantValue(0), .constantValue(5)])), .keyPath("a"))
    #expect(try p.node == expected && p == CompiledPredicate(node: expected))
    #expect(try p.evaluate(with: ["a": -5]) && parsed("-$v == a").withSubstitutionVariables(["v": 5]).node == expected)
}

private func deep(_ levels: Int) -> Node {
    var node = equal(.keyPath("a"), .constantValue(1))
    for _ in 0..<levels { node = .compound(.init(notPredicateWithSubpredicate: node)) }
    return node
}

private func wide(_ constant: CompiledPredicate.Constant) -> Node {
    var node = equal(.keyPath("a"), .constantValue(constant))
    for _ in 0..<60 { node = both(node, node) }
    return node
}

// With the 512 KB of stack that Swift's concurrent code has on Apple's platforms.
@Test func deepAndWideNodes() async throws {
    try await onThread(stackSize: 512 << 10) {
        var wrong: [String] = []
        let (one, other) = (deep(100_000), deep(100_000))
        if one != other || one.hashValue != other.hashValue || one == deep(99_999) { wrong.append("equality of deep ones") }
        if one.tree.asApple != other.tree { wrong.append("asApple of a deep one") }
        if !one.description.hasSuffix("...") { wrong.append("description") }
        var expression = Expression.keyPath("a")
        for _ in 0..<100_000 { expression = .aggregate([expression, .function(.init("abs:", arguments: [expression]))]) }
        let again = try deep(50_000).tree.view().withUnsafeBufferPointer { bytes in
            var json = JSONReader(bytes)
            return try Tree.read(&json)
        }
        if again != deep(50_000).tree { wrong.append("a deep view") }
        if wide(1) != wide(1) || wide(1) == wide(2) || wide(1).hashValue != wide(1).hashValue { wrong.append("equality of wide ones") }
        if wide(1.0).tree.asApple != wide(1).tree { wrong.append("asApple of a wide one") }
        for (node, code) in [(one, Code.nestingTooDeep), (wide(1), .compiledTooLarge)] {
            do {
                _ = try CompiledPredicate(node: node)
                wrong.append("no \(code)")
            } catch let e as CompiledPredicate.Error where e.code == code {}
        }
        return wrong
    }
}

@Test func nodesOnManyThreads() async throws {
    let p = try parsed("a.b == 1 AND NOT c IN {1, 2, $x}")
    let expected = try parsed("a.b == 1 AND NOT c IN {1, 2, $x}").node
    await withTaskGroup(of: Bool.self) { group in
        for _ in 0..<100 { group.addTask { p.node == expected && p.node.hashValue == expected.hashValue } }
        for await right in group { #expect(right) }
    }
}

@Test func viewsThatNobodyWrote() throws {
    let key = #"{"key_path":{"key_path":"a"}}"#
    func not(_ i: String) -> String { #"{"compound":{"compound_predicate_type":0,"subpredicates":[\#(i)]}}"# }
    func compared(_ a: String, _ b: String) -> String { #"{"comparison":{"left_expression":\#(a),"right_expression":\#(b),"comparison_predicate_modifier":0,"predicate_operator_type":4,"options":0}}"# }
    func view(_ nodes: String..., root: String) -> String { #"{"nodes":[\#(nodes.joined(separator: ","))],"root":\#(root)}"# }
    #expect(try text(read(view(key, key, compared("0", "1"), root: "2"))) == view(key, key, compared("0", "1"), root: "2"))
    let long = String(repeating: "[", count: 100_000)
    func constant(_ value: String) -> String { view(#"{"constant_value":{"constant_value":\#(value)}}"#, root: "0") }
    for wrong in [
        "", "{", "[]", "null", #"{"nodes":[],"root":0}"#,
        // itself, a later one, one that isn't there, two parents, one of the other kind
        view(not("0"), root: "0"), view(not("1"), not("0"), root: "1"), view(not("7"), root: "0"), view(not("-1"), root: "0"),
        view(key, compared("0", "0"), root: "1"), view(key, not("0"), root: "1"), view(#"{"constant":{"value":true}}"#, key, compared("0", "1"), root: "2"),
        view(#"{"constant":{"value":true}}"#, not("0,0"), root: "1"),
        // a root that isn't last or isn't there, and a node that is in none
        view(key, key, root: "0"), view(key, key, root: "1"), view(key, root: "1"), view(key, root: "-1"), view(key, root: "99999999999999999999"),
        view(#"{"nonsense":{}}"#, root: "0"), view(#"{"key_path":{}}"#, root: "0"), view(#"{"key_path":{"key_path":1}}"#, root: "0"), view(#"{"key_path":{"key_path":"a","b":1}}"#, root: "0"),
        view(#"{"function":{"function":"now","operand":0,"arguments":[]}}"#, root: "0"),
        constant(long), constant(long + String(repeating: "]", count: 100_000)), constant("[1,]"), constant("[1"), constant("1.5"), constant("1e3"), constant("9223372036854775808"), constant("01"), constant(""),
        constant(#"{"real":"x"}"#), constant(#"{"real":"nan"}"#), constant(#"{"real":1}"#), constant(#"{"date":"2001"}"#), constant(#"{"date":"2001-01-01T00:00:00.Z"}"#), constant(#"{"data":"?"}"#), constant(#"{"other":"x"}"#),
        constant(#"{"dictionary":{"a":1,"a":2}}"#), constant(#"{"dictionary":{"a"}}"#), constant(#"{"dictionary":{"a":1,}}"#), constant(#"{"dictionary":{"a":[}}"#),
        constant(#""\ud800""#), constant(#""\udc00""#), constant(#""\ud800\ud800""#), constant(#""\x""#), constant(#""\u12""#), constant(#"""#), constant("\"\u{1}\""), constant(#""\"#),
    ] {
        refused(.viewInvalid) { try read(wrong) }
    }
    let invalid = Array(#"{"nodes":[{"key_path":{"key_path":""#.utf8) + [0xC3, 0x28] + Array(#""}}],"root":0}"#.utf8)
    invalid.withUnsafeBufferPointer { bytes in
        refused(.viewInvalid) {
            var json = JSONReader(bytes)
            return try Tree.read(&json)
        }
    }
    // a wide one, and a deep one, are read, and the deep one is refused when a predicate is to be made of it
    let many = Node(tree: try read(view(Array(repeating: #"{"constant":{"value":true}}"#, count: 200_000).joined(separator: ","), not((0..<200_000).map(String.init).joined(separator: ",")), root: "200000")))
    #expect(try CompiledPredicate(node: many).warnings.map(\.code) == [.notIgnoresPredicates])
    let levels = Node(tree: try read(view(#"{"constant":{"value":true}}"#, (0..<100_000).map { not(String($0)) }.joined(separator: ","), root: "100000")))
    refused(.nestingTooDeep) { try CompiledPredicate(node: levels) }
}

// Every view of the fixtures is read, written again as it was, hashed, and compared with itself read again and with the one before it.
@Test func everyViewOfTheFixtures() throws {
    struct Fixture: Decodable { let id, request, response: String; let hash: String? }
    struct Inner: Decodable { let request: String }
    let root = (0..<5).reduce(URL(fileURLWithPath: #filePath)) { url, _ in url.deletingLastPathComponent() }
    var kinds: Set<Kind> = []
    var views = 0
    var before: Tree?
    for line in try Data(contentsOf: root.appendingPathComponent("spec/foundation/nspredicate/fixtures/view.ndjson")).split(separator: UInt8(ascii: "\n")) {
        let fixture = try JSONDecoder().decode(Fixture.self, from: Data(line))
        guard let hash = fixture.hash else { continue }
        let holder = fixture.response.hasPrefix("{\"view\":") ? fixture.response : try JSONDecoder().decode(Inner.self, from: Data(fixture.request.utf8)).request
        let given = String(holder.utf8.dropFirst("{\"view\":".utf8.count))!
        let (one, again) = (try read(given), try read(given))
        if !given.utf8.starts(with: try one.view()) { Issue.record("\(fixture.id): \(try text(one))") }
        if String(one.hash, radix: 16) != String(hash.drop { $0 == "0" }) { Issue.record("\(fixture.id): the hash is \(String(one.hash, radix: 16))") }
        if one != again { Issue.record("\(fixture.id) isn't equal to itself") }
        if let before, before == one, try before.view() != one.view() { Issue.record("\(fixture.id) is equal to the one before it") }
        before = one
        // through the public types and back
        let through = one.kind.isPredicate ? Node(tree: one).tree : Expression(tree: one).tree
        if through != one { Issue.record("\(fixture.id): \(through)") }
        kinds.formUnion(Kind.allCases.filter { given.contains("{\"\($0.name)\":{") })
        views += 1
    }
    #expect(views > 1300)
    #expect(kinds == Set(Kind.allCases))
}

@Test func expressionsFromAFormat() throws {
    let object: [String: Any] = ["a": ["b": 2], "l": [1, 2, 3]]
    let e = try Expression(format: "%K + %@", "a.b", 1)
    #expect(e == .function(.init("add:to:", arguments: [.keyPath("a.b"), .constantValue(1)])))
    #expect(try Expression(format: "(1)") == .constantValue(1))
    #expect(try CompiledPredicate(node: equal(e, .constantValue(3))).evaluate(with: object))
    func value(_ format: String, _ context: [String: Any?] = [:]) throws -> Any? { try Expression(format: format).expressionValue(with: object, context: context) }
    #expect(try value("a.b + 1") as? Int == 3)
    #expect(try value("a") as? [String: Int] == ["b": 2])
    #expect(try value("missing") == nil && value("YES") as? Bool == true && value("4 / 2.0") as? Double == 2)
    #expect(try value("SUBQUERY(l, $x, $x > $least)", ["least": 1]) as? [Int] == [2, 3])
    #expect(try value("9223372036854775807") as? Int == Int.max)
    let now = Date(timeIntervalSinceReferenceDate: 5)
    #expect(try Expression(format: "now()").expressionValue(with: nil, now: now) as? Date == now)
    #expect(try value("now()") is Date)
    #expect(try Expression(format: "CAST(1, 'NSString')", release: "10.4").expressionValue(with: nil, release: "10.4") as? String == "1")
    refused(.releaseDoesntParse) { try Expression(format: "uppercase:('a')", release: "10.4") }
    refused(.notAnExpression) { try Expression(format: "a == 1") }
    refused(.expectedValue) { try Expression(format: "") }
    refused(.variableNotBound) { try value("$v") }
    refused(.viewInvalid) { try Expression.function(.init("no:", arguments: [])).expressionValue(with: nil) }
    #expect(throws: CompiledPredicate.ValueError.self) { try value("$v", ["v": UUID()]) }
}

@Test func nodesAsText() throws {
    #expect(try parsed("a == 1 AND NOT 'x' IN {b, nil}").node.description == #"compound(1, [comparison(keyPath("a"), constantValue(1), 0, 4, 0), compound(0, [comparison(constantValue("x"), aggregate([keyPath("b"), constantValue(nil)]), 0, 10, 0)])])"#)
    #expect(Expression.evaluatedObject.description == "evaluatedObject")
}

// Everything else in an object or in the variables can be of any type.
@Test func whatAPredicateReads() throws {
    for (format, whole, keys, variables) in [
        ("a.b.c == 1 AND 'x' == $v", false, ["a.b.c", "a"], ["v"]),
        ("TRUEPREDICATE OR 1 + 1 == 2", false, [], []),
        ("SELF == 1", true, [], []), ("ANY SELF.a == $v[b]", false, ["a", "b"], ["v"]), ("@count == 1", true, [], []), ("a.@count == 1", false, ["a.@count", "a"], []),
        ("SUBQUERY(l, $x, $x.k == n AND $y == 1).@count == 1", false, ["l", "n"], ["y"]), ("SUBQUERY($x, $x, $x == 1).@count == 1", false, [], ["x"]),
        ("count:(l) == now()", false, ["l"], []), ("sum:({a, b}) == 1", false, ["a", "b"], []),
    ] as [(String, Bool, Set<String>, Set<String>)] {
        let reads = try parsed(format).tree.reads
        #expect(reads.wholeObject == whole && reads.keys == keys && reads.variables == variables, "\(format): \(reads)")
    }
    let p = try parsed("a.b == $v")
    let object: [String: Any] = ["a": ["b": 1], "u": UUID()]
    #expect(try p.evaluate(with: object, substitutionVariables: ["v": 1, "w": UUID()]) && p.evaluateMany([object, object], substitutionVariables: ["v": 1, "w": UUID()]).map(\.result) == [true, true])
    #expect(try CompiledPredicate.evaluateAll([p, parsed("a.b == 1")], with: object, substitutionVariables: ["v": 1, "w": UUID()]).map(\.result) == [true, true])
    #expect(try p.withSubstitutionVariables(["v": 1, "w": UUID()]).evaluate(with: object) && Expression.keyPath("a.b").expressionValue(with: object, context: ["w": UUID()]) as? Int == 1)
    func message(_ body: () throws -> Any?) -> String { do { _ = try body() } catch { return "\(error)" }; return "" }
    #expect(message { try p.evaluate(with: ["a": UUID()], substitutionVariables: ["v": 1]) }.hasPrefix("key a: a value of type UUID"))
    #expect(message { try p.evaluate(with: object, substitutionVariables: ["v": UUID()]) }.hasPrefix("variable $v: a value of type UUID"))
    #expect(message { try p.evaluateMany([object, ["a": UUID()]], substitutionVariables: ["v": 1]) }.hasPrefix("object 1: key a: a value of type UUID"))
    #expect(message { try CompiledPredicate.evaluateAll([p, parsed("u == 1")], with: object) }.hasPrefix("key u: a value of type UUID"))
    #expect(message { try parsed("SELF.u == nil AND SELF != nil").evaluate(with: object) }.hasPrefix("key u: "))
}

// The value of a CAST can be a date that no predicate can be made with.
@Test func datesThatNoCalendarHas() throws {
    for seconds in ["300000000000", "-300000000000", "1e18"] {
        do {
            let node = try parsed("a < CAST(\(seconds), 'NSDate')").node
            guard case .comparison(let c) = node, case .constantValue(let constant) = c.rightExpression else { continue }
            #expect((constant.value as? Date)?.timeIntervalSinceReferenceDate == Double(seconds))
            #expect(throws: CompiledPredicate.Error.self) { try CompiledPredicate(node: node) }
        } catch is CompiledPredicate.Error {}
    }
}

@Test func valuesAsText() throws {
    #expect(try "\(parsed("a IN %@", ["x", "y"]))" == #"a IN {"x", "y"}"#)
    #expect(try "\(CompiledPredicate.Constant(["x", 1, ["k": nil]] as [Any?]))" == #"["x", 1, ["k": nil]]"#)
}

@Test func aBetweenNodeHasNoOptions() throws {
    let between = CompiledPredicate.Comparison(leftExpression: .keyPath("a"), rightExpression: .constantValue([1, 2]), type: .between, options: [.caseInsensitive, .diacriticInsensitive])
    #expect(between.options == [])
    let p = try CompiledPredicate(node: .comparison(between))
    #expect(p.node == .comparison(between))
    #expect(try p.evaluate(with: ["a": 2]))
}
