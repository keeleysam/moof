// What only Linux and Windows have to test of Apple's classes, since they are this library's there.
#if !canImport(Darwin)
import Foundation
import NSPredicateFormat
import Testing

@Test func deepOnesAreReleased() async throws {
    try await onThread(stackSize: 512 << 10) {
        for leaf in [NSPredicate(format: "a == 1"), NSPredicate { _, _ in true }] {
            var p = leaf
            for i in 0..<100_000 { p = NSCompoundPredicate(type: i % 2 == 0 ? .not : .and, subpredicates: [p]) }
            _ = NSCompoundPredicate(orPredicateWithSubpredicates: [p, p])
        }
        var e = NSExpression(forKeyPath: "a")
        for _ in 0..<100_000 { e = NSExpression(forFunction: "add:to:", arguments: [e, NSExpression(forAggregate: [e])]) }
        let subquery = NSExpression(forSubquery: e, usingIteratorVariable: "x", predicate: NSComparisonPredicate(leftExpression: e, rightExpression: e, modifier: .direct, type: .equalTo))
        let again = NSExpression(forSubquery: e, usingIteratorVariable: "x", predicate: NSComparisonPredicate(leftExpression: e, rightExpression: e, modifier: .direct, type: .equalTo))
        return subquery == again && subquery.hash == again.hash ? [] : ["they aren't equal"]
    }
}

private class Player: NSObject, PredicateObject {
    let name: String, rank: Int?
    init(_ name: String, _ rank: Int? = nil) { (self.name, self.rank) = (name, rank) }
    var predicateValues: [String: Any?] { ["name": name, "rank": rank] }
}

@Test func setsOfObjects() {
    let players = [Player("Ana", 1), Player("Bo"), Player("Cy", 2)]
    for _ in 0..<20 {
        let object = ["s": NSSet(array: players.shuffled()), "t": NSSet(array: players.shuffled()), "sets": NSSet(array: [NSSet(array: players.shuffled()), NSSet(array: [players[0]])]), "one": players[1]] as [String: Any]
        for format in ["s == t", "s IN sets AND one IN s", "s == %@ AND ANY s.name == 'Bo'", "t == $v AND ANY s.rank == 2", "SUBQUERY(s, $x, $x.name == 'Ana' AND $x IN t).@count == 1", "s.@count == 3 AND s.@max.rank == 2 AND s == %@", "NOT s == %@ OR ANY sets == %@"] {
            let p = NSPredicate(format: format, argumentArray: [NSSet(array: players.shuffled()), NSSet(array: players.shuffled())]), v = ["v": NSSet(array: players.shuffled())]
            for _ in 0..<2 { #expect(p.evaluate(with: object, substitutionVariables: v), "\(format)") }
            #expect(p.withSubstitutionVariables(v).evaluate(with: object), "\(format)")
        }
        #expect(!NSPredicate(format: "s == %@", NSSet(array: [Player("Ana", 1), players[1], players[2]])).evaluate(with: object))
    }
}

private class Null: NSObject, PredicateObject {
    let k: Any?
    init(_ k: Any?) { self.k = k }
    var predicateValues: [String: Any?] { ["k": k] }
}

// The answers of a Mac.
@Test func nullsAndNilsOfObjects() {
    let set = NSSet(array: [Null(1), Null(nil)]), list = [Null(1), Null(NSNull()), Null(nil)], dictionaries = NSSet(array: [["k": 1], ["k": NSNull()], [:]] as [[String: Any]])
    let object: [String: Any] = ["s": set, "l": list, "d": dictionaries, "lists": NSSet(array: [[Null(NSNull())]])]
    for (format, expected) in [
        ("ALL s.k == 1", true), ("s.k.@count == 1 AND s.@count == 2", true), ("SUBQUERY(s, $x, $x.k == nil).@count == 1", true), ("ALL l.k == 1", false), ("l.k.@count == 3", true), ("SUBQUERY(l, $x, $x.k == nil).@count == 2", true), ("ALL d.k == 1", false), ("d.k.@count == 2", true),
        ("SUBQUERY(lists, $x, ANY $x.k == nil).@count == 1", false), ("SUBQUERY(lists, $x, $x.k.@count == 1).@count == 1", true),
    ] {
        let p = NSPredicate(format: format)
        for _ in 0..<2 { #expect(p.evaluate(with: object) == expected, "\(format)") }
    }
}

@Test func whatAnOrderedSetCanDo() {
    let set = NSOrderedSet(array: [["k": 1], ["k": 2]]), object: [String: Any] = ["s": set, "x": 1]
    for format in ["x IN %@", "ANY %@ == x", "(%@)[0] == x", "%@.@count == 2", "NOT 3 IN %@ AND s.@count == 2 AND ANY s.k == 2"] {
        let p = NSPredicate(format: format, NSOrderedSet(array: [1, 2]))
        for _ in 0..<2 { #expect(p.evaluate(with: object), "\(format)") }
    }
    #expect(NSExpression(forKeyPath: "s").expressionValue(with: object, context: nil) as? NSOrderedSet === set)
    #expect(NSExpression(forVariable: "v").expressionValue(with: nil, context: ["v": set]) as? NSOrderedSet === set)
}

// Only what a predicate reads of a constant matters, as with an object.
@Test func anOrderedSetInAConstantThatIsNotRead() {
    let steps = NSOrderedSet(array: [1, 2]), host: [String: Any] = ["name": "a", "tags": ["x"], "steps": steps, "deep": ["steps": steps]]
    for (format, expected) in [("%@.name == 'a'", true), ("%@.name == 'b'", false), ("'x' IN %@.tags", true), ("%@.@count == 4", true), ("1 IN %@.steps", true), ("%@.steps.@count == 2", true), ("ANY %@.deep.steps == 2", true), ("%@.missing == nil", true), ("SUBQUERY(%@.tags, $x, $x == 'x').@count == 1", true)] {
        let object = ["n": 1]
        let given = NSPredicate(format: format, host), variable = NSPredicate(format: format.replacingOccurrences(of: "%@", with: "$h"))
        for (i, p) in [given, given.copy() as! NSPredicate, variable.withSubstitutionVariables(["h": host])].enumerated() {
            for _ in 0..<2 { #expect(p.evaluate(with: object) == expected, "\(format), \(i)") }
        }
        #expect(variable.evaluate(with: object, substitutionVariables: ["h": host]) == expected, "\(format)")
    }
}

private class Named: NSObject {
    let name: String
    init(_ name: String) { self.name = name }
    override func isEqual(_ object: Any?) -> Bool { (object as? Named)?.name == name }
    override var hash: Int { name.hashValue }
}

// The bosses of a set of people are a set, where equal ones count once.
@Test func equalObjectsUnderAKeyOfASet() {
    let boss = Player("Bo"), other = Player("Cy")
    let team = NSSet(array: [["boss": boss, "n": 1], ["boss": boss, "n": 2], ["boss": other, "n": 3]])
    for (format, expected) in [("team.boss.@count == 2 AND team.@count == 3", true), ("team.boss == %@", true), ("%@ == team.boss", true), ("ALL team.boss IN %@", true), ("team.boss CONTAINS nil", false)] {
        let p = NSPredicate(format: format, argumentArray: [NSSet(array: [boss, other])])
        for _ in 0..<2 { #expect(p.evaluate(with: ["team": team]) == expected, "\(format)") }
    }
    #expect(NSExpression(forKeyPath: "team.boss").expressionValue(with: ["team": team], context: nil) as? NSSet == NSSet(array: [boss, other]))
    let equal = NSSet(array: [["boss": Named("Bo")], ["boss": Named("Bo"), "n": 1], ["boss": Named("Cy")]])
    #expect((NSExpression(format: "SUBQUERY(team.boss, $x, $x != 1)").expressionValue(with: ["team": equal], context: nil) as? NSArray)?.count == 2)
    #expect(NSExpression(format: "FUNCTION(team, 'valueForKey:', 'n')").expressionValue(with: ["team": team], context: nil) as? NSSet == NSSet(array: [1, 2, 3]))
}

@Test func aFileWithoutTheImport() throws {
    #expect(isCompoundWithoutImport(NSPredicate(format: "a == 1 AND b == 2")))
    let p = bothWithoutImport(NSPredicate(format: "a == $x"), NSPredicate(format: "b == 2"))
    #expect(p.evaluate(with: ["a": 1, "b": 2], substitutionVariables: ["x": 1]) && p.withSubstitutionVariables(["x": 1]).evaluate(with: ["a": 1, "b": 2]))
    #expect(!NSCompoundPredicate(notPredicateWithSubpredicate: p).evaluate(with: ["a": 1, "b": 2], substitutionVariables: ["x": 1]))
    // it isn't one of these, so this file doesn't know it
    #expect(!(p is NSCompoundPredicate))
}

private class Mine: NSPredicate {}
private class MyCompound: NSCompoundPredicate {}

@Test func deepOnesOfYourOwnAreReleased() async throws {
    try await onThread(stackSize: 512 << 10) {
        var p: NSPredicate = NSPredicate(format: "a == $x")
        for _ in 0..<20_000 { p = MyCompound(type: .and, subpredicates: [p]) }
        // the values stay with it each time
        var q: NSPredicate = MyCompound(type: .and, subpredicates: [NSPredicate(format: "a == $x")])
        for i in 0..<2_000 { q = q.withSubstitutionVariables(["y": i]) }
        return []
    }
}

// Only as much of a compound is evaluated as its answer needs, from the first to the last.
@Test func theOrderOfParts() {
    nonisolated(unsafe) var asked: [Int] = []
    func part(_ i: Int, _ answer: Bool) -> NSPredicate { NSPredicate { _, _ in asked.append(i); return answer } }
    func evaluated(_ p: NSPredicate) -> (Bool, [Int]) { asked = []; return (p.evaluate(with: nil), asked) }
    let or = NSCompoundPredicate(orPredicateWithSubpredicates: [part(1, false), part(2, true), part(3, true)])
    let and = NSCompoundPredicate(andPredicateWithSubpredicates: [part(4, true), NSCompoundPredicate(notPredicateWithSubpredicate: or), part(5, true)])
    #expect(evaluated(or) == (true, [1, 2]) && evaluated(and) == (false, [4, 1, 2]))
    #expect(evaluated(NSCompoundPredicate(notPredicateWithSubpredicate: and)) == (true, [4, 1, 2]))
    #expect(evaluated(NSCompoundPredicate(type: .not, subpredicates: [part(6, false), part(7, false)])) == (true, [6]))
    #expect(evaluated(NSCompoundPredicate(orPredicateWithSubpredicates: [NSCompoundPredicate(orPredicateWithSubpredicates: []), and, part(8, true)])) == (true, [4, 1, 2, 8]))
}

@Test func textOfManyLevels() {
    var p: NSPredicate = NSPredicate(format: "a == 0")
    for i in 1...200 { p = NSCompoundPredicate(type: i % 2 == 0 ? .and : .or, subpredicates: [p, NSPredicate(format: "a == %d", i)]) }
    #expect(NSPredicate(format: p.predicateFormat) == p && p.predicateFormat.hasSuffix("AND a == 200"))
}
private class MyComparison: NSComparisonPredicate {}

private struct Mark {}

@Test func whatEndsTheProcessSaysWhy() async throws {
    func said(_ result: ExitTest.Result?) -> String { String(decoding: result?.standardErrorContent ?? [], as: UTF8.self) }
    var result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = Mine(format: "a == 1") }
    #expect(said(result).contains("this format makes an NSComparisonPredicate, and that can't be a Mine"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSComparisonPredicate(format: "a == 1 AND b == 1") }
    #expect(said(result).contains("makes an NSCompoundPredicate"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) {
        _ = MyComparison(leftExpression: NSExpression(forKeyPath: "a"), rightExpression: NSExpression(forVariable: "x"), modifier: .direct, type: .equalTo).withSubstitutionVariables(["x": 1])
    }
    #expect(said(result).contains("a class of your own"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = MyCompound(type: .and, subpredicates: [NSPredicate(format: "a == $x")]).withSubstitutionVariables(["x": 1]) }
    #expect(said(result).contains("a class of your own"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "n == 1 AND steps.name == %@", ["Ana"]).evaluate(with: ["n": 1, "steps": NSOrderedSet(array: [["name": "Ana"]])]) }
    #expect(said(result).contains("NSPredicate n == 1 AND steps.name == {\"Ana\"}: key steps: an NSOrderedSet is an array to this library"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSExpression(forKeyPath: "steps.name").expressionValue(with: ["steps": NSOrderedSet(array: [["name": "Ana"]])], context: nil) }
    #expect(said(result).contains("NSExpression steps.name: key steps: an NSOrderedSet is an array to this library"))
    // one in the predicate, with values so short that they are written without a look at what is read
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "a == %@", NSOrderedSet(array: [1])).evaluate(with: ["a": [1]]) }
    #expect(said(result).contains(": an NSOrderedSet is an array to this library"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "a == %@ AND b == $b", NSOrderedSet(array: [1])).withSubstitutionVariables(["b": 1]).evaluate(with: ["a": [1], "b": 1]) }
    #expect(said(result).contains(": an NSOrderedSet is an array to this library"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSExpression(format: "%@.k", NSOrderedSet(array: [["k": 1]])).expressionValue(with: nil, context: nil) }
    #expect(said(result).contains(": an NSOrderedSet is an array to this library"))
    // a set has an array and an ordered set of the same items as two, and the library would have them as one
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "%@.@count == 2", NSSet(array: [[1], NSOrderedSet(array: [1])])).evaluate(with: nil) }
    #expect(said(result).contains(": an NSOrderedSet is an array to this library"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "$w.@count == 2").withSubstitutionVariables(["w": NSSet(array: [[1], NSOrderedSet(array: [1])])]).evaluate(with: nil) }
    #expect(said(result).contains(": an NSOrderedSet is an array to this library"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "$w.s.@count == 2").withSubstitutionVariables(["w": ["s": NSSet(array: [["k": [1]], ["k": NSOrderedSet(array: [1])]])]]).evaluate(with: nil) }
    #expect(said(result).contains(": an NSOrderedSet is an array to this library"))
    // the library can't tell a property that is an NSNull from one that is nil, and a Mac leaves only the second one out of a set
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "ALL s.k == 1").evaluate(with: ["s": NSSet(array: [Null(1), Null(NSNull())])]) }
    #expect(said(result).contains("NSPredicate ALL s.k == 1: the key \"k\" of an object of type Null is an NSNull, which this library can't tell from nil in an object"))
    // the same where a set or a list is made of it, where a Mac raises an exception for one of the two, and for the value of anything but a key path
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "(s UNION o.k).@count == 1").evaluate(with: ["s": Set([1]), "o": Null(NSNull())]) }
    #expect(said(result).contains("the key \"k\" of an object of type Null is an NSNull, which this library can't tell from nil"), "\(said(result))")
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "count:(l.@unionOfObjects.k) == 2").evaluate(with: ["l": [Null(1), Null(NSNull())]]) }
    #expect(said(result).contains("the key \"k\" of an object of type Null is an NSNull, which this library can't tell from nil"), "\(said(result))")
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "($x := o.k) == nil").evaluate(with: ["o": Null(NSNull())]) }
    #expect(said(result).contains("the key \"k\" of an object of type Null is an NSNull, which this library can't tell from nil"), "\(said(result))")
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSExpression(format: "TERNARY(1 == 1, o.k, 2)").expressionValue(with: ["o": Null(NSNull())], context: nil) }
    #expect(said(result).contains("the key \"k\" of an object of type Null is an NSNull, which this library can't tell from nil"), "\(said(result))")
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "(s UNION %@).@count == 1", NSNull()).evaluate(with: ["s": Set([1])]) }
    #expect(said(result).contains("an NSNull is on the right side of UNION, INTERSECT or MINUS"), "\(said(result))")
    // what comes after an assignment can read an ordered set as anything
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "($x := n) == 1").evaluate(with: ["n": 1, "o": NSOrderedSet(array: [1])]) }
    #expect(said(result).contains(": key o: an NSOrderedSet is an array to this library"), "\(said(result))")
    // a predicate with an assignment is only what its format was
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "($x := n) == 1 AND u == %@", argumentArray: [URL(string: "https://a.b/c")!]).evaluate(with: ["n": 1]) }
    #expect(said(result).contains("a predicate with a := can't be put together from parts"), "\(said(result))")
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "($x := n) == 1 AND u == $u").withSubstitutionVariables(["u": UUID()]).evaluate(with: ["n": 1]) }
    #expect(said(result).contains("a predicate with a := can't be put together from parts"), "\(said(result))")
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSCompoundPredicate(notPredicateWithSubpredicate: NSPredicate(format: "($x := n) == 1")).evaluate(with: ["n": 1]) }
    #expect(said(result).contains("a predicate with a := can't be put together from parts"), "\(said(result))")
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSExpression(format: "$x := 1").expressionValue(with: nil, context: nil) }
    #expect(said(result).contains(":="), "\(said(result))")
    // it names what the object was read from and its type
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "n == 1 AND a.u < 5").evaluate(with: ["n": 1, "a": ["u": UUID()]]) }
    #expect(said(result).contains("NSPredicate n == 1 AND a.u < 5: can't use < with a.u, which has a value of type UUID that this library can't read") && !said(result).contains("PredicateObject"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "$v.name == 'x'").evaluate(with: nil, substitutionVariables: ["v": Mark()]) }
    #expect(said(result).contains("can't use the key \"name\" with $v, which has a value of type Mark that this library can't read; a type of your own can adopt PredicateObject"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "a == 1 AND %@ BEGINSWITH b", argumentArray: [URL(string: "https://a.b/c")!]).evaluate(with: ["a": 1, "b": "h"]) }
    #expect(said(result).contains("NSPredicate a == 1 AND https://a.b/c BEGINSWITH b: can't use BEGINSWITH with https://a.b/c, which has a value of type URL that"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSExpression(format: "u + 1").expressionValue(with: ["u": Mark()], context: nil) }
    #expect(said(result).contains("NSExpression u + 1: can't use + with u, which has a value of type Mark that"))
    // what has no value at all is still refused
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "u == 1").evaluate(with: ["u": UInt64.max]) }
    #expect(said(result).contains("key u: the integer 18446744073709551615 is outside the signed 64-bit range"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) {
        _ = NSComparisonPredicate(leftExpression: NSExpression(forKeyPath: "a"), rightExpression: NSExpression(forConstantValue: [UUID(), UInt64.max] as [Any]), modifier: .direct, type: .in).evaluate(with: nil)
    }
    #expect(said(result).contains("is outside the signed 64-bit range"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "$v == 1").evaluate(with: nil, substitutionVariables: ["v": NSExpression(format: "$v + 1")]) }
    #expect(said(result).contains("has the variable itself in it: $v"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) {
        _ = NSExpression(forSubquery: NSExpression(forKeyPath: "l"), usingIteratorVariable: "x", predicate: NSPredicate { _, _ in true }).expressionValue(with: ["l": [1]], context: nil)
    }
    #expect(said(result).contains("a predicate with a closure"))
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSExpression(forFunction: "nonsense:", arguments: []).expressionValue(with: nil, context: nil) }
    #expect(said(result).contains("NSExpression nonsense:(): nonsense: is not an NSExpression function") && !said(result).contains("view"), "\(said(result))")
    // a user of Apple's classes hasn't seen a view or the names of its nodes
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSComparisonPredicate(leftExpression: NSExpression(forFunction: "nonsense:", arguments: [NSExpression(forConstantValue: 1)]), rightExpression: NSExpression(forKeyPath: "a"), modifier: .direct, type: .equalTo).evaluate(with: ["a": 1]) }
    #expect(said(result).contains("NSPredicate nonsense:(1) == a: nonsense: is not an NSExpression function") && !said(result).contains("view") && !said(result).contains("comparison("), "\(said(result))")
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSExpression(forVariable: "a b").expressionValue(with: nil, context: ["a b": 1]) }
    #expect(said(result).contains("a variable named \"a b\" is something that this library can't evaluate"), "\(said(result))")
    // one that has keys already is told to use them, whether it's in the object, a variable or the predicate
    for (part, run) in [("$v", 0), ("a", 1), ("BEGINSWITH", 2)] {
        result = switch run {
        case 0: await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "$v < 5").evaluate(with: nil, substitutionVariables: ["v": Null(1)]) }
        case 1: await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "a < b").evaluate(with: ["a": Null(1), "b": Null(2)]) }
        default: await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSPredicate(format: "%@ BEGINSWITH 'x'", Null(1)).evaluate(with: nil) }
        }
        #expect(said(result).contains(part) && said(result).contains("has a value of type Null that this library can't read; use one of its keys instead") && !said(result).contains("PredicateObject"), "\(said(result))")
    }
    // an NSNull is its own @count, and a nil has none
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSExpression(format: "$p.b.k.@count").expressionValue(with: nil, context: ["p": ["b": Null(NSNull())]]) }
    #expect(said(result).contains("the key \"k\" of an object of type Null is an NSNull, which this library can't tell from nil"), "\(said(result))")
    result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) { _ = NSExpression(format: "%@.b.k.@count", ["b": Null(NSNull())]).expressionValue(with: nil, context: nil) }
    #expect(said(result).contains("the key \"k\" of an object of type Null is an NSNull, which this library can't tell from nil"), "\(said(result))")
    #expect(NSExpression(format: "$p.b.@count").expressionValue(with: nil, context: ["p": ["b": NSNull()]]) is NSNull && NSExpression(format: "b.k.@count").expressionValue(with: ["b": Null(NSNull())], context: nil) is NSNull)
    #expect(NSExpression(format: "TERNARY($p.b.k.@count == 1, 2, 3)").expressionValue(with: nil, context: ["p": ["b": Null(NSNull())]]) as? Int == 3)
}

// The types that have a number on a Mac and no name.
@Test func typesWithoutANameOnAMac() {
    let types = [NSExpression(format: "a.b").arguments!.last!, NSExpression(format: "a[FIRST]").arguments!.last!, NSExpression(format: "$x := 1")].map(\.expressionType)
    #expect(types == [._keyPathSpecifier, ._symbolic, ._variableAssignment] && types.map(\.rawValue) == [10, 11, 12])
}

@Test func whatIsPrinted() {
    #expect("\(NSPredicate(format: "a==1 && b != nil"))" == "a == 1 AND b != nil")
    #expect("\(NSExpression(format: "a.b+1"))" == "a.b + 1" && "\(NSExpression(forKeyPath: "a"))" == "a")
    #expect("\(NSExpression(forFunction: "nonsense:", arguments: []))" == "nonsense:()")
}

@Test func applesTextOfAPredicate() {
    // a constant is Foundation's own NSPredicate, whose description is its address there
    #expect(NSPredicate(value: true).predicateFormat == "TRUEPREDICATE" && NSPredicate(format: "FALSEPREDICATE").predicateFormat == "FALSEPREDICATE")
    let p = NSPredicate(format: "a == %@ AND %K == 1 AND name == %@", "q\"uo'te\\ \u{1F600}", "in", NSNull())
    #expect(p.predicateFormat == "a == \"q\\\"uo'te\\\\ \u{1F600}\" AND #in == 1 AND name == <null>")
    #expect(p.description == p.predicateFormat && "\(p)" == p.predicateFormat)
    #expect(NSPredicate(format: "a == nil").predicateFormat == "a == nil")
    // a set is given back as one, and compared with nil it is still a comparison
    let held = NSComparisonPredicate(leftExpression: NSExpression(forConstantValue: NSSet(array: ["x"])), rightExpression: NSExpression(forConstantValue: nil), modifier: .direct, type: .equalTo)
    #expect(held.predicateFormat == #"{"x"} == nil"#)
    #expect(NSExpression(format: "a.b + 1").description == "a.b + 1" && NSExpression(forConstantValue: "x").description == #""x""#)
    let one = NSPredicate(format: "a == 1")
    #expect(NSCompoundPredicate(type: .not, subpredicates: [one, one]).predicateFormat == "a == 1 NOT a == 1")
    #expect(NSCompoundPredicate(andPredicateWithSubpredicates: []).predicateFormat == "TRUEPREDICATE")
}

private func text(_ value: Any) -> String { NSPredicate(format: "a == %@", argumentArray: [value]).predicateFormat }

// Each of these texts is the one that Foundation has on a Mac.
@Test func valuesThatOnlySwiftHasAreWrittenAsOnAMac() {
    let floats: [(Float, String)] = [
        (0.1, "0.1"), (1 / 3, "0.3333333"), (16777216, "1.677722e+07"), (100, "100"), (-0.0, "-0"), (.infinity, "inf"), (.nan, "nan"), (1e-10, "1e-10"), (1234567, "1234567"), (12345678, "1.234568e+07"),
    ]
    for (value, expected) in floats {
        #expect(text(value) == "a == " + expected)
        #expect(text(NSNumber(value: value)) == "a == " + expected)
        #expect(NSExpression(forConstantValue: value).description == expected)
    }
    #expect(text([Float(0.1), NSNumber(value: Float(1) / 3)] as [Any]) == "a == {0.1, 0.3333333}")
    #expect(text(["k": Float(0.1)]) == #"a == {"k" = 0.1}"#)
    #expect(text(NSSet(array: [Float(0.1)])) == "a == {0.1}")
    // a Double is left as it is
    #expect(text(0.1) == "a == 0.1" && text(Double(Float(0.1))) == "a == 0.1000000014901161")
    let big = Decimal(string: "12345678901234567890.123")!, round = Decimal(string: "100000000000000000000")!
    #expect(text(big) == "a == 12345678901234567890.123" && text(round) == "a == 100000000000000000000")
    #expect(text(NSDecimalNumber(decimal: big)) == "a == 12345678901234567890.123")
    #expect(text([big, 1] as [Any]) == "a == {12345678901234567890.123, 1}")
    #expect(NSExpression(forConstantValue: big).description == "12345678901234567890.123")
    #expect(NSPredicate(format: "a IN %@", NSOrderedSet(array: ["x", "y"])).predicateFormat == "a IN {(\n    x,\n    y\n)}")
    #expect(text(NSOrderedSet()) == "a == {(\n)}")
    #expect(text([NSOrderedSet(array: ["x"]), 1] as [Any]) == "a == {{(\n    x\n)}, 1}")
    let odd: [Any] = ["a b", "1", 2, 1.5, "q\"r", "", "é", "x.y", "_z", "$1", "a\nb\tc\\d", "\u{1F600}", true, Float(0.1), NSNull()]
    let written = ["\"a b\"", "1", "2", "1.5", "\"q\\\"r\"", "\"\"", "\"\\U00e9\"", "\"x.y\"", "\"_z\"", "\"$1\"", "\"a\\nb\\tc\\\\d\"", "\"\\Ud83d\\Ude00\"", "1", "0.1", "<null>"]
    #expect(text(NSOrderedSet(array: odd)) == "a == {(\n    " + written.joined(separator: ",\n    ") + "\n)}")
    let data = Data(repeating: 1, count: 40), long = "{length = 40, bytes = 0x01010101 01010101 01010101 01010101 ... 01010101 01010101 }"
    let list: [Any] = [URL(string: "https://example.com/a%20b")!, data, Date(timeIntervalSinceReferenceDate: 0), "q\nr", NSNull(), big, Float(0.1), "s", 1.5, 2, true]
    let listed = "{https://example.com/a%20b, \(long), 2001-01-01 00:00:00 +0000, \"q\nr\", <null>, 12345678901234567890.123, 0.1, \"s\", 1.5, 2, 1}"
    #expect(text(list) == "a == " + listed)
    #expect(NSExpression(forConstantValue: list).description == listed)
    // a value that is printed here doesn't change what is matched
    #expect(NSPredicate(format: "a == %@", Float(0.5)).evaluate(with: ["a": 0.5]))
    #expect(NSPredicate(format: "a IN %@", NSOrderedSet(array: ["x"])).evaluate(with: ["a": "x"]))
}

// The parser works a minus and a CAST of a number out, so a number that is taken out of a format has to come out of those the same. The texts are Foundation's.
@Test func aNumberAfterAMinusOrInACast() {
    let big = Decimal(string: "12345678901234567890.123")!
    let values: [(value: Any, text: String, negated: String, cast: String)] = [
        (Float(2.5), "2.5", "2.5", "2.5"), (Float(0.1), "0.1", "0.1", "0.1"), (2.5, "2.5", "2.5", "2.5"), (0.1, "0.1", "0.1", "0.1"), (Decimal(string: "0.1")!, "0.1", "0.1", "0.1"),
        // a minus makes a Double of a Decimal
        (big, "12345678901234567890.123", "1.234567890123457e+19", "12345678901234567890.123"),
    ]
    for (value, text, negated, cast) in values {
        let cases = [
            ("a == -%@", "a == -\(negated)"), ("a == 2 ** -%@", "a == 2 ** -\(negated)"), ("a == - - %@", "a == \(negated)"), ("a IN {-%@}", "a IN {-\(negated)}"), ("abs:(-%@) == a", "abs:(-\(negated)) == a"),
            ("CAST(%@, 'NSString') == a", "\"\(cast)\" == a"), ("CAST(%@, 'NSNumber') == a", "\(cast) == a"), ("a == %@ + 1", "a == \(text) + 1"), ("a IN {%@, 1}", "a IN {\(text), 1}"), ("abs:(%@) == a", "abs:(\(text)) == a"), ("a == -%@ + %@", "a == -\(negated) + \(text)"),
        ]
        for (format, expected) in cases { #expect(NSPredicate(format: format, argumentArray: [value, value]).predicateFormat == expected, "\(format) with \(type(of: value))") }
    }
    for value: Any in [Float(2.5), 2.5, Decimal(2.5)] {
        #expect(NSPredicate(format: "a == -%@", argumentArray: [value]) == NSPredicate(format: "a == -2.5"), "\(type(of: value))")
        #expect(NSPredicate(format: "CAST(%@, 'NSString') == a", argumentArray: [value]).evaluate(with: ["a": "2.5"]), "\(type(of: value))")
        #expect(NSExpression(format: "-%@", argumentArray: [value]).description == "-2.5")
    }
    // the Float is still the number that is compared with
    let negated = NSPredicate(format: "a == -%@", Float(0.1))
    #expect(negated.evaluate(with: ["a": -Double(Float(0.1))]) && !negated.evaluate(with: ["a": -0.1]) && negated != NSPredicate(format: "a == -0.1"))
    #expect(NSExpression(format: "-%@", Float(0.1)).description == "-0.1")
    #expect(NSPredicate(format: "a == -%@", NSNull()).predicateFormat == "a == 0 - <null>")
    #expect(NSPredicate(format: "a == 2 ** -%@", NSNull()).predicateFormat == "a == 2 ** (0 - <null>)")
}

@Test func valuesThatFillVariablesAreWrittenAsOnAMac() {
    let p = NSPredicate(format: "a == $v")
    func filled(_ value: Any) -> String { p.withSubstitutionVariables(["v": value]).predicateFormat }
    #expect(filled(Float(0.1)) == "a == 0.1" && filled(NSNumber(value: Float(0.1))) == "a == 0.1")
    #expect(filled(["k": Float(0.1)]) == #"a == {"k" = 0.1}"#)
    #expect(filled([Float(0.1)] as [Any]) == "a == {0.1}")
    let round = Decimal(string: "100000000000000000000")!
    #expect(filled(["a": [round]]) == #"a == {"a" = {100000000000000000000}}"#)
    #expect(filled([round] as [Any]) == "a == {100000000000000000000}")
    #expect(p.withSubstitutionVariables(["v": Float(0.5)]).evaluate(with: ["a": 0.5]))
}

// Eight times as many values take about eight times as long, and it would be sixty-four times if the whole text was gone over for each. The two are measured in turns, so that whatever else the machine does is in both.
@Test func manyValuesAreWrittenInOnePass() {
    let parts = (0..<8000).map { _ in NSPredicate(format: "a == %@", UUID() as NSUUID) }
    let few = NSCompoundPredicate(orPredicateWithSubpredicates: Array(parts.prefix(1000))), many = NSCompoundPredicate(orPredicateWithSubpredicates: parts)
    var times = (few: Duration.seconds(3600), many: Duration.seconds(3600))
    for _ in 0..<5 {
        times.few = min(times.few, ContinuousClock().measure { for _ in 0..<8 { #expect(few.predicateFormat.utf8.count > 1000 * 40) } })
        times.many = min(times.many, ContinuousClock().measure { #expect(many.predicateFormat.utf8.count > 8000 * 40) })
        if times.many < times.few * 2 { break }
    }
    #expect(times.many < times.few * 5, "\(times)")
}

private final class OwnFormat: NSComparisonPredicate, @unchecked Sendable { override var predicateFormat: String { "SUBPF" } }
private final class OwnDescription: NSComparisonPredicate, @unchecked Sendable { override var description: String { "SUBDD" } }
private final class OwnCompound: NSCompoundPredicate, @unchecked Sendable { override var predicateFormat: String { "EPF" } }

@Test func aSubclassIsWrittenAsItWritesItself() {
    let a = NSExpression(forKeyPath: "a"), one = NSExpression(forConstantValue: 1), other = NSPredicate(format: "a == 1")
    let format = OwnFormat(leftExpression: a, rightExpression: one, modifier: .direct, type: .equalTo)
    let description = OwnDescription(leftExpression: a, rightExpression: one, modifier: .direct, type: .equalTo)
    let compound = OwnCompound(type: .and, subpredicates: [other, other])
    #expect(format.description == "SUBPF" && "\(format)" == "SUBPF")
    #expect(description.description == "SUBDD" && description.predicateFormat == "a == 1")
    #expect(compound.description == "EPF")
    for (p, inside, within) in [(format as NSPredicate, "SUBPF", "SUBPF"), (description, "SUBDD", "SUBDD"), (compound, "(EPF)", "EPF")] {
        #expect(NSCompoundPredicate(notPredicateWithSubpredicate: p).predicateFormat == "NOT " + inside)
        #expect(NSCompoundPredicate(andPredicateWithSubpredicates: [p, other]).predicateFormat == inside + " AND a == 1")
        #expect(NSExpression(forSubquery: NSExpression(forKeyPath: "l"), usingIteratorVariable: "x", predicate: p).description == "SUBQUERY(l, $x, \(within))")
    }
}

// Foundation's own constants have their address as their description there, so the ones that the library makes don't come from it.
@Test func aConstantFromAFormatPrintsItself() {
    for (format, value) in [("TRUEPREDICATE", true), ("FALSEPREDICATE", false)] {
        let p = NSPredicate(format: format)
        #expect("\(p)" == format && p.description == format && p.predicateFormat == format)
        #expect(p == NSPredicate(value: value) && NSPredicate(value: value) == p && p != NSPredicate(value: !value))
        #expect(p.evaluate(with: nil) == value)
        #expect(NSCompoundPredicate(notPredicateWithSubpredicate: p).predicateFormat == "NOT " + format)
    }
}

// A compound of many levels is written part by part, and reads as one that is written whole.
@Test func applesTextOfADeepPredicate() {
    var p = NSPredicate(format: "a == 1 OR b == 2")
    var text = "a == 1 OR b == 2"
    for i in 0..<100 {
        p = NSCompoundPredicate(type: i % 2 == 0 ? .not : .and, subpredicates: i % 2 == 0 ? [p] : [p, NSPredicate(format: "c == 3")])
        text = i % 2 == 0 ? "NOT (\(text))" : "(\(text)) AND c == 3"
        if i % 2 == 1 { #expect(p.predicateFormat == text) }
    }
}

#endif
