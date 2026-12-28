// predicateFormat: NSPredicate's own text of a predicate.
import Foundation
import Testing

@testable import _NSPredicateFormatCore

private func parsed(_ format: String, _ arguments: Any?..., release: String? = nil) throws -> CompiledPredicate { try CompiledPredicate(format: format, argumentArray: arguments, release: release) }

@Test func textOfACompiledPredicate() throws {
    let p = try parsed("a == %@", "q\"uo'te\\ \u{1F600}")
    #expect(p.predicateFormat == "a == \"q\\\"uo'te\\\\ \u{1F600}\"" && p.predicateFormatWarnings.isEmpty)
    #expect(try parsed("%K == 1 AND %K.%K == 2", "in", "a", "not").predicateFormat == "#in == 1 AND a.#not == 2")
    // half of a surrogate pair, which is left out of a format, since a String can't have one
    #expect(try parsed(#"a == "x\ud83d""#).predicateFormat == #"a == "x""#)
    #expect(try parsed("a == $v").withSubstitutionVariables(["v": [1, "x"] as [Any]]).predicateFormat == #"a == {1, "x"}"#)
}

@Test func textOfAnOlderRelease() throws {
    let p = try parsed("sum:({1, 2}) == 3", release: "10.5.8")
    #expect(p.predicateFormat == "sum:(\n    {1, 2}\n) == 3")
    #expect(try p.withRelease(nil).predicateFormat == "sum:({1, 2}) == 3")
}

@Test func textWithAWarning() throws {
    let p = try parsed("a == %@ AND b == 1", nil)
    #expect(p.predicateFormat == "a == nil AND b == 1")
    #expect(p.predicateFormatWarnings.map(\.code) == [.textDiffers])
}

@Test func textOfOneMadeFromNodes() throws {
    let one = CompiledPredicate.Node.comparison(.init(leftExpression: .keyPath("a"), rightExpression: .constantValue("x"), type: .equalTo))
    let p = try CompiledPredicate(node: .compound(.init(andPredicateWithSubpredicates: [one, one])))
    #expect(p.predicateFormat == #"a == "x" AND a == "x""# && p.predicateFormatWarnings.isEmpty)
}

@Test func textOfAKeyPathByItsSelector() throws {
    let item = try parsed("a.b[0] == 1"), same = try parsed("a.'b' == 1")
    let read = CompiledPredicate.Expression.function(.init(.keyPath("a"), selectorName: "valueForKeyPath:", arguments: [.constantValue("b")]))
    let called = CompiledPredicate.Node.comparison(.init(leftExpression: read, rightExpression: .constantValue(1), type: .equalTo))
    let both = try CompiledPredicate(node: .compound(.init(andPredicateWithSubpredicates: [item.node, called, same.node])))
    for p in [both, try JSONDecoder().decode(CompiledPredicate.self, from: JSONEncoder().encode(both))] {
        #expect(p.predicateFormat == #"a.b[0] == 1 AND FUNCTION(a, "valueForKeyPath:" , "b") == 1 AND a."b" == 1"#)
        #expect(p.predicateFormatWarnings.isEmpty)
    }
    #expect(item.predicateFormat == "a.b[0] == 1" && item.predicateFormatWarnings.isEmpty)
    // NSPredicate finds the two equal
    #expect(called == same.node && called.hashValue == same.node.hashValue)
}

@Test func textDiffersOfOneMadeFromOthers() throws {
    let warned = try parsed("a == %@", nil), other = try parsed("b == 1")
    guard case .comparison(let comparison) = warned.node, case .compound(let parsedBoth) = try parsed("a == %@ AND b == 1", nil).node else {
        Issue.record("not the nodes of these predicates")
        return
    }
    let one = CompiledPredicate.Expression.constantValue(1)
    func compared(_ left: CompiledPredicate.Expression, _ right: CompiledPredicate.Expression) -> CompiledPredicate.Node { .comparison(.init(leftExpression: left, rightExpression: right, type: .equalTo)) }
    let both = try CompiledPredicate(node: .compound(.init(andPredicateWithSubpredicates: [warned.node, other.node])))
    let variable = try CompiledPredicate(node: .compound(.init(andPredicateWithSubpredicates: [warned.node, try parsed("c == $v").node])))
    let made: [(String, CompiledPredicate)] = [
        ("and", both),
        ("not of one", try CompiledPredicate(node: .compound(.init(notPredicateWithSubpredicate: warned.node)))),
        ("of its sides", try CompiledPredicate(node: compared(comparison.leftExpression, comparison.rightExpression))),
        ("of a part", try CompiledPredicate(node: .compound(.init(notPredicateWithSubpredicate: parsedBoth.subpredicates[0])))),
        ("in a function", try CompiledPredicate(node: compared(.function(.init("count:", arguments: [.aggregate([comparison.rightExpression])])), one))),
        ("in a subquery", try CompiledPredicate(node: compared(.subquery(.init(.keyPath("l"), usingIteratorVariable: "x", predicate: warned.node)), one))),
        ("from an expression's format", try CompiledPredicate(node: compared(.keyPath("a"), CompiledPredicate.Expression(format: "%@", argumentArray: [nil])))),
        ("with another release", try both.withRelease("14.0")),
        ("with variables", try variable.withSubstitutionVariables(["v": 1])),
    ]
    for (name, p) in made {
        #expect(p.predicateFormatWarnings.map(\.code) == [.textDiffers], "\(name)")
        if case .compound(let compound) = p.node, let first = compound.subpredicates.first, case .comparison = first {
            #expect(try CompiledPredicate(node: first).predicateFormatWarnings.map(\.code) == [.textDiffers], "a part of \(name)")
        }
    }
    #expect(try CompiledPredicate(node: .compound(.init(andPredicateWithSubpredicates: [other.node, other.node]))).predicateFormatWarnings.isEmpty)
}

// A compiled predicate of a line, or what its view is of, prints what the line has.
@Test func everyTextOfTheFixtures() throws {
    struct Fixture: Decodable {
        let id, request, response: String
        let format: String?
        let format_warnings: [String]?
    }
    struct Inner: Decodable { let request: String }
    struct Has: Decodable { let compiled: String? }
    // JSONSerialization on Linux loses a byte order mark in a string
    func compiled(in text: String) -> String? { (try? JSONDecoder().decode(Has.self, from: Data(text.utf8)))?.compiled }
    let root = (0..<5).reduce(URL(fileURLWithPath: #filePath)) { url, _ in url.deletingLastPathComponent() }
    var count = 0
    for name in ["compiled", "view"] {
        for line in try Data(contentsOf: root.appendingPathComponent("spec/foundation/nspredicate/fixtures/\(name).ndjson")).split(separator: UInt8(ascii: "\n")) {
            let fixture = try JSONDecoder().decode(Fixture.self, from: Data(line))
            guard let format = fixture.format else { continue }
            let request = try JSONDecoder().decode(Inner.self, from: Data(fixture.request.utf8)).request
            let asked = try JSONSerialization.jsonObject(with: Data(request.utf8)) as? [String: Any]
            let answered = try JSONSerialization.jsonObject(with: Data(fixture.response.utf8)) as? [String: Any]
            var (text, warnings): (String?, [String])
            if let compiled = compiled(in: fixture.response) ?? compiled(in: request) {
                let p = try CompiledPredicate(json: compiled)
                (text, warnings) = (p.predicateFormat, p.predicateFormatWarnings.map(\.code.rawValue))
            } else {
                // the view as it is written, since JSONSerialization doesn't keep every number
                let holder = fixture.response.hasPrefix("{\"view\":") ? fixture.response : request
                var json = String(holder.utf8.dropFirst("{\"view\":".utf8.count))!
                let tree = try json.withUTF8 {
                    var reader = JSONReader($0)
                    return try Tree.read(&reader)
                }
                let release = (answered?["view"] == nil ? asked : answered)?["release"] as? String
                if tree.kind.isPredicate, let compiled = try? CompiledPredicate(node: CompiledPredicate.Node(tree: tree), release: release) {
                    (text, warnings) = (compiled.predicateFormat, compiled.predicateFormatWarnings.map(\.code.rawValue))
                } else {
                    let answer = try tree.appleText(release: release)
                    (text, warnings) = (answer.format, (answer.warnings ?? []).map(\.code))
                }
            }
            if text != format || warnings != fixture.format_warnings ?? [] { Issue.record("\(fixture.id): \(text ?? "nil") \(warnings)") }
            count += 1
        }
    }
    #expect(count > 3000)
}
