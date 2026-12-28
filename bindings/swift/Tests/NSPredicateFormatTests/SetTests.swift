// What a predicate does with a set is what it does on a Mac. An NSOrderedSet is an array here, so an answer about one is either that of a Mac or an error.
import Foundation
import Testing

@testable import _NSPredicateFormatCore

// A Set in an order of its own each time.
private func shuffled<T: Hashable>(_ items: [T]) -> Set<T> {
    var set = Set<T>(minimumCapacity: Int.random(in: 0...200))
    for item in items.shuffled() { set.insert(item) }
    return set
}

@Test func equalSetsAreEqualInAnyOrder() throws {
    let names = ["k", "z", "name", "a", "b"], many = (0..<20).map { "key\($0)" }
    func members(_ keys: [String]) -> [[String: Int]] {
        (0..<4).map { i in
            var member = [String: Int](minimumCapacity: Int.random(in: 0...100))
            for (n, key) in keys.enumerated().shuffled() { member[key] = i % (n + 1) + (n == keys.count - 1 ? i * 10 : 0) }
            return member
        }
    }
    let equal = try CompiledPredicate(format: "s == t"), isIn = try CompiledPredicate(format: "s IN l AND NOT s != t"), mixed = try CompiledPredicate(format: "s == t AND ANY s.k == 0")
    for round in 0..<60 {
        for keys in [names, many + ["k"]] {
            let sets: [() -> Any] = [
                { shuffled(members(keys)) }, { NSSet(array: members(keys).map { NSDictionary(dictionary: $0) }.shuffled()) }, { NSSet(array: members(keys).shuffled()) },
                { NSSet(array: members(keys).map { NSDictionary(dictionary: ["k": 0, "list": [$0]]) }.shuffled()) }, { NSSet(array: members(keys).map { NSDictionary(dictionary: ["k": 0, "set": shuffled([$0, ["other": 1]])]) }.shuffled()) },
            ]
            for (i, set) in sets.enumerated() {
                let object: [String: Any] = ["s": set(), "t": set(), "l": [set()]]
                for p in [equal, isIn, mixed] { #expect(try p.evaluate(with: object), "\(round), \(i), \(p)") }
                #expect(try CompiledPredicate(format: "s == %@", set()).evaluate(with: object) && CompiledPredicate(format: "s == $v").withSubstitutionVariables(["v": set()]).evaluate(with: object))
                #expect(try CompiledPredicate(format: "s == %@", set()) == CompiledPredicate(format: "s == %@", set()))
            }
        }
    }
}

@Test func numbersInSetsGoByTheirValue() throws {
    let equal: [(Any, Any)] = [
        (NSSet(array: [10, 9.0, 2.5]), NSSet(array: [10.0, 9, 2.5])), (NSSet(array: [true, 0]), NSSet(array: [1, false])), (NSSet(array: [-1, -10.0, -0.5, 1e300]), NSSet(array: [-1.0, -10, -0.5, 1e300])),
        (NSSet(array: [[10, 9.0], [9.0, 1]]), NSSet(array: [[9, 1.0], [10.0, 9]])), (NSSet(array: [["a": 10], ["a": 9.0]]), NSSet(array: [["a": 9], ["a": 10.0]])),
        (NSSet(array: [NSSet(array: [10, 9.0]), NSSet(array: [2])]), NSSet(array: [NSSet(array: [9, 10.0]), NSSet(array: [2.0])])), (NSSet(array: ["b", 1, "a", 2.0]), NSSet(array: ["a", "b", 1.0, 2])),
        (NSSet(array: [Int64.max, Int64.max - 1, Int64.min]), NSSet(array: [Int64.min, Int64.max - 1, Int64.max])), (NSSet(array: [9_007_199_254_740_993, 9_007_199_254_740_992]), NSSet(array: [9_007_199_254_740_992, 9_007_199_254_740_993])),
        (Set([Decimal(string: "2.5")!, 10]), NSSet(array: [10, 2.5])), (Set<AnyHashable>([1.0, 2, "a"]), NSSet(array: ["a", 2.0, 1])),
    ]
    for (a, b) in equal {
        let p = try CompiledPredicate(format: "a == b")
        for _ in 0..<2 { #expect(try p.evaluate(with: ["a": a, "b": b]), "\(a) \(b)") }
        #if canImport(Darwin)
        #expect(NSPredicate(format: "a == b").evaluate(with: ["a": a, "b": b]), "\(a), \(b)")
        #endif
    }
    #expect(try !CompiledPredicate(format: "a == b").evaluate(with: ["a": NSSet(array: [10, 9.5]), "b": NSSet(array: [10, 9])]))
}

private func member(_ values: [String: Any]) -> NSDictionary { NSDictionary(dictionary: values) }

nonisolated(unsafe) private let team: [String: Any] = [
    "team": NSSet(array: [member(["name": "Ana", "age": 34, "tags": Set([1, 2])]), member(["name": "Bo", "age": 34, "tags": Set([3])])]), "other": NSSet(array: [member(["name": "Ana", "age": 1]), member(["name": "Bo", "age": 2])]),
    "gaps": NSSet(array: [member(["k": 1]), member(["z": 2])]), "ages": Set([1, 10, 100]), "same": NSSet(array: [100.0, 10, 1]), "list": [1, 10, 100], "sets": Set([Set([1, 2]), Set([3])]), "rows": [["tags": Set([1, 2]), "l": [1, 1]], ["tags": Set([3]), "l": [2]]] as [[String: Any]], "lists": [Set([1, 2]), Set([3])], "ordered": NSOrderedSet(array: [3, 1, 2]), "holder": ["o": NSOrderedSet(array: [3, 1, 2])], "holders": [["o": NSOrderedSet(array: [3, 1, 2])]], "nested": [NSOrderedSet(array: [3, 1, 2])], "nestedset": NSSet(array: [NSOrderedSet(array: [3, 1, 2])]),
    "steps": NSOrderedSet(array: [member(["k": 1, "z": 1]), member(["k": 1]), member(["k": 2])]),
    "d": member(["ages": Set([1, 10, 100])]), "names": Set(["Ana", "Bo"]), "empty": Set<Int>(), "name": "Ana", "n": 1,
]
nonisolated(unsafe) private let given: [String: Any] = ["h": ["o": [3, 1, 2]], "l": [3, 1, 2], "ls": [[3, 1, 2]], "ages": Set([100, 10, 1]), "names": Set(["Bo", "Ana"]), "list": [1, 10, 100]]

// Every way to ask a predicate about a small object and a large one.
private func answers(_ format: String, _ arguments: [Any]) -> [Result<Bool, any Error>] {
    func result(_ evaluations: @autoclosure () throws -> [CompiledPredicate.Evaluation], _ i: Int) -> Result<Bool, any Error> {
        Result {
            let evaluation = try evaluations()[i]
            if let error = evaluation.error { throw error }
            return evaluation.result!
        }
    }
    var all: [Result<Bool, any Error>] = []
    let large = team.merging(["pad": String(repeating: "x", count: 600)]) { $1 }
    let p = Result { try CompiledPredicate(format: format, argumentArray: arguments) }
    for object in [team, large, team] {
        all.append(Result { try p.get().evaluate(with: object, substitutionVariables: given) })
        all.append(Result { try CompiledPredicate(node: p.get().node).evaluate(with: object, substitutionVariables: given) })
        all.append(Result { try p.get().withSubstitutionVariables(given).evaluate(with: object) })
        all.append(Result { try p.get().withRelease("14.8.7").evaluate(with: object, substitutionVariables: given) })
        all.append(result(try p.get().evaluateMany([object, object], substitutionVariables: given), 1))
        all.append(result(try CompiledPredicate.evaluateAll([CompiledPredicate(format: "n == 1"), p.get()], with: object, substitutionVariables: given), 1))
        all.append(Result { try p.get().appleResult(with: object, substitutionVariables: given) })
    }
    return all
}

@Test func aSetIsWhatItIsOnAMac() throws {
    for (format, arguments, expected) in [
        ("ages == same", [], true), ("ages != same", [], false), ("ages == $ages", [], true), ("ages == %@", [Set([10, 1, 100])], true), ("d.ages == ages", [], true), ("ages == empty", [], false), ("ages == nil", [], false), ("team.name == nil", [], false),
        ("ages == %@", [Set([10, 1])], false), ("ages IN sets", [], false), ("%@ IN sets", [Set([2, 1])], true), ("sets CONTAINS %@", [Set([3.0])], true), ("ANY sets == %@", [Set([3])], true), ("ANY team.tags == %@", [Set([2, 1])], true), ("SELF.ages IN {$ages}", [], true),
        ("10 IN ages", [], true), ("n IN %@", [Set([1, 2])], true), ("ages CONTAINS 5", [], false), ("name IN team.name", [], true), ("team.name CONTAINS 'Cy'", [], false), ("ANY team.name == 'Bo'", [], true), ("ANY team.name IN names", [], true), ("ALL team.name IN %@", [["Ana", "Bo"]], true),
        ("ANY team.age != 34", [], false), ("ALL team.age == 34", [], true), ("NONE team.name BEGINSWITH 'C'", [], true), ("ANY gaps.k == 1", [], true), ("ANY gaps.k IN list", [], true), ("ANY gaps.k == nil", [], false), ("2 IN gaps.z", [], true),
        ("team.@count == 2", [], true), ("ages[SIZE] == 3", [], true), ("count:(ages) == 3", [], true), ("sum:(ages) == 111", [], true), ("max:(ages) == 100", [], true), ("max:(team.age) == 34", [], true), ("team.@sum.age == 68", [], true), ("team.@max.age == 34 AND team.@avg.age == 34", [], true),
        ("SUBQUERY(team, $x, $x.age == 34).@count == 2", [], true), ("SUBQUERY(team, $x, $x.tags == %@).@count == 1", [Set([3])], true), ("SUBQUERY(team, $x, $x.tags.@count == 2).@count == 1", [], true), ("SUBQUERY(team, $x, NOT $x.name IN names).@count == 0", [], true),
        ("(lists)[1] == %@", [Set([3])], true), ("lists == lists", [], true),
        // what the items have under a key is a set too
        ("team.name == names", [], true), ("team.name != names", [], false), ("team.name == %@", [Set(["Ana", "Bo"])], true), ("team.name == other.name", [], true), ("$names == team.name", [], true), ("team.name IN {names}", [], true),
        // no array is equal to a set
        ("ages == list", [], false), ("ages != %@", [[1, 10, 100]], true), ("$list == ages", [], false), ("list == %@", [Set([1, 10, 100])], false), ("ages == {1, 10, 100}", [], false), ("list IN %@", [[Set([1, 10, 100])]], false), ("d == %@", [["ages": [1, 10, 100]]], false), ("SUBQUERY(team, $x, $x.tags == {1, 2}).@count == 0", [], true),
        // equal ones count once
        ("team.age.@count == 1", [], true), ("(team.age)[SIZE] == 1", [], true), ("count:(team.age) == 1", [], true), ("sum:(team.age) == 34", [], true), ("SUBQUERY(team.age, $x, $x == 34).@count == 1", [], true),
        // an index asks whether it is one of the items
        ("(ages)[10] == 10", [], true), ("(ages)[5] == nil", [], true), ("(SUBQUERY(team, $x, $x.age == 34))[0].age == 34", [], true),
        // a key that isn't there is left out
        ("ALL gaps.k == 1", [], true), ("ANY gaps.k != 1", [], false), ("ANY gaps.k > 1", [], false), ("max:(gaps.k) == 1", [], true), ("gaps.k.@count == 1", [], true),
        ("(ordered)[0] == 3 AND (ordered)[SIZE] == 3 AND (ordered)[LAST] == 2", [], true), ("ANY ordered == 3 AND 2 IN ordered AND ordered.@count == 3 AND sum:(ordered) == 6", [], true), ("ordered == nil", [], false), ("ALL ordered > 0 AND ANY ordered > 2 AND ordered CONTAINS 1 AND NOT 5 IN ordered AND average:(ordered) == 2", [], true),
        ("SUBQUERY(steps, $x, $x.k == 1).@count == 2 AND steps.@count == 3 AND steps.@sum.k == 4 AND (steps)[1].k == 1", [], true), ("ANY steps.k == 2 AND 2 IN steps.k AND NOT 3 IN steps.k", [], true), ("ANY steps.z == 1", [], true), ("ANY holder.o == 3 AND holder.o.@count == 3 AND SUBQUERY(holders, $x, ANY $x.o == 3).@count == 1 AND SUBQUERY(holders, $x, $x.o.@count == 3 AND 1 IN $x.o AND ($x.o)[0] == 3).@count == 1", [], true),
    ] as [(String, [Any], Bool)] {
        for (i, answer) in answers(format, arguments).enumerated() { #expect(try answer.get() == expected, "\(format), \(i)") }
        #if canImport(Darwin)
        #expect(NSPredicate(format: format, argumentArray: arguments).evaluate(with: team, substitutionVariables: given) == expected, "\(format)")
        #endif
    }
}

// What UNION, TERNARY, subscripts and := make has to be read like what they make it of.
@Test func setsMadeOfOthers() throws {
    for (format, arguments, expected) in [
        ("(ages UNION {2}).@count == 4 AND (ages UNION list) == same", [], true), ("(ages INTERSECT {1, 2, 10.0}).@count == 2 AND (ages MINUS list).@count == 0", [], true), ("(ages MINUS $list) == empty", [], true), ("(ages UNION d.ages) == same AND (names INTERSECT $names) == names", [], true),
        ("(sets UNION lists).@count == 2 AND (sets MINUS lists) == empty", [], true), ("(sets INTERSECT %@) == sets", [[Set([2, 1]), Set([3])]], true), ("(%@ UNION list) == ages", [Set([1])], true), ("ANY (sets UNION {$ages}) == same", [], true), ("$ages IN (sets UNION {ages})", [], true),
        ("(team UNION other).@count == 4 AND (team INTERSECT other).@count == 0", [], true), ("ANY (team UNION other).age == 2 AND NOT ANY (team MINUS team).age > 0", [], true), ("(team UNION other).name == names", [], true), ("(team UNION d).@count == 3 AND (empty UNION team) == team", [], true),
        ("(gaps UNION other).k == {1}", [], false), ("(gaps UNION other).k.@count == 1", [], true), ("sum:((ages UNION (empty UNION {5}))) == 116", [], true), ("SUBQUERY(team, $x, ($x.tags INTERSECT {1}).@count == 1).@count == 1", [], true),
        ("rows.@unionOfSets.tags.@count == 3 AND ANY rows.@unionOfSets.tags == 3", [], nil), ("count:(rows.@unionOfArrays.l) == 3 AND 2 IN rows.@unionOfArrays.l AND count:(rows.@unionOfObjects.l) == 2 AND count:(rows.@distinctUnionOfArrays.l) == 2", [], true), ("count:(rows.@unionOfSets.tags) == 3 AND 3 IN rows.@distinctUnionOfSets.tags AND ANY rows.@unionOfObjects.tags == %@", [Set([2, 1])], true), ("3 IN team.@distinctUnionOfSets.tags AND (team.@distinctUnionOfSets.tags INTERSECT {3, 4}).@count == 1", [], true), ("count:(team.@distinctUnionOfObjects.age) == 1 AND 'Bo' IN team.@distinctUnionOfObjects.name", [], true),
        ("TERNARY(n == 1, ages, empty) == same AND TERNARY(n == 2, ages, empty) == empty", [], true), ("TERNARY(ANY team.age == 34, team, other).@count == 2 AND ANY TERNARY(name == 'Bo', team, other).age == 2", [], true), ("(TERNARY(n == 1, ages, empty) UNION TERNARY(n == 1, {5}, {6})).@count == 4", [], true),
        ("(list)[n] == 10 AND (list)[$l[1]] == 10 AND (lists)[n - 1] == %@", [Set([1, 2])], true), ("(lists)[TERNARY(n == 1, 1, 0)].@count == 1 AND (d)[name] == nil", [], true),
        ("(n | 6) == 7 AND (list)[n ^ 1] == 1 AND ((ages UNION {n << 1}).@count & 4) == 4", [], true),
        // an ordered set gives its items to another set, and has a place for each
        ("(ages UNION ordered).@count == 5 AND (ordered UNION ages).@count == 5", [], true), ("(ages INTERSECT ordered) == %@ AND (ordered MINUS ages) == %@", [Set([1]), Set([2, 3])], true), ("(ordered UNION ordered) == {3, 1, 2}", [], false), ("(ages INTERSECT holder.o).@count == 1 AND 3 IN (ages UNION holder.o)", [], true),
        ("(ages MINUS TERNARY(n == 1, ordered, empty)).@count == 2", [], true), ("(ages UNION (steps INTERSECT ages)) == ages AND ANY (steps UNION team).k == 2", [], true), ("sum:((ordered UNION {4})) == 10 AND SUBQUERY(ordered UNION ages, $x, $x > 2).@count == 3", [], true), ("(ordered)[n] == 1 AND (ordered)[$l[1]] == 1 AND (steps)[n + 1].k == 2 AND (holder.o)[n - 1] == 3", [], true),
        ("TERNARY(n == 1, ordered, empty).@count == 3 AND ANY TERNARY(n == 1, holder.o, empty) == 2", [], true),
    ] as [(String, [Any], Bool?)] {
        for (i, answer) in answers(format, arguments).enumerated() {
            guard let expected else {
                #expect(throws: (any Error).self, "\(format), \(i)") { try answer.get() }
                continue
            }
            #expect((try? answer.get()) == expected, "\(format), \(i): \(answer)")
        }
        #if canImport(Darwin)
        if let expected { #expect(NSPredicate(format: format, argumentArray: arguments).evaluate(with: team, substitutionVariables: given) == expected, "\(format)") }
        #endif
    }
}

private let message = "an NSOrderedSet is an array to this library, which can have another answer here than on a Mac"

// Most of these have another answer on a Mac than with an array in the place of the NSOrderedSet, or with other values in it.
@Test func whatAnOrderedSetCannotDo() throws {
    for (format, arguments, onAMac) in [
        ("ordered == {3, 1, 2}", [], false), ("ordered != %@", [[3, 1, 2]], true), ("$l == ordered", [], false), ("ordered IN {{3, 1, 2}}", [], false), ("%@ CONTAINS ordered", [[[3, 1, 2]]], false), ("ANY $ls == ordered", [], false), ("{ordered} CONTAINS $l", [], false), ("$l IN {ordered}", [], false),
        ("SUBQUERY(ages, $x, ordered == $l).@count == 1", [], nil), ("steps.k == %@", [[1, 1, 2]], false), ("steps.k == steps.k", [], true), ("ordered == ordered", [], true), ("ordered == ages", [], false),
        ("steps.k.@count == 2", [], true), ("(steps.k)[SIZE] == 2", [], true), ("count:(steps.k) == 2", [], true), ("sum:(steps.k) == 3", [], true), ("(steps.k)[1] == 2", [], true), ("SUBQUERY(steps.k, $x, $x == 1).@count == 1", [], true), ("ANY steps.k == 1 AND steps.k.@count == 2", [], true),
        ("ALL steps.z == 1", [], true), ("ANY steps.z != 1", [], false), ("ANY steps.z > 1", [], false), ("ALL steps.k > 0", [], true),
        ("1 BETWEEN ordered", [], nil), ("max:(ordered) == 3", [], nil), ("CAST(ordered, 'NSString') == 'x'", [], nil), ("steps.k[SIZE] == 2", [], nil),
        // what the items of others have, and one that can be the value of a TERNARY or an item of a set
        ("(ages UNION steps.k).@count == 4", [], true), ("(ages UNION {ordered}).@count == 4", [], true), ("count:(holders.@unionOfObjects.o) == 1 AND ANY holders.@unionOfObjects.o == $l", [], false), ("TERNARY(n == 1, ordered, $l) == $l", [], false), ("(nested)[n - 1] == $l", [], false), ("ANY (sets UNION nested) == $l", [], false),
        // inside of something else
        ("holder == $h", [], false), ("ANY holder.o == 3 AND holder == $h", [], false), ("ANY holders.o == $l", [], false), ("ANY nested == $l", [], false), ("$l IN nested", [], false), ("holders.o CONTAINS $l", [], false), ("sets CONTAINS 1 OR nestedset.@count == 1 AND $l IN nestedset", [], false),
    ] as [(String, [Any], Bool?)] {
        for (i, answer) in answers(format, arguments).enumerated() {
            let error = #expect(throws: CompiledPredicate.ValueError.self, "\(format), \(i)") { try answer.get() }
            #expect(error?.message.contains(message) == true, "\(format), \(i): \(String(describing: error))")
        }
        #if canImport(Darwin)
        if let onAMac { #expect(NSPredicate(format: format, argumentArray: arguments).evaluate(with: team, substitutionVariables: given) == onAMac, "\(format)") }
        #endif
    }
    #expect(try CompiledPredicate.Expression(format: "ordered").expressionValue(with: team) as? [Int] == [3, 1, 2])
    for format in ["steps.k", "noindex:(ordered)", "(nested)[0]", "holder"] {
        #expect((#expect(throws: CompiledPredicate.ValueError.self, "\(format)") { try CompiledPredicate.Expression(format: format).expressionValue(with: team) })?.message.contains(message) == true)
    }
}

// What an assignment makes can be read as anything afterwards, so all of the object is, and an ordered set anywhere in it is one too many.
@Test func anOrderedSetNextToAnAssignment() throws {
    let p = try CompiledPredicate(format: "($x := n) == 1 AND $x == 1")
    for _ in 0..<2 {
        #expect((#expect(throws: CompiledPredicate.ValueError.self) { try p.evaluate(with: team) })?.message.contains(message) == true)
        #expect(try p.evaluate(with: ["n": 1, "pad": String(repeating: "x", count: 600)], substitutionVariables: ["other": NSOrderedSet(array: [1])]))
    }
}

// One in a predicate would be stored as something else.
@Test func anOrderedSetIsNoConstant() throws {
    let set = NSOrderedSet(array: [1])
    for made in [
        { _ = try CompiledPredicate(format: "a == %@", set) }, { _ = try CompiledPredicate(format: "a == %@", [["k": set]]) }, { _ = try CompiledPredicate(format: "a == $v").withSubstitutionVariables(["v": set]) }, { _ = try CompiledPredicate.Constant(set) }, { _ = try CompiledPredicate.Expression(format: "%@", set) },
    ] as [() throws -> Void] {
        #expect((#expect(throws: CompiledPredicate.ValueError.self, performing: made))?.message.contains(message) == true)
    }
    #expect(try CompiledPredicate(format: "a IN %@", set.array).evaluate(with: ["a": 1]) && CompiledPredicate(format: "1 IN $v").evaluate(with: nil, substitutionVariables: ["v": set]))
}

// An error is in the evaluation that it belongs to where the library has it, and ends all of them where this package does.
@Test func theErrorOfOneEvaluation() throws {
    let p = try CompiledPredicate(format: "median:(a) == 2"), objects: [[String: Any]] = [["a": [1, 2, 3]], ["a": Set([1, 2, 3])]]
    let all = try p.evaluateMany(objects)
    #expect(all[0].result == true && all[1].result == nil && all[1].error?.message.contains("median:") == true, "\(all)")
    let both = try CompiledPredicate.evaluateAll([CompiledPredicate(value: true), p], with: objects[1])
    #expect(both[0].result == true && both[1].error != nil)
    let q = try CompiledPredicate(format: "a == b"), ordered: [String: Any] = ["a": NSOrderedSet(array: [1]), "b": [1]]
    #expect((#expect(throws: CompiledPredicate.ValueError.self) { try q.evaluateMany([["a": 1, "b": 1], ordered]) })?.message.hasPrefix("object 1: key a: \(message)") == true)
    #expect((#expect(throws: CompiledPredicate.ValueError.self) { try CompiledPredicate.evaluateAll([CompiledPredicate(value: true), q], with: ordered) })?.message.hasPrefix("key a: \(message)") == true)
}

private struct Person: PredicateObject, Hashable {
    let name: String, age: Int?
    var predicateValues: [String: Any?] { ["name": name, "age": age] }
}

// The items of a Set of a type of your own are read by their keys.
@Test func setsOfYourOwnType() throws {
    let people = [Person(name: "Ana", age: 34), Person(name: "Bo", age: nil), Person(name: "Cy", age: 3), Person(name: "Di", age: 3)]
    for _ in 0..<20 {
        let object: [String: Any] = ["s": shuffled(people), "t": shuffled(people), "ages": Set([3, 34])]
        // a key that is nil is one that isn't there
        for format in ["s == t AND ANY s.name == 'Bo' AND s.@count == 4", "s.name == t.name AND s.age == ages", "ALL s.age > 1 AND s.age.@count == 2 AND s.@sum.age == 40", "SUBQUERY(s, $x, $x.age == nil).@count == 1 AND SUBQUERY(s, $x, $x IN t).@count == 4"] {
            let p = try CompiledPredicate(format: format)
            for _ in 0..<2 { #expect(try p.evaluate(with: object), "\(format)") }
        }
    }
}

// A property that is an NSNull is in the set of what the items have under the key, and one that is nil isn't.
@Test func nullsInASet() throws {
    struct Row: PredicateObject, Hashable {
        let k: Int?, isNull: Bool
        var predicateValues: [String: Any?] { ["k": isNull ? NSNull() : k] }
    }
    let rows = [Row(k: 1, isNull: false), Row(k: nil, isNull: true), Row(k: nil, isNull: false)]
    let dictionaries = NSSet(array: [["k": 1], ["k": NSNull()], [:]] as [[String: Any]])
    for (set, list) in [(Set(rows) as Any, rows as Any), (dictionaries, dictionaries.allObjects)] {
        for (format, expected) in [("s.k.@count == 2 AND s.@count == 3 AND l.k.@count == 3", true), ("ALL s.k == 1", false), ("ANY s.k == 1 AND ANY l.k == 1", true)] {
            #expect(try CompiledPredicate(format: format).evaluate(with: ["s": set, "l": list]) == expected, "\(format)")
        }
    }
    #if canImport(Darwin)
    #expect(NSPredicate(format: "s.k.@count == 2 AND s.@count == 3 AND l.k.@count == 3").evaluate(with: ["s": dictionaries, "l": dictionaries.allObjects]))
    #expect(!NSPredicate(format: "ALL s.k == 1").evaluate(with: ["s": dictionaries]))
    #endif
}

// Counting the items of a set needs none of what is in them.
@Test func aSetThatIsCountedIsNotRead() throws {
    struct Closed: PredicateObject, Hashable {
        let id: Int
        var predicateValues: [String: Any?] { ["id": id, "unreadable": UInt64.max] }
    }
    let set = Set((0..<10).map(Closed.init))
    for format in ["s.@count == 10", "count:(s) == 10", "(s)[SIZE] == 10", "s.id.@count == 10", "ANY s.id == 3"] {
        let p = try CompiledPredicate(format: format)
        // the second time it is known what it reads
        for _ in 0..<2 { #expect(try p.evaluate(with: ["s": set, "pad": String(repeating: "x", count: 600)]), "\(format)") }
    }
}

@Test func aSetInAStoredPredicate() throws {
    let object = ["a": Set([1, 2]), "b": [1, 2]] as [String: Any]
    let ofSet = try CompiledPredicate(format: "a == %@", Set([1, 2])), ofArray = try CompiledPredicate(format: "a == %@", [1, 2])
    #expect(try ofSet != ofArray && ofSet.node != ofArray.node && ofSet.evaluate(with: object) && !ofArray.evaluate(with: object))
    let (format, arguments) = ofSet.canonicalFormat
    for p in try [
        CompiledPredicate(json: ofSet.json), JSONDecoder().decode(CompiledPredicate.self, from: JSONEncoder().encode(ofSet)), CompiledPredicate(format: format, argumentArray: arguments), CompiledPredicate(node: ofSet.node), ofSet.withRelease("14.8.7"),
        CompiledPredicate(format: "a == $v").withSubstitutionVariables(["v": Set([2, 1])]), CompiledPredicate(node: .comparison(.init(leftExpression: .keyPath("a"), rightExpression: .constantValue(.init(Set([2, 1]))), type: .equalTo))),
    ] {
        #expect(try p.evaluate(with: object) && p.node == ofSet.node && p.node.hashValue == ofSet.node.hashValue, "\(p)")
    }
}

@Test func theValueOfASet() throws {
    func value(_ format: String) throws -> Any? { try CompiledPredicate.Expression(format: format).expressionValue(with: team) }
    #expect(try value("ages") as? Set<Int> == [1, 10, 100] && value("team.name") as? Set<String> == ["Ana", "Bo"] && value("team.age") as? Set<Int> == [34] && value("sets") as? Set<Set<Int>> == [[1, 2], [3]])
    #expect(try value("SUBQUERY(ages, $x, $x == 10)") as? [Int] == [10] && (value("team") as? Set<AnyHashable>)?.count == 2)
    guard case .constantValue(let constant) = try CompiledPredicate.Expression(format: "%@", Set(["a"])) else { throw CocoaError(.coderInvalidValue) }
    #expect(constant.value as? Set<String> == ["a"])
}

// MARK: Which nodes are equal

private func constant(_ json: String) throws -> CompiledPredicate.Constant {
    try Array(#"{"nodes":[{"constant_value":{"constant_value":\#(json)}}],"root":0}"#.utf8).withUnsafeBufferPointer {
        var reader = JSONReader($0)
        return try Tree.read(&reader).constant(0)
    }
}

private func written(_ constant: CompiledPredicate.Constant) throws -> String { String(decoding: try CompiledPredicate.Expression.constantValue(constant).tree.view(), as: UTF8.self) }

// Every pair that all of the languages share.
@Test func equalNodesAreEqualInEveryLanguage() throws {
    let root = (0..<5).reduce(URL(fileURLWithPath: #filePath)) { url, _ in url.deletingLastPathComponent() }
    // a line each, since JSONSerialization doesn't keep every number
    let lines = try String(contentsOf: root.appendingPathComponent("spec/foundation/nspredicate/fixtures/node-equality.json"), encoding: .utf8).split(separator: "\n").filter { $0.hasPrefix("{") }
    #expect(lines.count >= 35)
    for line in lines {
        func part(_ start: String, _ end: String) -> String { String(line[line.range(of: start)!.upperBound..<line.range(of: end)!.lowerBound]) }
        let a = try constant(part(#"{"a":"#, #","b":"#)), b = try constant(part(#","b":"#, #","equal":"#)), areEqual = part(#""equal":"#, #","hash_a":"#) == "true"
        #expect((a == b) == areEqual && (b == a) == areEqual, "\(line)")
        func hash(_ constant: CompiledPredicate.Constant) -> String { CompiledPredicate.Expression.constantValue(constant).tree.hash.hexadecimal }
        #expect(hash(a) == part(#""hash_a":""#, #"","hash_b"#) && hash(b) == part(#""hash_b":""#, #"","id"#), "\(line)")
        #expect(!areEqual || a.hashValue == b.hashValue)
    }
}

extension UInt64 {
    fileprivate var hexadecimal: String { String(repeating: "0", count: leadingZeroBitCount / 4 - (self == 0 ? 1 : 0)) + String(self, radix: 16) }
}

// Dates are compared in the form that the library writes, with all nine digits, and written as they were.
@Test func datesInANode() throws {
    for (a, b, areEqual) in [
        (#"{"date":"2026-01-01T02:00:00.500+02:00"}"#, #"{"date":"2026-01-01T00:00:00.5Z"}"#, true),
        (#"{"date":"2026-01-01T05:30:00.123456789+05:30"}"#, #"{"date":"2026-01-01T00:00:00.123456789Z"}"#, true),
        (#"{"date":"2026-01-01T00:00:00.000000000Z"}"#, #"{"date":"2026-01-01T00:00:00Z"}"#, true),
        (#"{"date":"2026-01-01t00:00:00z"}"#, #"{"date":"2026-01-01T00:00:00Z"}"#, true),
        (#"{"date":"2025-12-31T23:00:00-01:00"}"#, #"{"date":"2026-01-01T00:00:00Z"}"#, true),
        (#"{"date":"2024-02-28T23:00:00-02:00"}"#, #"{"date":"2024-02-29T01:00:00Z"}"#, true),
        (#"{"date":"2026-12-31T23:59:60Z"}"#, #"{"date":"2027-01-01T00:00:00Z"}"#, true),
        (#"{"date":"0000-01-01T01:00:00+01:00"}"#, #"{"date":"0000-01-01T00:00:00Z"}"#, true),
        (#"{"date":"0001-01-01T00:00:00+00:01"}"#, #"{"date":"0000-12-31T23:59:00Z"}"#, true),
        (#"{"date":"9999-12-31T22:00:00.9-01:59"}"#, #"{"date":"9999-12-31T23:59:00.9Z"}"#, true),
        (#"[{"date":"2026-01-01T02:00:00.500+02:00"}]"#, #"[{"date":"2026-01-01T00:00:00.5Z"}]"#, true),
        (#"{"dictionary":{"d":{"date":"2026-01-01T02:00:00.500+02:00"}}}"#, #"{"dictionary":{"d":{"date":"2026-01-01T00:00:00.5Z"}}}"#, true),
        (#"{"set":[{"date":"2026-01-01T02:00:00.500+02:00"},{"date":"2026-01-01T00:00:00.5Z"}]}"#, #"{"set":[{"date":"2026-01-01T00:00:00.5Z"}]}"#, true),
        (#"{"date":"2026-01-01T01:00:00.123456789+01:00"}"#, #"{"date":"2026-01-01T00:00:00.123456788Z"}"#, false),
        (#"{"date":"2026-01-01T00:00:00+01:00"}"#, #"{"date":"2026-01-01T00:00:00Z"}"#, false),
        (#"{"dictionary":{"date":"2026-01-01T02:00:00+02:00"}}"#, #"{"dictionary":{"date":"2026-01-01T00:00:00Z"}}"#, false),
    ] {
        let (x, y) = (try constant(a), try constant(b))
        #expect((x == y) == areEqual && (y == x) == areEqual && (x.hashValue == y.hashValue) == areEqual, "\(a) \(b)")
        #expect(try written(x).contains(a) && written(y).contains(b), "\(a) \(b)")
        // a value has the digits that a Date has room for
        if a.hasPrefix("{\"date\""), let (d, e) = (x.value, y.value) as? (Date, Date) { #expect(!areEqual || d == e, "\(a) \(b)") } else { #expect(!a.hasPrefix("{\"date\"")) }
    }
}

// Working with a set in a set in a set takes no longer for each level, up to as many as the library reads. If it took twice as long, this would never end.
@Test func setsInSetsInSets() async throws {
    try await onThread(stackSize: 1 << 20) {
        var wrong: [String] = []
        let text = String(repeating: #"{"set":["#, count: 60) + "1" + String(repeating: "]}", count: 60)
        let (one, other) = (try constant(text), try constant(text.replacingOccurrences(of: "[1]", with: "[2,1]")))
        if try one != constant(text) || one == other || one.hashValue != constant(text).hashValue || one.hashValue == other.hashValue { wrong.append("==") }
        if try !written(one).contains(text) { wrong.append("written") }
        let value = one.value, p = try CompiledPredicate(format: "s == $t AND s == %@ AND s != nil", value)
        for _ in 0..<2 { if try !p.evaluate(with: ["s": value], substitutionVariables: ["t": value]) { wrong.append("evaluate") } }
        if try CompiledPredicate(json: p.json) != p || CompiledPredicate(format: p.canonicalFormat.format, argumentArray: p.canonicalFormat.arguments).node != p.node { wrong.append("stored") }
        return wrong
    }
}

// The deepest that a value and a predicate can be, on the smallest stack that they have to work with.
@Test func deepSetsAreRead() async throws {
    try await onThread(stackSize: 1 << 20) {
        // a set in a set takes Swift twice as long for each level, so most of these are lists
        var list: [AnyHashable] = [Set([1, 2.5])]
        for _ in 0..<50 { list = [list, 1] }
        let set = Set<AnyHashable>([Set<AnyHashable>([list, 2]), 1])
        var format = "s == t"
        for i in 0..<40 { format = "SUBQUERY(one, $x\(i), \(format)).@count == 1" }
        return try CompiledPredicate(format: format).evaluate(with: ["s": set, "t": set, "one": Set([1])]) ? [] : ["they aren't equal"]
    }
}
