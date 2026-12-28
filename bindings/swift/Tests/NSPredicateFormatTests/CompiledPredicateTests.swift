import Foundation
import NSPredicateFormat
import Testing

private typealias Code = CompiledPredicate.Error.Code

private func failure(_ body: () throws -> Any) -> CompiledPredicate.Error? {
    do { _ = try body() } catch { return error as? CompiledPredicate.Error }
    return nil
}

@Test func theExampleOfTheReadme() throws {
    let adults = try CompiledPredicate(format: "%K >= %@ AND name BEGINSWITH[c] $prefix", "age", 18)
    let people: [[String: Any]] = [["name": "Ana", "age": 34], ["name": "amir", "age": 12], ["name": "Ben", "age": 51]]
    #expect(try people.map { try adults.evaluate(with: $0, substitutionVariables: ["prefix": "a"]) } == [true, false, false])
}

@Test func releases() throws {
    #expect(CompiledPredicate.releases.count >= 17)
    let newest = try #require(CompiledPredicate.releases.first { $0.isDefault })
    #expect(newest.channel == "stable" && newest.name == "\(newest.version)-\(newest.build)")
    let p = try CompiledPredicate(format: "a == 1")
    #expect(p.release == newest.name && p.warnings.isEmpty)
    #expect(try CompiledPredicate(format: "a == 1", release: "") == p)
    let old = try CompiledPredicate(format: "a == 1", release: "14.8.7")
    #expect(old.release == "14.8.7-23J520" && old != p && old.hasSameTree(as: p))
    #expect(try old.withRelease(nil) == p)
    #expect(try p.withRelease("14.8.7") == old)
    let near = try CompiledPredicate(format: "a == 1", release: "15.5")
    #expect(near.release == "15.4-24E248" && near.warnings.map(\.code) == [.releaseNotRecorded])
    #expect(failure { try CompiledPredicate(format: "a == 1", release: "nonsense") }?.phase == .release)
}

@Test func errors() throws {
    let bad = try #require(failure { try CompiledPredicate(format: "age >=") })
    #expect(bad.code == .expectedValue && bad.phase == .parse && bad.position == 6)
    #expect(bad.localizedDescription == bad.description && bad.description.hasSuffix("(at 6)"))
    #expect(failure { try CompiledPredicate(format: "%K == 1", 5) }?.code == .formatArgumentKind)
    let p = try CompiledPredicate(format: "name BEGINSWITH 'a'")
    #expect(failure { try p.evaluate(with: ["name": 5]) }?.code == .stringOperatorTypes)
    let detailed = try p.evaluateDetailed(with: ["name": 5])
    #expect(detailed.result == nil && detailed.error?.phase == .evaluate && detailed.release == p.release)
    let unconfirmed = try CompiledPredicate(format: "CAST(now(), 'NSString') == ''", release: "10.5.8").evaluateDetailed(with: nil)
    #expect(unconfirmed.result == false && unconfirmed.warnings.map(\.code) == [.releaseRuleUnconfirmed])
}

@Test func storedAndLoaded() throws {
    let p = try CompiledPredicate(format: "a == %@ AND %K == $v", argumentArray: [Data([1, 2]), "b c"], release: "15.4")
    let loaded = try CompiledPredicate(json: p.json)
    #expect(loaded == p && loaded.hashValue == p.hashValue && loaded.release == p.release)
    #expect(try JSONDecoder().decode([CompiledPredicate].self, from: JSONEncoder().encode([p])) == [p])
    #expect(failure { try CompiledPredicate(json: "{}") }?.code == .compiledInvalid)
    #expect(failure { try CompiledPredicate(json: p.json.replacingOccurrences(of: "$v", with: "$w")) }?.code == .compiledSourceMismatch)
}

@Test func canonicalFormatMakesTheSameTree() throws {
    let arguments: [Any?] = [["x": [1, 2.5, nil, true] as [Any?]], Date(timeIntervalSinceReferenceDate: 0.5), "a b", Double.infinity]
    let p = try CompiledPredicate(format: "a == %@ AND b < %@ AND %K == 'x' AND c == %@", argumentArray: arguments)
    let (format, given) = p.canonicalFormat
    #expect(format == #"a == %@ AND b < %@ AND %K == "x" AND c == %@"# && given.count == 4 && given[2] as? String == "a b")
    #expect(try CompiledPredicate(canonicalFormat: format, argumentArray: given).hasSameTree(as: p))
    #expect(try CompiledPredicate(format: "a==1 && b != nil").description == "a == 1 AND b != nil")
}

@Test func equality() throws {
    let (one, real) = (try CompiledPredicate(format: "a == 1"), try CompiledPredicate(format: "a == 1.0"))
    #expect(one != real)
    #expect(!one.hasSameTree(as: real) && one.isEqual(to: real))
    // as on a Mac, a real past 2^53 is equal to both of two integers that aren't equal to each other
    let large = try ["a == 9007199254740992", "a == 9007199254740993", "a == 9007199254740992.0"].map { try CompiledPredicate(format: $0) }
    #expect(large[0].isEqual(to: large[2]) && large[2].isEqual(to: large[1]) && large[1].isEqual(to: large[1]) && !large[0].isEqual(to: large[1]))
    let nan = try CompiledPredicate(format: "a == %@", Double.nan)
    #expect(nan.isEqual(to: nan) && !nan.isEqual(to: one) && !one.isEqual(to: nan))
}

@Test func substitution() throws {
    let p = try CompiledPredicate(format: "a == $x AND b == $y")
    let half = try p.withSubstitutionVariables(["x": 1])
    #expect(half.warnings.isEmpty)
    #expect(try half.evaluate(with: ["a": 1, "b": 2], substitutionVariables: ["x": 5, "y": 2]))
    #expect(try half.withSubstitutionVariables(["y": 2]).description == "a == 1 AND b == 2")
    #expect(failure { try p.evaluate(with: nil) }?.phase == .evaluate)
}

@Test func batches() throws {
    let p = try CompiledPredicate(format: "SELF < $limit")
    let many = try p.evaluateMany(0..<10_000, substitutionVariables: ["limit": 5000])
    #expect(many.count == 10_000 && many.filter { $0.result == true }.count == 5000)
    // objects of more than a chunk's size, and one that a chunk doesn't hold
    let long = String(repeating: "x", count: 700_000)
    let sizes = try CompiledPredicate(format: "SELF BEGINSWITH 'x'").evaluateMany([long, long, long + long, "y"])
    #expect(sizes.map(\.result) == [true, true, true, false])
    let all = try CompiledPredicate.evaluateAll([p, CompiledPredicate(format: "a.b BEGINSWITH 'c'"), CompiledPredicate(value: true)], with: 3, substitutionVariables: ["limit": 5])
    #expect(all.map(\.result) == [true, nil, true] && all[1].error != nil)
    #expect(try p.evaluateMany([Int]()).isEmpty && CompiledPredicate.evaluateAll([], with: nil).isEmpty)
}

@Test func theTimeOfAPredicate() throws {
    let p = try CompiledPredicate(format: "now() == %@", Date.distantFuture)
    #expect(try p.evaluate(with: nil, now: .distantFuture))
    #expect(try !p.evaluate(with: nil))
    #expect(try p.evaluateMany([1, 2], now: .distantFuture).map(\.result) == [true, true])
    #expect(try CompiledPredicate(format: "now() > %@ AND now() < %@", Date(timeIntervalSinceNow: -60), Date(timeIntervalSinceNow: 60)).evaluate(with: nil))
}

// More predicates than the library remembers, so that some are sent again.
@Test func forgottenPredicates() throws {
    let predicates = try (0..<1500).map { try CompiledPredicate(format: "a == %d", $0) }
    for _ in 0..<2 {
        #expect(try predicates.allSatisfy { p in try p.evaluate(with: ["a": p.canonicalFormat.format.dropFirst(5).description]) == false })
        #expect(try CompiledPredicate.evaluateAll(predicates, with: ["a": 7]).filter { $0.result == true }.count == 1)
        #expect(try predicates[0].evaluateMany([["a": 0], ["a": 1]]).map(\.result) == [true, false])
    }
}

@Test func manyThreads() async throws {
    let p = try CompiledPredicate(format: "a == $x AND b IN {1, 2, 3}")
    try await withThrowingTaskGroup(of: Bool.self) { group in
        for i in 0..<200 {
            group.addTask { try (0..<50).allSatisfy { j in try p.evaluate(with: ["a": i, "b": j], substitutionVariables: ["x": i]) == (1...3).contains(j) } }
        }
        for try await right in group { #expect(right) }
    }
}
