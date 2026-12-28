// Objects of a program's own whose keys a predicate reads. The same class works with Apple's NSPredicate on a Mac and with this library elsewhere, so like NSPredicateTests.swift this asks whichever is there.
import Foundation
import NSPredicateFormat
import Testing

#if canImport(ObjectiveC)
@objcMembers
#endif
private class Employee: NSObject, PredicateObject {
    let name: String
    let age: Int
    var boss: Employee?
    var reports: [Employee] = []
    var badge: [String: Any] = [:]
    let notes = NSMutableArray()

    init(_ name: String, _ age: Int) { (self.name, self.age) = (name, age) }
    override var description: String { "<\(name)>" }
    var predicateValues: [String: Any?] { ["name": name, "age": age, "boss": boss, "reports": reports, "badge": badge, "notes": notes] }
}

#if canImport(ObjectiveC)
@objcMembers
#endif
private final class Level: NSObject, PredicateObject {
    let n: Int
    let a: Level?, b: Level?
    init(_ n: Int, _ next: Level?) { (self.n, a, b) = (n, next, next) }
    var predicateValues: [String: Any?] { ["n": n, "a": a, "b": b] }
}

// Each of them leads back to itself.
private func staff() -> (bo: Employee, ana: Employee, cy: Employee) {
    let (bo, ana, cy) = (Employee("Bo", 60), Employee("Ana", 34), Employee("Cy", 45))
    bo.reports = [ana, cy]
    (ana.boss, cy.boss) = (bo, bo)
    ana.badge = ["number": 7, "of": ana, "large": UInt64.max, "a.b": 1, "a": ["b": 2, "c": 3]]
    return (bo, ana, cy)
}

@Test func objectsThatLeadBackToThemselves() {
    let (bo, ana, cy) = staff()
    let other = Employee("Bo", 60)
    for (format, arguments, isTrue) in [
        ("name BEGINSWITH 'A'", [], true), ("boss == nil", [], false), ("boss.boss == nil", [], true), ("boss.name == 'Bo'", [], true), ("boss.reports.@count == 2", [], true), ("boss.boss.boss.name == nil", [], true),
        ("boss == %@", [bo], true), ("boss == %@", [other], false), ("SELF IN %@", [[bo, ana, cy]], true), ("SELF IN %@", [[bo, cy]], false), ("SELF == %@", [ana], true), ("%@ IN boss.reports", [cy], true), ("ANY boss.reports.name == 'Cy'", [], true),
        ("boss.reports == %@", [[ana, cy]], true), ("boss.reports.boss == %@", [[bo, bo]], true), ("badge.of == SELF", [], true), ("badge.number == 7 AND badge.of.boss.name == 'Bo'", [], true), ("badge.a.b == 1 AND badge.a.c == 3", [], true),
        ("SUBQUERY(boss.reports, $e, $e.age > SELF.age AND $e.boss == SELF.boss).@count == 1", [], true), ("boss.reports.@max.age == 45", [], true), ("(boss.reports)[0] == SELF AND (boss.reports)[LAST].name == 'Cy' AND (boss.reports)[SIZE] == 2", [], true),
        ("FUNCTION(boss, 'valueForKeyPath:', 'reports.boss.name') == {'Bo', 'Bo'}", [], true), ("boss.description == '<Bo>' AND CAST(boss, 'NSString') == '<Bo>' AND CAST(%@, 'NSString') == '<Cy>'", [cy], true), ("%K == 'Bo'", ["boss.self.name"], true),
        // the key isn't read of anything
        ("boss.boss != nil AND FUNCTION(boss, 'valueForKeyPath:', name) == 1", [], false), ("FUNCTION(boss.boss, 'valueForKeyPath:', name) == nil", [], true),
    ] as [(String, [Any], Bool)] {
        #expect(NSPredicate(format: format, argumentArray: arguments).evaluate(with: ana) == isTrue, "\(format)")
    }
    let filled = NSPredicate(format: "boss == $b OR $b IN boss.reports")
    #expect(filled.evaluate(with: ana, substitutionVariables: ["b": bo]) && filled.withSubstitutionVariables(["b": ana]).evaluate(with: ana) && !filled.evaluate(with: ana, substitutionVariables: ["b": other]))
    #expect([bo, ana, cy].filter { NSPredicate(format: "boss != nil AND age < 40").evaluate(with: $0) } == [ana])
}

// One that is there many times is read as often as the predicate goes to it, and not once for every way there.
@Test func objectsThatShareOthers() {
    var top: Level?
    for n in 0..<60 { top = Level(n, top) }
    #expect(NSPredicate(format: "n == 59 AND a != nil AND a.b.a.n == 56 AND a == b AND a.a == b.b").evaluate(with: top))
    #expect(NSPredicate(format: "x == %@ AND y != x AND x IN l", top!).evaluate(with: ["x": top!, "y": top!.a!, "l": [top!, top!]]))
}

// Equal to another one of the same number, whatever is under its other keys.
#if canImport(ObjectiveC)
@objcMembers
#endif
private final class Ticket: NSObject, PredicateObject {
    let number: Int
    let owner: Any?
    init(_ number: Int, _ owner: Any? = nil) { (self.number, self.owner) = (number, owner) }
    override func isEqual(_ object: Any?) -> Bool { (object as? Ticket)?.number == number }
    override var hash: Int { number }
    var predicateValues: [String: Any?] { ["number": number, "owner": owner] }
}

// Where one of these makes a set or a list out of objects, isEqual: says which of them are the same.
@Test func objectsInSetsThatAreMade() throws {
    let (bo, ana, cy) = staff()
    let tickets = [Ticket(1, bo), Ticket(2, ana), Ticket(1, cy)]
    let object: [String: Any] = [
        "s": NSSet(array: [tickets[0], tickets[1]]), "l": tickets, "other": [Ticket(2), Ticket(3)], "d": ["a": Ticket(1), "b": Ticket(4)], "one": Ticket(2, "x"), "n": 1, "staff": NSSet(array: [bo, ana]), "everyone": [ana, bo, cy], "empty": NSSet(),
        "rows": [["l": tickets, "t": tickets[0], "s": NSSet(array: [Ticket(1)])], ["l": [Ticket(4)], "t": tickets[2], "s": NSSet(array: [Ticket(1), Ticket(5)])]] as [[String: Any]],
    ]
    let variables: [String: Any] = ["t": Ticket(2, cy), "l": [Ticket(2), Ticket(9)], "i": 1]
    for (format, arguments, expected) in [
        ("(s UNION other).@count == 3 AND (s INTERSECT other).@count == 1 AND (s MINUS other).@count == 1", [], true), ("(s UNION d).@count == 3 AND (s MINUS d).number == {2}", [], false), ("ANY (s MINUS d).number == 2 AND (s MINUS d).@count == 1", [], true), ("(s UNION l) == s AND (s INTERSECT l) == s AND (s MINUS l) == empty", [], true),
        ("one IN (s UNION other) AND $t IN (s INTERSECT $l) AND NOT %@ IN (s MINUS other)", [Ticket(2)], true), ("(empty UNION l).@count == 2 AND (empty UNION {one, $t}).@count == 1", [], true), ("(s INTERSECT %@).@count == 1", [[Ticket(1), Ticket(7)]], true), ("(%@ UNION s).@count == 3", [NSSet(array: [Ticket(7)])], true),
        ("ANY (s UNION {$t}).owner.name == 'Bo' AND SUBQUERY(s UNION other, $x, $x.owner == nil).@count == 1", [], true), ("SUBQUERY(l, $x, (s MINUS {$x}).@count == 1).@count == 3", [], true),
        ("(staff UNION everyone).@count == 3 AND (staff MINUS {%@}).@count == 1 AND ANY (staff MINUS {%@}).boss == %@", [bo, bo, bo], true), ("(staff INTERSECT {%@}).@count == 0 AND ANY (staff UNION everyone).boss.name == 'Bo'", [Employee("Bo", 60)], true),
        ("count:(rows.@distinctUnionOfObjects.t) == 1 AND count:(rows.@unionOfObjects.t) == 2", [], true), ("count:(rows.@distinctUnionOfArrays.l) == 3 AND count:(rows.@unionOfArrays.l) == 4", [], true), ("count:(rows.@distinctUnionOfSets.s) == 2 AND $t IN rows.@distinctUnionOfArrays.l", [], true),
        ("SUBQUERY(rows.@distinctUnionOfArrays.l, $x, $x.number > 1).@count == 2 AND ANY rows.@unionOfObjects.t == %@", [Ticket(1)], true),
        ("TERNARY(n == 1, one, d.a) == $t AND TERNARY(one == d.a, 1, 2) == 2 AND TERNARY(n == 1, l, s).@count == 3", [], true), ("TERNARY(n == 1, %@, one).owner.name == 'Cy' AND TERNARY(%@ IN s, one, nil) == $t", [Ticket(1, cy), Ticket(1)], true),
        ("(l)[n] == $t AND (l)[$i].owner.name == 'Ana' AND (l)[$i - 1].owner.reports.@count == 2 AND (d)[TERNARY(n == 1, 'b', 'a')].number == 4", [], true), ("(everyone)[n].name == 'Bo' AND (everyone)[n - 1].boss.reports.@count == 2", [], true),
    ] as [(String, [Any], Bool)] {
        let p = NSPredicate(format: format, argumentArray: arguments), large = object.merging(["pad": String(repeating: "x", count: 600)]) { $1 }
        for given in [object, large, object] { #expect(p.evaluate(with: given, substitutionVariables: variables) == expected, "\(format)") }
        #expect(p.withSubstitutionVariables(variables).evaluate(with: object) == expected, "\(format)")
    }
    // and an expression gives the objects themselves
    func value(_ format: String) -> Any? { NSExpression(format: format).expressionValue(with: object, context: NSMutableDictionary(dictionary: variables)) }
    let left = try #require(value("s MINUS d") as? NSSet)
    #expect(left.count == 1 && left.anyObject() as AnyObject === tickets[1])
    #expect((value("s UNION other") as? NSSet)?.count == 3 && (value("empty UNION everyone") as? NSSet)?.contains(cy) == true)
    #expect(value("TERNARY(n == 1, one, 2)") as? Ticket === object["one"] as? Ticket && value("(l)[$i]") as? Ticket === tickets[1] && (value("rows.@unionOfObjects.t") as? [Ticket])?.last === tickets[2])
}

// What is assigned is there afterwards with all of its keys, and an object of your own is still itself.
@Test func objectsInAssignments() {
    let object: [String: Any] = ["l": [Ticket(1, "x"), Ticket(2, "y")], "one": Ticket(2, "z"), "n": 5, "url": URL(string: "https://a.b/c")!, "s": Set([1, 2]), "names": ["b"]]
    let large = object.merging(["pad": String(repeating: "x", count: 600)]) { $1 }
    for (format, arguments, expected) in [
        ("($t := one).number == 2 AND $t.owner == 'z' AND $t == (l)[1]", [], true), ("SUBQUERY(l, $x, ($o := $x.owner) == 'y' AND $o != nil).@count == 1", [], true), ("($u := url) != nil AND $u == url", [], true), ("($a := l) != nil AND ANY $a.owner == 'x' AND one IN $a", [], true), ("(($a := s) UNION {3}).@count == 3 AND $a.@count == 2", [], true),
        ("($t := $given) == one AND $t.owner == nil", [], true), ("($c := n) == %@ AND $c IN %@", [5, Set([5, 6])], true), ("'b' IN %@ AND ($c := n) == 5", [NSSet(array: ["b", 2.5])], true), ("($c := n) == 6 OR $c == %@", [["a", "b"]], false), ("%K == %@ AND ($c := n) == 5", ["names", ["b"]], true),
    ] as [(String, [Any], Bool)] {
        let p = NSPredicate(format: format, argumentArray: arguments)
        for given in [object, large, object] { #expect(p.evaluate(with: given, substitutionVariables: ["given": Ticket(2), "other": URL(string: "https://c")!]) == expected, "\(format)") }
        // a variable that isn't there makes no difference, whatever it has
        if !format.contains("$given") { #expect(p.withSubstitutionVariables(["given": Ticket(2), "other": UInt64.max]).evaluate(with: object) == expected, "\(format)") }
    }
    #expect(NSPredicate(format: "($c := n) == $n AND $c IN $s").withSubstitutionVariables(["n": 5, "s": Set([5])]).evaluate(with: large))
}

// A key that is an NSNull has that as its value, like in a dictionary, where one that is nil has none.
@Test func aKeyThatIsAnNSNull() {
    let null = Ticket(1, NSNull()), none = Ticket(2), object: [String: Any] = ["unset": null, "gap": none, "l": [null, none], "n": 1, "outer": Ticket(3, null)]
    func value(_ format: String) -> Any? { NSExpression(format: format).expressionValue(with: object, context: nil) }
    for format in ["unset.owner", "outer.owner.owner"] { #expect(value(format) is NSNull, "\(format)") }
    for format in ["gap.owner", "gap.owner.owner"] { #expect(value(format) == nil, "\(format)") }
    for format in ["unset.owner == nil AND gap.owner == nil", "TERNARY(n == 1, unset, gap).owner == nil", "(l)[n - 1].owner == nil", "NOT ANY l.owner == nil"] { #expect(NSPredicate(format: format).evaluate(with: object), "\(format)") }
}

// Says how often it is asked what it is equal to. It has no hash, so each that is compared is compared with all others.
#if canImport(ObjectiveC)
@objcMembers
#endif
private final class Slip: NSObject, PredicateObject {
    nonisolated(unsafe) static var asked = 0
    let k: Int
    init(_ k: Int) { self.k = k }
    override func isEqual(_ object: Any?) -> Bool {
        Self.asked += 1
        return (object as? Slip)?.k == k
    }
    var predicateValues: [String: Any?] { ["k": k] }
}

@Test func objectsOfWhichOnlyKeysAreReadAreNotCompared() {
    let slips = (0..<300).map { Slip($0 % 7) }, object: [String: Any] = ["l": slips, "r": Array(slips.prefix(50)), "one": Slip(3), "s": Set([1, 99]), "n": 1, "rows": [["t": slips[0], "l": slips], ["t": slips[7], "l": slips]] as [[String: Any]]]
    for format in [
        "count:(l.@distinctUnionOfObjects.k) == 7", "(l)[n].k == 1 AND (l)[$i].k == 2 AND (l)[0].k == 0", "(s UNION l.k).@count == 8", "(s MINUS l.k) == $s", "count:(rows.@distinctUnionOfObjects.t.k) == 1", "count:(rows.@unionOfArrays.l) == 600", "TERNARY(n == 1, l, r)[n].k == 1", "SUBQUERY(l, $x, (s INTERSECT {$x.k}).@count == 1).@count == 43",
        "ANY l.k IN s AND one.k == 3", "$v.k == 3 AND (l.k)[$i] IN {2}",
    ] {
        let p = NSPredicate(format: format)
        Slip.asked = 0
        for _ in 0..<2 { #expect(p.evaluate(with: object, substitutionVariables: ["i": 2, "s": Set([99]), "v": Slip(3)]), "\(format)") }
        #expect(Slip.asked < 10, "\(format)")
    }
    // the same object where only its key is read and where it is compared, and by its key self
    let two = [Slip(2), Slip(2)] as [Any]
    for (format, arguments) in [
        ("one.k == 3 AND one IN l AND $v == one", []), ("(l)[$i].k == 2 AND (l)[$i] == $w AND r CONTAINS $w", []), ("$v.k == 3 AND l.@count == 300 AND %@.k == 2 AND $w == %@", two), ("(s UNION l.k).@count == 8 AND one IN l AND (l)[$i] IN r", []),
        ("%K == $v AND %K == 3", ["one.self", "one.self.k"]), ("%K == $v AND ANY %K == $v", ["one.self.self", "l.self"]), ("%K == 3 AND $v IN %K", ["one.k", "l.self"]),
    ] as [(String, [Any])] {
        let p = NSPredicate(format: format, argumentArray: arguments)
        for _ in 0..<2 { #expect(p.evaluate(with: object, substitutionVariables: ["i": 2, "v": Slip(3), "w": Slip(2)]), "\(format) \(arguments)") }
    }
}

@Test func whatIsNotReadCanBeAnything() {
    let object: [String: Any] = ["name": "a", "large": UInt64.max, "numbers": [1: 2], "l": [["n": 1, "large": UInt64.max], ["n": 2, "large": [1: UInt64.max]]], "d": ["k": ["v": 3, "other": [1: 2]], "large": UInt64.max]]
    for format in ["name == 'a'", "l.@count == 2", "l.@sum.n == 3", "ANY l.n == 2", "SUBQUERY(l, $x, $x.n > 1).@count == 1", "d.k.v == 3", "l != nil AND d != nil AND numbers != nil", "(l)[1].n == 2 AND d.@count == 2"] {
        #expect(NSPredicate(format: format).evaluate(with: object), "\(format)")
    }
}

@Test func expressionsGiveTheObjectsThemselves() throws {
    let (bo, ana, cy) = staff()
    func value(_ format: String, _ arguments: [Any] = [], of object: Any? = nil) -> Any? { NSExpression(format: format, argumentArray: arguments).expressionValue(with: object ?? ana, context: ["v": cy]) }
    for (format, expected) in [("boss", bo), ("(boss.reports)[0]", ana), ("(boss.reports)[LAST]", cy), ("noindex:(boss)", bo), ("badge.of", ana), ("SELF", ana), ("$v.boss", bo), ("FUNCTION(boss.reports, 'valueForKeyPath:', 'boss')[1]", bo)] {
        #expect(value(format) as? Employee === expected, "\(format)")
    }
    for (format, expected) in [("boss.reports", [ana, cy]), ("SUBQUERY(boss.reports, $e, $e.age > 40)", [cy]), ("{boss, $v}", [bo, cy]), ("boss.reports.boss", [bo, bo]), ("SUBQUERY(%@, $e, $e.boss != nil)", [ana, cy])] {
        let found = try #require(value(format, format.contains("%@") ? [[bo, ana, cy]] : []) as? [Employee], "\(format)")
        #expect(found.count == expected.count && zip(found, expected).allSatisfy { $0 === $1 }, "\(format)")
    }
    #expect((value("d", of: ["d": ["one": ana, "l": [bo]]]) as? [String: Any])?["one"] as? Employee === ana)
    #expect(value("boss.boss") == nil && value("boss.boss.name") == nil && value("boss.name") as? String == "Bo")
    // what is at a key path is the object that is there, which can be changed
    let list = NSMutableArray(array: [1])
    #expect(value("notes") as? NSMutableArray === ana.notes && value("boss.notes") as? NSMutableArray === bo.notes && value("a.b", of: ["a": ["b": list]]) as? NSMutableArray === list)
    #expect((value("x", of: ["x": Float(0.1)]) as? NSNumber)?.description == "0.1")
}

// On a Mac these have an answer for every expression that stands for a key path or a list.
@Test func whatAnExpressionHas() throws {
    func right(_ format: String) -> NSExpression { (NSPredicate(format: format) as! NSComparisonPredicate).rightExpression }
    for format in ["a IN {1, 2}", "a BETWEEN {1, 2}"] {
        let list = try #require(right(format).constantValue as? [NSExpression])
        #expect(list.map { $0.constantValue as? Int } == [1, 2])
    }
    let (none, one) = (right("a IN {}").constantValue as? [Any], NSExpression(forAggregate: [NSExpression(forKeyPath: "k")]).constantValue as? [NSExpression])
    #expect(none?.isEmpty == true && one?.map(\.keyPath) == ["k"])
    for (path, function) in [("a", "valueForKey:"), ("a.b", "valueForKeyPath:"), ("@count", "valueForKey:")] {
        for expression in [NSExpression(format: path), NSExpression(forKeyPath: path)] {
            let key = try #require(expression.arguments?.first)
            #expect(expression.function == function && expression.operand.expressionType == .evaluatedObject && expression.arguments?.count == 1)
            #expect(key.expressionType.rawValue == 10 && key.keyPath == path && key.constantValue as? String == path && key.description == path)
        }
    }
    #expect(NSExpression(format: "a[FIRST]").arguments?[1].constantValue as? String == "FIRST")
    // and a function made of the parts of a key path is that key path
    for path in [NSExpression(forKeyPath: "a.b"), NSExpression(forKeyPath: "c")] {
        let made = NSExpression(forFunction: path.operand, selectorName: path.function, arguments: path.arguments)
        #expect(made.expressionValue(with: ["a": ["b": 3], "c": 3], context: nil) as? Int == 3)
        #expect(NSComparisonPredicate(leftExpression: made, rightExpression: NSExpression(forConstantValue: 3), modifier: .direct, type: .equalTo).evaluate(with: ["a": ["b": 3], "c": 3]))
    }
}

@Test func objectsPrintAsTheirDescription() {
    let (bo, ana, _) = staff()
    #expect(NSPredicate(format: "one == %@", ana).predicateFormat == "one == <Ana>" && NSPredicate(format: "one IN %@", [ana, bo]).predicateFormat == "one IN {<Ana>, <Bo>}")
    #expect(NSPredicate(format: "one == %@", ["k": [ana]]).predicateFormat == #"one == {"k" = {<Ana>}}"# && NSExpression(forConstantValue: ana).description == "<Ana>")
    #expect(NSPredicate(format: "CAST(%@, 'NSString') == name", ana).predicateFormat == #""<Ana>" == name"#)
    #expect(NSPredicate(format: "x == %@", [1: 2]).predicateFormat == "x == {1 = 2}" && NSPredicate(format: "x IN %@", [[1: "b"]]).predicateFormat == #"x IN {{1 = "b"}}"#)
}

#if !canImport(Darwin)
@Test func anOperatorWithoutASelectorEndsTheProcess() async {
    let result = await #expect(processExitsWith: .failure, observing: [\.standardErrorContent]) {
        _ = NSComparisonPredicate(leftExpression: NSExpression(forKeyPath: "a"), rightExpression: NSExpression(forConstantValue: 1), modifier: .direct, type: .customSelector)
    }
    let said = String(decoding: result?.standardErrorContent ?? [], as: UTF8.self)
    #expect(said.contains("customSelector isn't an operator"))
}
#endif

// One that makes a new list each time it is asked, and has none every second time.
#if canImport(ObjectiveC)
@objcMembers
#endif
private final class Changing: NSObject, PredicateObject {
    let next: Changing?
    private(set) var given: [NSMutableArray?] = []
    init(_ next: Changing? = nil) { self.next = next }

    var fresh: NSMutableArray? {
        given.append(given.count % 2 == 0 ? NSMutableArray(array: [given.count]) : nil)
        return given.last!
    }
    var predicateValues: [String: Any?] { ["next": next, "fresh": fresh] }
}

@Test func theValueIsOfWhatWasEvaluated() {
    let (inner, own) = (Changing(), Changing())
    let outer = Changing(inner)
    for count in 1...4 {
        #expect(NSExpression(format: "next.fresh").expressionValue(with: outer, context: nil) as? NSMutableArray === inner.given.last! && inner.given.count == count)
        #expect(NSExpression(format: "fresh").expressionValue(with: own, context: nil) as? NSMutableArray === own.given.last! && own.given.count == count)
    }
}

// Something in it that can't be read is there too, as in an argument of a format.
@Test func aValueForGoodIsWhole() {
    let (bo, ana, _) = staff()
    for (value, texts) in [(["k": 1, "large": UInt64.max], ["18446744073709551615"]), (["k": 1, "own": ana], ["<Ana>"]), (["k": 1, "keys": [1: 2]], ["{1 = 2}"]), (["k": 1, "l": [bo, UInt64.max] as [Any]], ["<Bo>", "18446744073709551615"])] as [([String: Any], [String])] {
        let filled = NSPredicate(format: "$d.k == 1 AND $d.@count == 2").withSubstitutionVariables(["d": value]), argument = NSPredicate(format: "%@.k == 1 AND %@.@count == 2", value, value)
        // elsewhere than on a Mac both end the process for what isn't an object, whether the predicate reads it or not
        for _ in 0..<3 where texts == ["<Ana>"] { #expect(filled.evaluate(with: nil) && argument.evaluate(with: nil)) }
        #expect(filled.predicateFormat == argument.predicateFormat && texts.allSatisfy(filled.predicateFormat.contains), "\(filled)")
    }
    let filled = NSPredicate(format: "$p.boss.name == 'Bo'").withSubstitutionVariables(["p": ana])
    #expect(filled.evaluate(with: nil) && filled.predicateFormat == #"<Ana>.boss.name == "Bo""#)
}
