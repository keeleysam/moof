// What a program can give to Apple's classes that isn't a plain value: expressions as arguments, classes of its own, objects with things in them that no predicate reads, and predicates of many levels. Like NSPredicateTests.swift this asks Apple's classes on a Mac and this library elsewhere.
import Foundation
import NSPredicateFormat
import Testing

private func key(_ path: String) -> NSExpression { NSExpression(forKeyPath: path) }
private func constant(_ value: Any?) -> NSExpression { NSExpression(forConstantValue: value) }
private func equal(_ left: NSExpression, _ right: NSExpression) -> NSComparisonPredicate { NSComparisonPredicate(leftExpression: left, rightExpression: right, modifier: .direct, type: .equalTo, options: []) }
private struct Unknown { var a = 1 }

// MARK: Classes of your own

private class Opposite: NSComparisonPredicate {
    override func evaluate(with object: Any?, substitutionVariables bindings: [String: Any]?) -> Bool { !super.evaluate(with: object, substitutionVariables: bindings) }
}
private class Neither: NSCompoundPredicate {
    override func evaluate(with object: Any?, substitutionVariables bindings: [String: Any]?) -> Bool { !super.evaluate(with: object, substitutionVariables: bindings) }
}

@Test func substitutionKeepsWhatAClassOfYourOwnDoes() {
    let p: NSPredicate = Opposite(leftExpression: key("a"), rightExpression: NSExpression(forVariable: "x"), modifier: .direct, type: .equalTo)
    let q = p.withSubstitutionVariables(["x": 1])
    #expect(!q.evaluate(with: ["a": 1]) && q.evaluate(with: ["a": 2]))
    // the first value stays
    #expect(!q.evaluate(with: ["a": 1], substitutionVariables: ["x": 2]) && !q.withSubstitutionVariables(["x": 2]).evaluate(with: ["a": 1]))
    #expect((q as? NSComparisonPredicate)?.rightExpression.constantValue as? Int == 1)
    #expect(!NSCompoundPredicate(andPredicateWithSubpredicates: [p]).withSubstitutionVariables(["x": 1]).evaluate(with: ["a": 1]))
    let neither: NSPredicate = Neither(type: .or, subpredicates: [NSPredicate(format: "a == $x"), p])
    #expect(!neither.withSubstitutionVariables(["x": 1]).evaluate(with: ["a": 1]))
    #expect(!NSCompoundPredicate(orPredicateWithSubpredicates: [neither, NSPredicate { _, _ in false }]).withSubstitutionVariables(["x": 1]).evaluate(with: ["a": 1]))
}

private class Swapped: NSComparisonPredicate {
    override var leftExpression: NSExpression { key("other") }
}
private class OtherOperator: NSComparisonPredicate {
    override var predicateOperatorType: Operator { .notEqualTo }
    override var options: Options { .caseInsensitive }
    override var comparisonPredicateModifier: Modifier { .any }
}

@Test func accessorsOfYourOwn() {
    let p = Swapped(leftExpression: key("a"), rightExpression: constant(1), modifier: .direct, type: .equalTo)
    #expect(!p.evaluate(with: ["a": 1, "other": 2]) && p.evaluate(with: ["a": 2, "other": 1]))
    #expect(!NSCompoundPredicate(andPredicateWithSubpredicates: [p, NSPredicate(value: true)]).evaluate(with: ["a": 1, "other": 2]))
    #expect(p == equal(key("other"), constant(1)) && p.description == "other == 1")
    // it evaluates with what it was made with
    #expect(OtherOperator(leftExpression: key("a"), rightExpression: constant("x"), modifier: .direct, type: .equalTo).evaluate(with: ["a": "x"]))
}

// MARK: What no predicate reads

@Test func valuesThatAreNotRead() throws {
    let url = try #require(URL(string: "https://a.b/c"))
    let object: [String: Any] = ["u": url, "name": "x", "n": ["k": 3], "s": Unknown(), "d": [1: 2]]
    for format in ["name == 'x'", "n.k == 3", "name == 'x' AND n.k == 3", "SUBQUERY({1, 2}, $i, $i > n.k).@count == 0", "TRUEPREDICATE", "1 == 1"] {
        #expect(NSPredicate(format: format).evaluate(with: object), "\(format)")
        #expect([object as NSDictionary].filter(NSPredicate(format: format).evaluate(with:)).count == 1)
    }
    #expect(NSPredicate(format: "name == $x").evaluate(with: object, substitutionVariables: ["x": "x", "y": url]))
    #expect(NSPredicate(format: "name == $x").withSubstitutionVariables(["x": "x", "y": url]).evaluate(with: object))
    #expect(NSExpression(format: "1 + 1").expressionValue(with: Unknown(), context: nil) as? Int == 2)
    #expect(NSExpression(format: "n.k + $x").expressionValue(with: object, context: ["x": 1, "y": url]) as? Int == 4)
    #expect(NSPredicate(format: "a == nil").evaluate(with: [1: 2]))
    let file = try FileManager.default.attributesOfItem(atPath: NSTemporaryDirectory())
    #expect(NSPredicate(format: "NSFileType == 'NSFileTypeDirectory' AND NSFileSize >= 0").evaluate(with: file))
    #expect(NSPredicate(format: "NSFileSize >= 0").evaluate(with: Dictionary(uniqueKeysWithValues: file.map { ($0.key.rawValue, $0.value) })))
}

@Test func noFilters() {
    #expect(NSCompoundPredicate(andPredicateWithSubpredicates: []).evaluate(with: Unknown()))
    #expect(!NSCompoundPredicate(orPredicateWithSubpredicates: []).evaluate(with: Unknown()))
    #expect(NSPredicate(format: "TRUEPREDICATE").evaluate(with: Unknown()))
}

// MARK: Many levels

private func chain(_ count: Int, _ leaf: NSPredicate) -> NSPredicate {
    var p = leaf
    for id in 1..<count {
        p = NSCompoundPredicate(orPredicateWithSubpredicates: [p, NSPredicate(format: "id == %d", id)])
        if id % 100 == 0 { p = NSCompoundPredicate(notPredicateWithSubpredicate: NSCompoundPredicate(notPredicateWithSubpredicate: p)) }
    }
    return p
}

@Test func compoundsOfManyLevels() async throws {
    // Apple's own takes more of the stack for each level
    #if canImport(Darwin)
    let stackSize = 16 << 20
    #else
    let stackSize = 512 << 10
    #endif
    try await onThread(stackSize: stackSize) {
        var wrong: [String] = []
        for count in [200, 300, 5000] {
            let p = chain(count, NSPredicate(format: "id == $x"))
            for (id, expected) in [(1, true), (count - 1, true), (count, false), (count + 1, true)] {
                if p.evaluate(with: ["id": id], substitutionVariables: ["x": count + 1]) != expected { wrong.append("\(count) levels with \(id)") }
            }
            let q = p.withSubstitutionVariables(["x": count + 1])
            if !q.evaluate(with: ["id": count + 1]) || q.evaluate(with: ["id": count]) { wrong.append("\(count) levels with a variable") }
            let closure = chain(count, NSPredicate { object, _ in (object as? [String: Int])?["id"] == -1 })
            if !closure.evaluate(with: ["id": -1]) || !closure.evaluate(with: ["id": 1]) || closure.evaluate(with: ["id": count]) { wrong.append("\(count) levels around a closure") }
        }
        return wrong
    }
}

@Test func equalityOfCompoundsThatShareParts() {
    func shared() -> NSPredicate {
        var p: NSPredicate = NSCompoundPredicate(andPredicateWithSubpredicates: [closure, NSPredicate(format: "a == 1")])
        // Apple's own take twice as long for each level
        #if canImport(Darwin)
        let levels = 12
        #else
        let levels = 60
        #endif
        for _ in 0..<levels { p = NSCompoundPredicate(andPredicateWithSubpredicates: [p, p]) }
        return p
    }
    let closure = NSPredicate { _, _ in true }
    #expect(shared() == shared() && shared().hash == shared().hash)
    #expect(NSCompoundPredicate(andPredicateWithSubpredicates: [closure]) != NSCompoundPredicate(andPredicateWithSubpredicates: [NSPredicate { _, _ in true }]))
}

// MARK: Expressions as values

@Test func expressionsAsArguments() {
    let object: [String: Any] = ["a": 3, "b": 5, "l": [1, 3, 7], "n": ["k": 3], "ps": [["g": 3], ["g": 9]]]
    func gives(_ format: String, _ arguments: NSExpression..., like other: String? = nil) {
        let p = NSPredicate(format: format, argumentArray: arguments)
        #expect(p.evaluate(with: object), "\(format)")
        if let other { #expect(p == NSPredicate(format: other), "\(format): \(p)") }
    }
    gives("%@ == 3", key("a"), like: "a == 3")
    gives("%@ == 3", key("n.k"), like: "n.k == 3")
    gives("3 == %@", key("a"), like: "3 == a")
    gives("3 IN {%@, 9}", key("a"), like: "3 IN {a, 9}")
    gives("3 BETWEEN {%@, %@}", key("a"), key("b"), like: "3 BETWEEN {a, b}")
    gives("3 IN %@", NSExpression(forAggregate: [key("a"), constant(9)]), like: "3 IN {a, 9}")
    gives("SUBQUERY(%@, $x, $x == 3).@count == 1", key("l"), like: "SUBQUERY(l, $x, $x == 3).@count == 1")
    gives("SUBQUERY(l, $x, $x == %@).@count == 1", key("a"), like: "SUBQUERY(l, $x, $x == a).@count == 1")
    gives("SUBQUERY(l, $x, %@ == 3).@count == 1", NSExpression(forVariable: "x"), like: "SUBQUERY(l, $x, $x == 3).@count == 1")
    gives("sum:(%@) == 11", key("l"), like: "sum:(l) == 11")
    gives("%@ + 1 == 4", key("a"), like: "a + 1 == 4")
    gives("%@ + 1 == 4", constant(3))
    gives("-%@ == -3", key("a"), like: "-a == -3")
    gives("%@.k == 3", key("n"), like: "n.k == 3")
    gives("%@.@count == 3", key("l"), like: "l.@count == 3")
    gives("%@.a == 3", .expressionForEvaluatedObject(), like: "a == 3")
    gives("%@[0] == 1", key("l"), like: "l[0] == 1")
    gives("%@[FIRST] == 1", NSExpression(format: "l"))
    gives("ANY %@ == 3", key("l"), like: "ANY l == 3")
    gives("CAST(%@, 'NSString') == '3'", key("a"), like: "CAST(a, 'NSString') == '3'")
    gives("CAST(%@, 'NSString') == '4'", NSExpression(format: "a + 1"), like: "CAST(a + 1, 'NSString') == '4'")
    gives("%@.k == 3", constant(["k": 3]))
    // the others keep their places, and what is in quotes isn't one
    let p = NSPredicate(format: "%K == %@ AND %@ == %d AND '%@' != \"\\\"%@\" AND %@ == %@", argumentArray: ["b", 5, key("a"), 3, constant("x"), "x"])
    #expect(p.evaluate(with: object) && !p.evaluate(with: ["a": 3, "b": 4]))
    let same = key("a")
    #expect((NSPredicate(format: "%@ == 3", same) as? NSComparisonPredicate)?.leftExpression == same)
    #expect(NSExpression(format: "%@ * 2", key("a")).expressionValue(with: object, context: nil) as? Int == 6)
}

@Test func expressionsAsVariables() {
    let object: [String: Any] = ["a": 3, "b": 5, "l": [1, 3, 7], "n": ["k": 3]]
    for (format, variables) in [
        ("$v == 3", ["v": key("a")]),
        ("$v.k == 3", ["v": key("n")]),
        ("SUBQUERY(l, $x, $x == $v).@count == 1", ["v": key("a")]),
        ("SUBQUERY(l, $x, $v == 3).@count == 1", ["v": NSExpression(forVariable: "x")]),
        ("SUBQUERY($v, $x, $x == 3).@count == 1", ["v": key("l")]),
        ("3 IN {$v, 9}", ["v": key("a")]),
        ("sum:($v) == 11", ["v": key("l")]),
        ("$v == 3", ["v": constant(3)]),
        ("$v == $w", ["v": key("a"), "w": 3]),
    ] as [(String, [String: Any])] {
        #expect(NSPredicate(format: format).evaluate(with: object, substitutionVariables: variables), "\(format)")
        #expect(NSPredicate(format: format).withSubstitutionVariables(variables).evaluate(with: object), "\(format)")
    }
    // one that goes to another
    #expect(NSPredicate(format: "$v == 3").evaluate(with: object, substitutionVariables: ["v": NSExpression(forVariable: "w"), "w": 3]))
    #expect(NSPredicate(format: "$v == 3").withSubstitutionVariables(["v": NSExpression(forVariable: "w"), "w": 3]) == NSPredicate(format: "$w == 3"))
    // the variable of the subquery is another one
    #expect(NSPredicate(format: "SUBQUERY(l, $x, $x == 3).@count == 1").evaluate(with: object, substitutionVariables: ["x": key("a")]))
    #expect(NSExpression(format: "$v + 1").expressionValue(with: object, context: ["v": key("a")]) as? Int == 4)
    #expect(NSExpression(forVariable: "v").expressionValue(with: object, context: ["v": key("a")]) as? Int == 3)
}

// MARK: Values that are given back

@Test func constantsThatNoPredicateReads() {
    let id = UUID()
    func p(_ value: Any) -> NSPredicate { equal(key("id"), constant(value)) }
    #expect(p(id) == p(id) && p(id).hash == p(id).hash && Set([p(id), p(id)]).count == 1 && p(id) != p(UUID()))
    #expect(NSCompoundPredicate(andPredicateWithSubpredicates: [p(id)]) == NSCompoundPredicate(andPredicateWithSubpredicates: [p(id)]))
    #expect(NSPredicate(format: "id == %@", argumentArray: [id]) == p(id) && p(Unknown()) != p(Unknown()))
    #expect(constant(id) == constant(id) && constant(id).constantValue as? UUID == id)
    #expect(p(id).description == "id == \(id)")
}

@Test func nullsAndSets() {
    func right(_ p: NSPredicate) -> Any? { (p as? NSComparisonPredicate)?.rightExpression.constantValue }
    #expect(right(NSPredicate(format: "a == %@", NSNull())) is NSNull && right(NSPredicate(format: "a == nil")) == nil)
    // a variable is another matter
    #expect(right(NSPredicate(format: "a == $x").withSubstitutionVariables(["x": NSNull()])) == nil)
    #expect(right(NSPredicate(format: "a IN %@", NSSet(array: ["x", "y"]))) as? Set<String> == ["x", "y"])
    #expect(right(NSPredicate(format: "a IN $x").withSubstitutionVariables(["x": NSSet(array: ["x", "y"])])) as? Set<String> == ["x", "y"])
    #expect(NSPredicate(format: "a IN %@", NSSet(array: ["x", "y"])).evaluate(with: ["a": "x"]))
    #expect(equal(key("a"), constant(NSNull())) != NSPredicate(format: "a == nil") && constant(NSNull()) == constant(NSNull()))
    #expect(key("a").expressionValue(with: ["a": NSNull()], context: nil) is NSNull && key("a").expressionValue(with: [String: Any](), context: nil) == nil)
    #expect(key("a.b").expressionValue(with: ["a": ["b": NSNull()]], context: nil) is NSNull)
    #expect(key("a.b").expressionValue(with: ["a": ["b": NSSet(array: ["x"])]], context: nil) as? Set<String> == ["x"])
    #expect(NSExpression(forVariable: "v").expressionValue(with: nil, context: ["v": NSSet(array: ["x"])]) as? Set<String> == ["x"])
}

// MARK: Printing

@Test func printedAsOnAMac() {
    #expect("\(constant(["x", "y"]))" == #"{"x", "y"}"# && "\(constant(["k": 1]))" == #"{"k" = 1}"# && "\(constant([[1], []] as [[Int]]))" == "{{1}, {}}")
    #expect("\(NSPredicate(format: "a IN %@", ["x", "y"]))" == #"a IN {"x", "y"}"#)
    #expect(NSPredicate(format: "a IN %@ AND b == 'c'", ["x", "y"]).predicateFormat == #"a IN {"x", "y"} AND b == "c""#)
    #expect(NSPredicate(format: "a == %@", Date(timeIntervalSinceReferenceDate: 1.5) as NSDate).predicateFormat.hasPrefix("a == CAST(1.5"))
    let closure = NSCompoundPredicate(orPredicateWithSubpredicates: [NSPredicate { _, _ in true }, NSCompoundPredicate(andPredicateWithSubpredicates: [NSPredicate(format: "a == 1"), NSPredicate(format: "b == 2")])])
    #expect(closure.predicateFormat.hasPrefix("BLOCKPREDICATE") && closure.predicateFormat.contains("a == 1 AND b == 2") && closure.description == closure.predicateFormat, "\(closure)")
    #expect(NSPredicate(format: "a == 1").predicateFormat != NSPredicate(format: "a == 2").predicateFormat)
    for format in ["a == 1 AND b != nil", "a IN {\"x\", \"y\"}", "NOT a BEGINSWITH[c] \"x\"", "a == CAST(1.500000, \"NSDate\")"] {
        let p = NSPredicate(format: format)
        #expect(NSPredicate(format: p.predicateFormat).evaluate(with: ["a": "x", "b": 1]) == p.evaluate(with: ["a": "x", "b": 1]))
    }
}
