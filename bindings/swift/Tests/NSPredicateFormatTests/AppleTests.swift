// The nodes of CompiledPredicate next to Apple's own classes: what is in a predicate from a format, and what is in one that is built from the same nodes.
#if canImport(Darwin)
import Foundation
import Testing

@testable import _NSPredicateFormatCore

private typealias Node = CompiledPredicate.Node
private typealias Expression = CompiledPredicate.Expression

// Compares every accessor, and gives the first that differs.
private func difference(_ node: Node, _ apple: Any) -> String? {
    switch node {
    case .constant(let value):
        return (apple as? NSPredicate)?.isEqual(NSPredicate(value: value)) == true ? nil : "constant \(value): \(apple)"
    case .compound(let compound):
        guard let apple = apple as? NSCompoundPredicate else { return "class: \(node), \(type(of: apple))" }
        guard compound.compoundPredicateType.rawValue == apple.compoundPredicateType.rawValue, compound.subpredicates.count == apple.subpredicates.count else { return "compound: \(node), \(apple)" }
        for (sub, theirs) in zip(compound.subpredicates, apple.subpredicates) { if let d = difference(sub, theirs) { return d } }
        return nil
    case .comparison(let comparison):
        guard let apple = apple as? NSComparisonPredicate else { return "class: \(node), \(type(of: apple))" }
        // a view can say that a BETWEEN has options, and Apple's initializer drops them
        let options = comparison.predicateOperatorType == .between ? 0 : comparison.options.rawValue
        guard comparison.comparisonPredicateModifier.rawValue == apple.comparisonPredicateModifier.rawValue, comparison.predicateOperatorType.rawValue == apple.predicateOperatorType.rawValue, options == apple.options.rawValue else {
            return "comparison: \(node), \(apple)"
        }
        return difference(comparison.leftExpression, apple.leftExpression) ?? difference(comparison.rightExpression, apple.rightExpression)
    }
}

private func difference(_ all: [Expression], _ apples: [NSExpression]) -> String? {
    if all.count != apples.count { return "count: \(all), \(apples)" }
    return zip(all, apples).lazy.compactMap { difference($0, $1) }.first
}

private func difference(_ e: Expression, _ apple: NSExpression) -> String? {
    if e.expressionType.rawValue != apple.expressionType.rawValue { return "expressionType: \(e), \(apple)" }
    let same: Bool
    switch e {
    case .constantValue(let constant): same = NSExpression(forConstantValue: constant.value) == apple && kinds(constant) == kinds(apple.constantValue)
    case .evaluatedObject, .anyKey: same = true
    case .variable(let name): same = name == apple.variable
    case .keyPath(let path): same = path == apple.keyPath
    case .function(let function):
        if function.function != apple.function { return "function: \(e), \(apple)" }
        // that of a function of Apple's own is a class
        if let operand = function.operand { if let d = difference(operand, apple.operand) { return d } } else if apple.operand.expressionType != .constantValue { return "operand: \(e), \(apple)" }
        return difference(function.arguments, apple.arguments ?? [])
    case .unionSet(let set): return difference([set.left, set.right], [apple.left, apple.right])
    case .intersectSet(let set): return difference([set.left, set.right], [apple.left, apple.right])
    case .minusSet(let set): return difference([set.left, set.right], [apple.left, apple.right])
    case .subquery(let subquery):
        if subquery.variable != apple.variable { return "variable: \(e), \(apple)" }
        return difference(subquery.collection, apple.collection as! NSExpression) ?? difference(subquery.predicate, apple.predicate)
    case .aggregate(let aggregate): return difference(aggregate.collection, apple.collection as! [NSExpression])
    case .conditional(let conditional): return difference(conditional.predicate, apple.predicate) ?? difference([conditional.true, conditional.false], [apple.true, apple.false])
    case .unnamed(let name, _, let text): same = NSStringFromClass(type(of: apple)) == name && apple.description == text
    }
    return same ? nil : "\(e), \(apple)"
}

// The types of a constant and of what is in it, in their order. By isEqual: 1, 1.0 and true are the same.
private func kinds(_ constant: CompiledPredicate.Constant) -> String {
    var left = constant.tokens[...]
    // a set has no order
    func next() -> String {
        guard case .set(let count) = left.first else { return kind(left.removeFirst()) }
        left.removeFirst()
        return "set " + (0..<count).map { _ in value() }.sorted().joined(separator: ", ")
    }
    func value() -> String {
        guard let first = left.first else { return "" }
        let count = switch first {
        case .array(let count): count
        case .dictionary(let count): count * 2
        default: 0
        }
        return ([next()] + (0..<count).map { _ in value() }).joined(separator: " ")
    }
    func kind(_ token: CompiledPredicate.Constant.Token) -> String {
        switch token {
        case .null: "null"
        case .boolean: "boolean"
        case .integer: "integer"
        case .real: "real"
        case .string: "string"
        case .date: "date"
        case .data: "data"
        case .array(let count): "array \(count)"
        case .set(let count): "set \(count)"
        case .dictionary(let count): "dictionary \(count)"
        case .key(let key): "key \(key)"
        case .object(let place): "object \(place)"
        }
    }
    return value()
}

private func kinds(_ value: Any?) -> String {
    switch value as AnyObject? {
    case nil, is NSNull: "null"
    case let v as NSNumber: CFGetTypeID(v) == CFBooleanGetTypeID() ? "boolean" : CFNumberIsFloatType(v) ? "real" : "integer"
    case is NSString: "string"
    case is NSDate: "date"
    case is NSData: "data"
    case let v as NSArray: (["array \(v.count)"] + v.map(kinds)).joined(separator: " ")
    case let v as NSSet: "set " + v.map(kinds).sorted().joined(separator: ", ")
    case let v as [String: Any]: (["dictionary \(v.count)"] + v.sorted { $0.key.utf8.lexicographicallyPrecedes($1.key.utf8) }.map { "key \($0.key) \(kinds($0.value))" }).joined(separator: " ")
    case let v?: "\(type(of: v))"
    }
}

// The same made with Apple's constructors, or nil where they don't have it or raise an exception.
private func apple(_ node: Node) -> NSPredicate? {
    switch node {
    case .constant(let value): return NSPredicate(value: value)
    case .compound(let compound):
        let subs = compound.subpredicates.compactMap(apple)
        guard subs.count == compound.subpredicates.count, let type = NSCompoundPredicate.LogicalType(rawValue: compound.compoundPredicateType.rawValue), type != .not || !subs.isEmpty else { return nil }
        return NSCompoundPredicate(type: type, subpredicates: subs)
    case .comparison(let c):
        // an operator that Apple doesn't have raises an exception, and one for a selector has a constructor of its own
        guard (0...10).contains(c.predicateOperatorType.rawValue) || [99, 100].contains(c.predicateOperatorType.rawValue), let left = apple(c.leftExpression), let right = apple(c.rightExpression) else { return nil }
        return NSComparisonPredicate(leftExpression: left, rightExpression: right, modifier: .init(rawValue: c.comparisonPredicateModifier.rawValue)!, type: .init(rawValue: c.predicateOperatorType.rawValue)!, options: .init(rawValue: c.options.rawValue))
    }
}

private func apple(_ e: Expression) -> NSExpression? {
    func pair(_ a: Expression, _ b: Expression, _ make: (NSExpression, NSExpression) -> NSExpression) -> NSExpression? {
        guard let a = apple(a), let b = apple(b) else { return nil }
        return make(a, b)
    }
    switch e {
    case .constantValue(let constant): return NSExpression(forConstantValue: constant.value)
    case .evaluatedObject: return .expressionForEvaluatedObject()
    case .anyKey: return .expressionForAnyKey()
    case .variable(let name): return NSExpression(forVariable: name)
    case .keyPath(let path): return NSExpression(forKeyPath: path)
    case .function(let function):
        let arguments = function.arguments.compactMap(apple)
        // Apple's constructor raises an exception for a function it doesn't have
        guard arguments.count == function.arguments.count, !["nonsense:", "no:", "x", ""].contains(function.function) else { return nil }
        guard let operand = function.operand else { return known.contains(function.function) ? NSExpression(forFunction: function.function, arguments: arguments) : nil }
        return apple(operand).map { NSExpression(forFunction: $0, selectorName: function.function, arguments: arguments) }
    case .unionSet(let set): return pair(set.left, set.right) { NSExpression(forUnionSet: $0, with: $1) }
    case .intersectSet(let set): return pair(set.left, set.right) { NSExpression(forIntersectSet: $0, with: $1) }
    case .minusSet(let set): return pair(set.left, set.right) { NSExpression(forMinusSet: $0, with: $1) }
    case .subquery(let subquery):
        guard let collection = apple(subquery.collection), let predicate = apple(subquery.predicate) else { return nil }
        return NSExpression(forSubquery: collection, usingIteratorVariable: subquery.variable, predicate: predicate)
    case .aggregate(let aggregate):
        let all = aggregate.collection.compactMap(apple)
        return all.count == aggregate.collection.count ? NSExpression(forAggregate: all) : nil
    case .conditional(let c):
        guard let predicate = apple(c.predicate) else { return nil }
        return pair(c.true, c.false) { NSExpression(forConditional: predicate, trueExpression: $0, falseExpression: $1) }
    case .unnamed: return nil
    }
}

private let known: Set = [
    "sum:", "count:", "min:", "max:", "average:", "median:", "mode:", "stddev:", "add:to:", "from:subtract:", "multiply:by:", "divide:by:", "modulus:by:", "raise:toPower:", "sqrt:", "log:", "ln:", "exp:", "ceiling:", "floor:", "trunc:", "abs:",
    "random", "random:", "now", "uppercase:", "lowercase:", "castObject:toType:", "objectFrom:withIndex:", "bitwiseAnd:with:", "bitwiseOr:with:", "bitwiseXor:with:", "leftshift:by:", "rightshift:by:", "onesComplement:", "canonical:", "randomn:",
]

private var formats: [(String, [Any])] { [
    ("age >= 18 AND name BEGINSWITH[c] 'a'", []), ("(a == 1 OR b == 2) AND (c == 3 OR NOT d == 4)", []), ("NONE a.b == 1", []), ("SOME a.b == 1", []), ("ALL a.b != nil", []), ("NOT NOT a == 1", []),
    ("TRUEPREDICATE", []), ("FALSEPREDICATE OR a == 1", []), ("a + 1 * 2 - b ** 3 / 4 == -a", []), ("-1 == a", []), ("a IN {1, 2.5, 'x', b, {c}}", []), ("a BETWEEN {1, $x}", []), ("SELF == SELF.a", []),
    ("a.b.@count == l.@max.x", []), ("$a.b.c == 1", []), ("a[0] == a[FIRST] AND a[LAST] == a[SIZE] AND a['k'] == a[b]", []), ("a.b[0].c == 1", []), ("a.SELF.b == 1", []), ("SUBQUERY(l, $x, $x.y > 1 AND $x != nil).@count > 0", []),
    ("count:(l) == sum:(l)", []), ("FUNCTION(a, 'lowercaseString') == 'x'", []), ("CAST(a, 'NSNumber') == CAST('1', 'NSNumber')", []), ("a MATCHES[cdn] 'x' OR a LIKE[l] 'y' OR a CONTAINS 'z' OR a ENDSWITH 'w'", []),
    ("a == %@ AND b == %@ AND %K == %@", [9_007_199_254_740_993, Date(timeIntervalSinceReferenceDate: 0.25), "c.d", Data([1, 2])]), ("a IN %@ AND b == YES AND c == nil", [["x", 1, 2.5, ["k": true]] as [Any]]), ("a == 1 AND a == 1.0 AND a == '\\u00e9'", []),
] }

@Test func aFormatIsMadeOfWhatApplesClassesShow() throws {
    for (format, arguments) in formats {
        let ours = try CompiledPredicate(format: format, argumentArray: arguments)
        let d = difference(ours.node, NSPredicate(format: format, argumentArray: arguments))
        #expect(d == nil, "\(format)")
        // and what is built from those parts, where there is a constructor for all of them
        if let built = apple(ours.node) { #expect(difference(ours.node, built) == nil, "\(format)") }
    }
}

// The views of the fixtures have every kind of node and of constant.
@Test func builtOnesAreMadeOfWhatApplesClassesShow() async throws {
    // what compares them recurses, and some are as deep as a predicate can be
    try await onThread(stackSize: 16 << 20) {
        struct Fixture: Decodable { let id, request: String; let hash: String? }
        struct Inner: Decodable { let request: String }
        let root = (0..<5).reduce(URL(fileURLWithPath: #filePath)) { url, _ in url.deletingLastPathComponent() }
        var wrong: [String] = []
        var count = 0
        for line in try Data(contentsOf: root.appendingPathComponent("spec/foundation/nspredicate/fixtures/view.ndjson")).split(separator: UInt8(ascii: "\n")) {
            let fixture = try JSONDecoder().decode(Fixture.self, from: Data(line))
            let request = try JSONDecoder().decode(Inner.self, from: Data(fixture.request.utf8)).request
            guard fixture.hash != nil else { continue }
            let tree = try Array(request.utf8).withUnsafeBufferPointer {
                var json = JSONReader($0)
                return json.take("{\"view\":") ? try Tree.read(&json) : try? CompiledPredicate(json: JSONDecoder().decode(CompiledText.self, from: Data(request.utf8)).compiled).tree
            }
            guard let tree else { continue }
            let d: String?
            if tree.kind.isPredicate {
                guard let theirs = apple(Node(tree: tree)) else { continue }
                d = difference(Node(tree: tree), theirs)
            } else {
                guard let theirs = apple(Expression(tree: tree)) else { continue }
                d = difference(Expression(tree: tree), theirs)
            }
            if let d { wrong.append("\(fixture.id): \(d)") }
            count += 1
        }
        return wrong + (count > 500 ? [] : ["only \(count) of them"])
    }
}

private struct CompiledText: Decodable { let compiled: String }

/*
The text of everything that the fixtures have a text for, on the release of this Mac, next to what Foundation has for the same.

Foundation gets the format and arguments of a predicate that is from a format, and for anything else its constructors are given the parts. Where they can't be, its parser gets the canonical format. Where the library warns about its text it isn't compared, and neither is what Foundation can't be given: a function that it doesn't have (some views have one, also with the name CAST or FUNCTION), an operator without its operands, or the keys of a path on their own.
*/
@Test func textsAreTheOnesThatFoundationHas() async throws {
    // Foundation's printing recurses, and some are as deep as a predicate can be
    try await onThread(stackSize: 16 << 20) {
        struct Fixture: Decodable {
            let id, request, response: String
            let format: String?
        }
        struct Inner: Decodable { let request: String }
        let root = (0..<5).reduce(URL(fileURLWithPath: #filePath)) { url, _ in url.deletingLastPathComponent() }
        var wrong: [String] = []
        var seen: Set<String> = []
        var (compared, warned, notBuilt, known) = (0, 0, 0, 0)
        for name in ["compiled", "view"] {
            for line in try Data(contentsOf: root.appendingPathComponent("spec/foundation/nspredicate/fixtures/\(name).ndjson")).split(separator: UInt8(ascii: "\n")) {
                let fixture = try JSONDecoder().decode(Fixture.self, from: Data(line))
                guard fixture.format != nil else { continue }
                let request = try JSONDecoder().decode(Inner.self, from: Data(fixture.request.utf8)).request
                let ours: String
                let theirs: String?
                let warnings: Int
                // whether it was made from parts, which don't say all that a format does
                var fromParts = true
                var compiled = try predicateOf(request: request, response: fixture.response)
                let tree = try compiled?.tree ?? viewOf(request: request, response: fixture.response)
                if compiled == nil, tree.kind.isPredicate { compiled = try? CompiledPredicate(node: Node(tree: tree)) }
                if let compiled {
                    // the newest release, which is the one that is nearest to this Mac's
                    let predicate = try compiled.withRelease(nil)
                    guard seen.insert(predicate.json).inserted else { continue }
                    (ours, warnings) = (predicate.predicateFormat, predicate.predicateFormatWarnings.count)
                    fromParts = predicate.json.contains(",\"source\":null,")
                    // an unnamed expression has no constructor, and neither has a key path on an expression, so one with either goes to the parser too
                    if warnings > 0 || lacksOperands(predicate.tree) {
                        theirs = nil
                    } else if !fromParts {
                        theirs = parsedByFoundation(predicate).predicateFormat
                    } else if !isOfAParser(predicate.tree), let made = apple(predicate.node) {
                        theirs = made.predicateFormat
                    } else {
                        theirs = hasUnknownFunction(predicate.tree) ? nil : parsedByFoundation(predicate).predicateFormat
                    }
                } else {
                    guard seen.insert(String(decoding: try tree.view(), as: UTF8.self)).inserted else { continue }
                    let answer = try tree.appleText()
                    (ours, warnings) = (answer.format!, answer.warnings?.count ?? 0)
                    if warnings > 0 || lacksOperands(tree) {
                        theirs = nil
                    } else if tree.kind.isPredicate {
                        theirs = apple(Node(tree: tree))?.predicateFormat
                    } else if !isOfAParser(tree), let made = apple(Expression(tree: tree)) {
                        theirs = made.description
                    } else if !hasUnknownFunction(tree), let compiled = try? CompiledPredicate(node: .comparison(.init(leftExpression: Expression(tree: tree), rightExpression: .constantValue(1), type: .equalTo))) {
                        // an expression has no canonical format, so it is the side of a comparison
                        theirs = (parsedByFoundation(compiled) as? NSComparisonPredicate)?.leftExpression.description
                    } else {
                        theirs = nil
                    }
                }
                if warnings > 0 {
                    warned += 1
                } else if let theirs {
                    compared += 1
                    if ours == theirs { continue }
                    if fromParts && writtenAsAParserDoes(tree) { known += 1 } else { wrong.append("\(fixture.id): \(ours) and not \(theirs)") }
                } else {
                    notBuilt += 1
                }
            }
        }
        // so that nothing is left out without anyone seeing it
        if (warned, notBuilt, known) != (19, 17, 3) { wrong.append("\(warned) with a warning, \(notBuilt) left out and \(known) known differences, which aren't the numbers that there were") }
        print("predicateFormat: \(compared) compared, of which \(known) are known differences; left out: \(warned) with a warning, \(notBuilt) that Foundation can't be given")
        return wrong + (compared > 1000 ? [] : ["only \(compared) of them"])
    }
}

/*
Whether it has something that Foundation's constructors write otherwise than its parser does and that the parts don't tell apart, as spec/foundation/wire.md says: a CAST of a far number to a date, which they write as CAST(1000000000000, "NSDate"). The library writes it as the parser does.
*/
private func writtenAsAParserDoes(_ tree: Tree) -> Bool {
    tree.fold(early: { _ in nil }) { node, inside in
        if inside.contains(true) { return true }
        guard node.kind == .function else { return false }
        return node.text(0) == "castObject:toType:" && node.children(2).last.map { "\($0)".contains("\"NSDate\"") } == true
    }
}

private func parsedByFoundation(_ predicate: CompiledPredicate) -> NSPredicate {
    let (format, arguments) = predicate.canonicalFormat
    return NSPredicate(format: format, argumentArray: arguments.map { $0 ?? NSNull() })
}

// Foundation's parser raises an exception for a function that it doesn't have.
private func hasUnknownFunction(_ tree: Tree) -> Bool {
    tree.fold(early: { _ in nil }) { node, inside in
        if inside.contains(true) { return true }
        guard node.kind == .function, case .function(let function) = Expression(tree: node), function.operand == nil else { return false }
        return !known.contains(function.function)
    }
}

// Whether it has what only a format makes: an unnamed expression, or a key path on an expression. Foundation's constructors make neither.
private func isOfAParser(_ tree: Tree) -> Bool {
    tree.fold(early: { _ in nil }) { node, inside in
        let isKeyPath = node.kind == .function && node.text(0) == "valueForKeyPath:" && node.childIfAny(1) != nil && node.fields.count == 3
        return node.kind == .unnamed || isKeyPath || inside.contains(true)
    }
}

// Foundation raises an exception when it writes an operator that doesn't have its operands, and Swift can't catch it.
private func lacksOperands(_ tree: Tree) -> Bool {
    tree.fold(early: { _ in nil }) { node, inside in
        if inside.contains(true) { return true }
        guard node.kind == .function, case .function(let function) = Expression(tree: node), function.operand == nil else { return false }
        let colons = function.function.count { $0 == ":" }
        return function.arguments.count < colons && (colons > 1 || function.function == "onesComplement:")
    }
}

private func predicateOf(request: String, response: String) throws -> CompiledPredicate? {
    let asked = try JSONSerialization.jsonObject(with: Data(request.utf8)) as? [String: Any]
    let answered = try JSONSerialization.jsonObject(with: Data(response.utf8)) as? [String: Any]
    return try (answered?["compiled"] as? String ?? asked?["compiled"] as? String).map { try CompiledPredicate(json: $0) }
}

private func viewOf(request: String, response: String) throws -> Tree {
    // the view as it is written, since JSONSerialization doesn't keep every number
    var json = String((response.hasPrefix("{\"view\":") ? response : request).utf8.dropFirst("{\"view\":".utf8.count))!
    return try json.withUTF8 {
        var reader = JSONReader($0)
        return try Tree.read(&reader)
    }
}
#endif
