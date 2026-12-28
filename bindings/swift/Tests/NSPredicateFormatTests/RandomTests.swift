import Foundation
import NSPredicateFormat
import Testing

// true for about half of all seeds, so what many of them give tells two seeds apart
private func coin() throws -> CompiledPredicate { try CompiledPredicate(format: "randomn:(2) == 0") }

private let none = [Int?](repeating: nil, count: 200)

@Test func theSameSeedGivesTheSameNumbers() throws {
    for (format, expected) in [("randomn:(1000) == 718", true), ("random() == 0.5665615750476718", true), ("randomn:(1000) == 719", false)] {
        let p = try CompiledPredicate(format: format)
        #expect(try p.evaluate(with: nil, random: 1) == expected)
        #expect(try p.evaluateDetailed(with: nil, random: 1).result == expected)
        #expect(try p.evaluateMany([nil as Int?], random: 1)[0].result == expected)
        #expect(try CompiledPredicate.evaluateAll([p], with: nil, random: 1)[0].result == expected)
    }
    let random = try CompiledPredicate.Expression(format: "random()")
    #expect(try random.expressionValue(with: nil, random: 1) as? Double == 0.5665615750476718)
    #expect(try random.expressionValue(with: nil) as? Double != 0.5665615750476718)
}

@Test func withoutASeedTwoCallsDiffer() throws {
    let p = try coin()
    let calls: [() throws -> [Bool?]] = [
        { try none.map { try p.evaluate(with: $0) } },
        { try p.evaluateMany(none).map(\.result) },
        { try CompiledPredicate.evaluateAll(none.map { _ in p }, with: nil).map(\.result) },
    ]
    for call in calls {
        let first = try call()
        #expect(first.contains(true) && first.contains(false))
        #expect(try call() != first)
    }
}

@Test func theItemAtAPlaceInABatchHasTheSeedAndThePlace() throws {
    let p = try coin()
    for seed in [0, 5, UInt64.max - 100, UInt64.max] {
        let expected: [Bool?] = try none.indices.map { try p.evaluate(with: nil, random: seed &+ UInt64($0)) }
        #expect(try p.evaluateMany(none, random: seed).map(\.result) == expected)
        #expect(try CompiledPredicate.evaluateAll(none.map { _ in p }, with: nil, random: seed).map(\.result) == expected)
    }
}

@Test func aBatchThatIsSplitGivesWhatOneThatIsntDoes() throws {
    let p = try coin()
    let many = [Int?](repeating: nil, count: 5000)
    let whole = try p.evaluateMany(many, random: 9).map(\.result)
    // by the size of the items and not by their number
    let large = [[String: String]](repeating: ["text": String(repeating: "x", count: 700_000)], count: 5)
    #expect(try p.evaluateMany(large, random: 9).map(\.result) == Array(whole[..<5]))
    #expect(try p.evaluateMany(many[..<100], random: 9 + 4096).map(\.result) == Array(whole[4096..<4196]))
    #expect(try CompiledPredicate.evaluateAll(many.map { _ in p }, with: nil, random: 9).map(\.result) == whole)
}

@Test func aPredicateThatTheLibraryHasForgottenKeepsItsPlace() throws {
    // more predicates than the library remembers
    let predicates = try (0..<1500).map { try CompiledPredicate(format: "randomn:(2) == 0 AND %d == %d", $0, $0) }
    let expected: [Bool?] = try predicates.indices.map { try predicates[$0].evaluate(with: nil, random: 3 + UInt64($0)) }
    for _ in 0..<2 {
        #expect(try CompiledPredicate.evaluateAll(predicates, with: nil, random: 3).map(\.result) == expected)
    }
}
