import Foundation
import Testing

@testable import _NSPredicateFormatCore

private struct Person: PredicateObject {
    var name: String
    var friends: [Person] = []
    var predicateValues: [String: Any?] { ["name": name, "friends": friends, "nickname": nil] }
}

private final class Node: PredicateObject {
    var next: Node?
    var predicateValues: [String: Any?] { ["next": next] }
}

private struct Unknown {}

private func wire(_ value: Any?) throws -> String {
    var request = Request("")
    try request.append(value: value)
    return String(decoding: request.bytes, as: UTF8.self)
}

private func seconds(_ s: Double) -> Date { Date(timeIntervalSinceReferenceDate: s) }

@Test func valuesKeepTheirKind() throws {
    let cases: [(Any?, String)] = [
        (nil, "null"),
        (NSNull(), "null"),
        (Int?.none as Any, "null"),
        (Int??.some(.some(1)) as Any, "1"),
        (true, "true"),
        (NSNumber(value: false), "false"),
        (NSNumber(value: 1), "1"),
        (NSNumber(value: 0), "0"),
        (NSNumber(value: 1.0), #"{"real":"1.0"}"#),
        (NSNumber(value: Float(0.5)), #"{"real":"0.5"}"#),
        (AnyHashable(NSNumber(value: 1)), "1"),
        (NSNumber?.some(NSNumber(value: 2.0)) as Any, #"{"real":"2.0"}"#),
        (AnyHashable(1.0), #"{"real":"1.0"}"#),
        (1, "1"),
        (UInt8(255), "255"),
        (UInt64(Int64.max), "9223372036854775807"),
        (Int64.min, "-9223372036854775808"),
        (7.0, #"{"real":"7.0"}"#),
        (-0.0, #"{"real":"-0.0"}"#),
        (Float(1.5), #"{"real":"1.5"}"#),
        (Double.nan, #"{"real":"NaN"}"#),
        (-Double.infinity, #"{"real":"-Inf"}"#),
        (Decimal(string: "1.25")!, #"{"real":"1.25"}"#),
        (NSDecimalNumber(string: "3"), #"{"real":"3.0"}"#),
        ("a\"\\\n\u{1f}é\u{0}", #""a\"\\\n\u001fé\u0000""#),
        ("abc".dropFirst(), #""bc""#),
        ("x" as Character, #""x""#),
        (NSString(string: "é"), #""é""#),
        (Data([0, 1, 255]), #"{"data":"AAH/"}"#),
        (NSData(data: Data([0])), #"{"data":"AA=="}"#),
        ([1, 2.5, "a", nil, NSNull()] as [Any?], #"[1,{"real":"2.5"},"a",null,null]"#),
        ([Int](), "[]"),
        ([1, 2, 3].dropFirst(), "[2,3]"),
        (Set(["a"]), #"{"set":["a"]}"#),
        (1...3, "[1,2,3]"),
        (NSArray(array: [NSNumber(value: true), 1]), "[true,1]"),
        (NSSet(array: ["a"]), #"{"set":["a"]}"#),
        (["a": 1], #"{"dictionary":{"a":1}}"#),
        (["a": nil] as [String: Any?], #"{"dictionary":{"a":null}}"#),
        ([AnyHashable("a"): 1] as [AnyHashable: Any], #"{"dictionary":{"a":1}}"#),
        (NSDictionary(dictionary: ["real": "1"]), #"{"dictionary":{"real":"1"}}"#),
        (Date(timeIntervalSinceReferenceDate: 0), #"{"date":"2001-01-01T00:00:00Z"}"#),
        (NSDate(timeIntervalSinceReferenceDate: 0.5), #"{"date":"2001-01-01T00:00:00.500000000Z"}"#),
    ]
    for (value, text) in cases {
        let written = try wire(value)
        #expect(written == text)
    }
}

@Test func datesOfAllYears() throws {
    for (time, text) in [
        (-1.0, "2000-12-31T23:59:59Z"),
        (-0.25, "2000-12-31T23:59:59.750000000Z"),
        (788_214_896.0, "2025-12-23T20:34:56Z"),
        (-63_145_526_400.0, "0000-01-01T00:00:00Z"),
        // two days before 0001-01-01, which Foundation calls it in the Julian calendar
        (Date.distantPast.timeIntervalSinceReferenceDate, "0000-12-30T00:00:00Z"),
        (Date.distantFuture.timeIntervalSinceReferenceDate, "4001-01-01T00:00:00Z"),
        (-26_524_800.0, "2000-02-29T00:00:00Z"),
        (252_423_993_599.0, "9999-12-31T23:59:59Z"),
    ] {
        let written = try wire(seconds(time))
        #expect(written == "{\"date\":\"\(text)\"}")
        // and back, through an argument of a canonical format
        let p = try CompiledPredicate(format: "a == %@", seconds(time))
        #expect(p.canonicalFormat.arguments.first as? Date == seconds(time))
        #expect(try p.evaluate(with: ["a": seconds(time)]))
    }
    for time in [-63_145_526_401.0, 252_423_993_600.0, .infinity, .nan] {
        #expect(throws: ValueError.self) { try wire(seconds(time)) }
    }
}

@Test func objectsOfYourOwn() throws {
    let ana = Person(name: "Ana", friends: [Person(name: "Ben")])
    let p = try CompiledPredicate(format: "name == 'Ana' AND ANY friends.name BEGINSWITH 'B' AND nickname == nil AND unheard == nil")
    #expect(try p.evaluate(with: ana))
    #expect(try !p.evaluate(with: ana.friends[0]))
    #expect(try p.evaluateMany([ana, ana.friends[0]]).map(\.result) == [true, false])
}

@Test func valuesAPredicateCantRead() throws {
    let loop = Node()
    loop.next = loop
    defer { loop.next = nil }
    for (value, part) in [
        (UInt64.max, "64-bit"),
        (NSNumber(value: UInt64.max), "64-bit"),
        (Unknown(), "Unknown"),
        (UUID(), "UUID"),
        ([1: 2], "strings"),
        (NSDictionary(dictionary: [1: 2]), "strings"),
        (loop, "holds itself"),
    ] as [(Any, String)] {
        let e = #expect(throws: ValueError.self) { try wire([value]) }
        #expect(e?.message.contains(part) == true, "\(String(describing: e))")
    }
    // it says which of the caller's values it is
    let p = try CompiledPredicate(format: "a == $v")
    #expect(throws: ValueError(message: "argument 2: \(try message(Unknown()))")) { try CompiledPredicate(format: "a == %@ AND b == %@", 1, Unknown()) }
    #expect(throws: ValueError(message: "variable $v: \(try message(Unknown()))")) { try p.evaluate(with: nil, substitutionVariables: ["v": Unknown()]) }
    #expect(throws: ValueError(message: "object 1: \(try message(Unknown()))")) { try p.evaluateMany([1, Unknown()] as [Any]) }
}

// A CompiledPredicate has only the values of an object, so it can read one that leads back to itself but not compare it.
@Test func objectsThatLeadBackToThemselvesInACompiledPredicate() async throws {
    try await onThread(stackSize: 512 << 10) {
        let loop = Node()
        loop.next = loop
        defer { loop.next = nil }
        var wrong: [String] = []
        for (format, isTrue) in [("next != nil", true), ("next.next.next == nil", false), ("@count == 1 AND next.@count == 1", true), ("next.nothing == nil", true), ("SELF != nil AND $v.next != nil", true)] {
            let p = try CompiledPredicate(format: format)
            for _ in 0..<2 where try p.evaluate(with: loop, substitutionVariables: ["v": loop]) != isTrue { wrong.append(format) }
            if try p.evaluateMany([loop, loop], substitutionVariables: ["v": loop]).map(\.result) != [isTrue, isTrue] || CompiledPredicate.evaluateAll([p, p], with: loop, substitutionVariables: ["v": loop]).map(\.result) != [isTrue, isTrue] { wrong.append(format) }
        }
        let path = Array(repeating: "next", count: 20).joined(separator: "."), long = Array(repeating: "next", count: 90).joined(separator: ".")
        if try !CompiledPredicate(format: "\(path) != nil").evaluate(with: loop) { wrong.append(path) }
        for (format, start) in [("next == $v", "variable $v: "), ("SELF == 1", "key next: "), ("1 == $v", "variable $v: "), ("\(long) != nil", "key next: ")] {
            do {
                _ = try CompiledPredicate(format: format).evaluate(with: loop, substitutionVariables: ["v": loop])
                wrong.append(format)
            } catch let e as ValueError where e.message.hasPrefix(start) && e.message.contains("holds itself. The predicateValues of Node may lead back") {}
        }
        return wrong
    }
}

private func message(_ value: Any) throws -> String {
    do { _ = try wire(value) } catch let e as ValueError { return e.message }
    return ""
}

// MARK: Objects that the library can't read, which Apple's classes on Linux and Windows give it to compare

private struct Point: Hashable { var x: Int }
private struct Reading: Equatable { var x: Int }
private class Plain: NSObject {}
private final class Named: NSObject {
    let name: String
    init(_ name: String) { self.name = name }
    override func isEqual(_ object: Any?) -> Bool { (object as? Named)?.name == name }
    override var hash: Int { name.hashValue }
}

private func objects(_ value: Any?, _ format: String = "SELF == SELF", variables: [String: Any?] = [:], _ taking: Request.Taking = .objects) throws -> String {
    let tree = try CompiledPredicate(format: format).tree
    var request = Request("", taking: taking)
    try request.append(object: value, variables: variables, readings: Readings(tree))
    return String(String(decoding: request.bytes, as: UTF8.self).dropFirst(#","object":"#.count))
}

@Test func objectsHaveTheNumberOfAnEqualOne() throws {
    func ids(_ items: [Any]) throws -> [Int] { try objects(items).components(separatedBy: "\"id\":").dropFirst().map { Int($0.prefix { $0.isNumber })! } }
    let (plain, named) = (Plain(), Named("a"))
    #expect(try ids([Point(x: 1), Point(x: 2), Point(x: 1), Reading(x: 1), Reading(x: 1), Reading(x: 2)]) == [1, 2, 1, 3, 3, 4])
    #expect(try ids([plain, Plain(), plain, named, Named("a"), Named("b"), named]) == [1, 2, 1, 3, 3, 4, 3])
    #expect(try ids([Unknown(), Unknown()]) == [1, 2])
    let id = UUID()
    #expect(try ids([id, id as NSUUID, UUID(uuidString: id.uuidString)!, URL(string: "http://a")!, NSURL(string: "http://a")!, URL(string: "http://b")!]) == [1, 1, 1, 2, 2, 3])
    // of types that are equal in nothing but their fields
    #expect(try ids([Point(x: 1), Reading(x: 1)]) == [1, 2])
    // for the object and the variables together, and only what is read of them
    let object: [String: Any] = ["a": Point(x: 1), "b": Unknown(), "c": ["k": Point(x: 2)]]
    let text = try objects(object, "a == $v AND c != $v", variables: ["v": Point(x: 2), "w": Unknown()])
    #expect(text.contains(#""a":{"opaque":{"id":1,"name":"Point"}}"#) || text.contains(#""a":{"opaque":{"id":2,"name":"Point"}}"#))
    #expect(text.components(separatedBy: "opaque").count == 4 && !text.contains("Unknown"))
    // only as far as the predicate asks: not at all, or only those of the object with the variables, which come first
    func ids(of items: [Any], _ format: String, _ variables: [String: Any?]) throws -> [Int] { try objects(["l": items], format, variables: variables).components(separatedBy: "\"id\":").dropFirst().map { Int($0.prefix { $0.isNumber })! } }
    let readings = [Reading(x: 1), Reading(x: 2), Reading(x: 2)]
    #expect(try ids(of: readings, "l.@count == 3 AND l != nil AND NOT 1 IN l", [:]) == [1, 2, 3])
    #expect(try ids(of: readings, "$v IN l", ["v": Reading(x: 1)]) == [1, 2, 3, 1] && ids(of: readings, "$v IN l", ["v": Reading(x: 2)]) == [2, 1, 1, 1])
    // two of the variables are equal, which is only looked for once something is equal to both
    #expect(try ids(of: readings, "ANY l IN $v", ["v": [Reading(x: 5), Reading(x: 5)]]) == [3, 4, 5, 1, 2])
    #expect(try ids(of: readings, "ANY l IN $v", ["v": [Reading(x: 1), Reading(x: 1)]]) == [1, 2, 3, 1, 1])
    #expect(try ids(of: readings, "l == $v", ["v": [Reading(x: 1)]]) == [1, 2, 3, 1] && ids(of: readings, "SUBQUERY(l, $i, $i IN l).@count == 3", [:]) == [1, 2, 2])
    // equal sets have the same items
    let sets = try objects([NSSet(array: (0..<30).map { Named("\($0)") }), NSSet(array: (0..<30).reversed().map { Named("\($0)") })]).components(separatedBy: "]},{").map { Set($0.components(separatedBy: "\"id\":").dropFirst().map { $0.prefix { $0.isNumber } }) }
    #expect(sets.count == 2 && sets[0] == sets[1] && sets[0].count == 30)
}

@Test func whatTheLibraryIsToldOfAnObject() throws {
    let id = UUID(uuidString: "E621E1F8-C36C-495A-93FC-0C247A3E6E5F")!
    #expect(try objects(id) == #"{"opaque":{"id":1,"name":"UUID"}}"#)
    #expect(try objects(id, "SELF < SELF") == #"{"opaque":{"id":1,"name":"UUID","order":"E621E1F8-C36C-495A-93FC-0C247A3E6E5F"}}"#)
    #expect(try objects([URL(string: "http://a")!], "l.host == u") == #"[{"opaque":{"id":1,"name":"URL","keys":{"dictionary":{"host":"a"}}}}]"#)
    #expect(try objects([Point(x: 1)], "a.host == nil") == #"[{"opaque":{"id":1,"name":"Point"}}]"#)
    #expect(try objects([Point(x: 1)], "CAST(a, 'NSString') == nil").contains(#""keys":{"dictionary":{"description":"NSPredicateFormatTests."#))
    // its place among them, where they are given back
    #expect(try objects([id, id], "SELF == SELF", .objectsToGiveBack).components(separatedBy: #""id":1,"instance":"#).map { $0.prefix(1) } == ["[", "0", "1"])
    // a CompiledPredicate takes none
    let e = #expect(throws: ValueError.self) { try CompiledPredicate(format: "a == nil").evaluate(with: ["a": id]) }
    #expect(e?.message.hasPrefix("key a: a value of type UUID isn't one a predicate can read") == true)
    // and neither is an integer that is too large one
    #expect(throws: ValueError.self) { try objects([id, UInt64.max] as [Any]) }
}

// Only what a predicate reads is written, and of what is only asked for whether it is there, or counted, as little as says so.
@Test func onlyWhatIsReadIsWritten() throws {
    let object: [String: Any] = ["a": ["b": 1, "c": 2], "d": Data(count: 9), "l": [["b": 1, "c": 2], ["c": 3]], "n": 5]
    for (format, written) in [
        ("n == 5", #"{"n":5}"#), ("a.b == 1", #"{"a":{"dictionary":{"b":1}}}"#), ("a.x == nil", #"{"a":{"dictionary":{}}}"#), ("a != nil", #"{"a":{"dictionary":{}}}"#), ("a == $v AND a.b == 1", #"{"a":{"dictionary":{"b":1,"c":2}}}"#),
        ("d != nil", #"{"d":{"data":""}}"#), ("d == $v", #"{"d":{"data":"AAAAAAAAAAAA"}}"#), ("d.length == 9", #"{"d":{"data":"AAAAAAAAAAAA"}}"#), ("a.@count == 2", #"{"a":{"dictionary":{"b":null,"c":null}}}"#),
        ("l.@count == 2", #"{"l":[null,null]}"#), ("l[SIZE] == 2", #"{"l":[null,null]}"#), ("l.@sum.b == 1", #"{"l":[{"dictionary":{"b":1}},{"dictionary":{}}]}"#), ("ANY l.b == 1", #"{"l":[{"dictionary":{"b":1}},{"dictionary":{}}]}"#),
        ("SUBQUERY(l, $x, $x.b == 1).@count == 1", #"{"l":[{"dictionary":{"b":1}},{"dictionary":{}}]}"#), ("SUBQUERY(l, $x, $x.b == 1)[0].c == 2", #"{"l":[{"dictionary":{"b":1,"c":2}},{"dictionary":{"c":3}}]}"#),
        ("l[0] != nil AND l.@count == 2", #"{"l":[{"dictionary":{}},{"dictionary":{}}]}"#), ("a['b'] == 1", #"{"a":{"dictionary":{"b":1}}}"#), ("a[n] == nil", #"{"a":{"dictionary":{"b":1,"c":2}},"n":5}"#),
    ] {
        // in the order of the keys, whichever they are written in
        let text = try objects(object, format, variables: ["v": 1]).components(separatedBy: ",\"variables\":")[0]
        #expect(try sorted(text) == sorted(#"{"dictionary":"# + written + "}"), "\(format)")
    }
    #expect(try objects(object, "$v == 1", variables: ["v": 1, "w": object]) == #"null,"variables":{"v":1,"w":null}"#)
}

private func sorted(_ json: String) throws -> String { String(decoding: try JSONSerialization.data(withJSONObject: JSONSerialization.jsonObject(with: Data(json.utf8)), options: .sortedKeys), as: UTF8.self) }

private class Kind: NSObject {
    var name: Int
    init(_ name: Int) { self.name = name }
    override func isEqual(_ object: Any?) -> Bool { (object as? Kind)?.name == name }
}
private final class HashedKind: Kind { override var hash: Int { name } }
private class Level: Equatable {
    var x: Int
    init(_ x: Int) { self.x = x }
    static func == (a: Level, b: Level) -> Bool { a.x == b.x }
}
private final class UpperLevel: Level {}
private struct Seeded: RandomNumberGenerator {
    var state: UInt64
    mutating func next() -> UInt64 {
        state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
        return state ^ (state >> 29)
    }
}

// The objects in a value that can become equal to others, or stop being it.
private func changing(in value: Any) -> [AnyObject] {
    if let items = value as? [Any] { return items.flatMap(changing) }
    return value is Kind || value is Level ? [value as AnyObject] : []
}

// Apple's NSPredicate on a Mac, and what Apple's classes ask here elsewhere, with objects of every kind that can be equal: whatever a predicate compares, no equal ones are missed for having been given in another place. Some of the variables are constants of the predicate, which are written once for several objects, and which change in between.
@Test func objectsAreAsEqualAsToNSPredicate() throws {
    var random = Seeded(state: 27)
    // the same one can be in several places
    var made: [Any] = []
    func object() -> Any {
        if Int.random(in: 0..<4, using: &random) == 0, let object = made.randomElement(using: &random) { return object }
        let n = Int.random(in: 0..<3, using: &random)
        let object: Any = switch Int.random(in: 0..<8, using: &random) {
        case 0: Kind(n)
        case 1: HashedKind(n)
        case 2: Level(n)
        case 3: UpperLevel(n)
        case 4: Point(x: n)
        case 5: Reading(x: n)
        case 6: [1, 2, 3][n...]
        default: n
        }
        made.append(object)
        return object
    }
    func list() -> [Any] { (0..<Int.random(in: 0..<6, using: &random)).map { _ in object() } }
    let sides = ["a", "b", "$v", "$w", "l[0]"], lists = ["l", "m", "$k", "{a, $v}", "SUBQUERY(l, $i, $i != $v)", "SUBQUERY($k, $i, $i IN m)"]
    var (asked, isTrue, timesWritten) = (0, 0, 0)
    for _ in 0..<3000 {
        func comparison() -> String {
            let (x, y, l, m) = (sides.randomElement(using: &random)!, sides.randomElement(using: &random)!, lists.randomElement(using: &random)!, lists.randomElement(using: &random)!)
            return ["\(x) == \(y)", "\(x) != \(y)", "\(x) IN \(l)", "\(l) CONTAINS \(x)", "\(l) == \(m)", "ANY \(l) == \(x)", "NONE \(l) IN \(m)", "SUBQUERY(\(l), $j, $j == \(x)).@count > 1", "\(l).@count > 2", "\(x) != nil"].randomElement(using: &random)!
        }
        // only of the object with the variables, which aren't compared with each other then
        func comparisonWithVariables() -> String { ["a == $v", "b == $w", "a == $w", "a != $v", "b IN $k", "l == $k", "m == $k", "ANY l == $w", "$v IN m", "ANY m IN $k", "NOT $w IN l"].randomElement(using: &random)! }
        let isAcross = Bool.random(using: &random)
        let format = (0..<Int.random(in: 1..<4, using: &random)).map { _ in isAcross ? comparisonWithVariables() : comparison() }.joined(separator: isAcross ? " AND " : " OR ")
        made = []
        let variables: [String: Any] = ["v": object(), "w": object(), "k": list()]
        let theirs = NSPredicate(format: format), ours = try CompiledPredicate(format: format)
        let names = Set(variables.keys.filter { _ in Bool.random(using: &random) })
        let constants = ObjectConstants(variables.filter { names.contains($0.key) }, in: ours.tree)
        for round in 0..<4 {
            var given: [String: Any] = ["a": object(), "b": object(), "l": list() + [object()], "m": list()]
            // a small object, a large one and so on, since only a small one can be written whole
            if round % 2 == 1 { given["large"] = String(repeating: "x", count: 600) }
            let expected = theirs.evaluate(with: given, substitutionVariables: variables)
            #expect(try ours.appleResult(with: given, substitutionVariables: variables) == expected, "\(format) of \(given) with \(variables)")
            #expect(try ours.appleResult(with: given, substitutionVariables: variables.filter { !names.contains($0.key) }, constants: constants) == expected, "\(format) of \(given) with \(variables), of which \(names) are constants")
            (asked, isTrue) = (asked + 1, isTrue + (expected ? 1 : 0))
            for object in variables.values.flatMap(changing) where Int.random(in: 0..<4, using: &random) == 0 {
                let n = Int.random(in: 0..<3, using: &random)
                if let kind = object as? Kind { kind.name = n } else { (object as! Level).x = n }
            }
        }
        timesWritten += constants?.timesWritten ?? 0
    }
    #expect(isTrue > asked / 5 && isTrue < asked * 4 / 5)
    #expect(timesWritten > 2000 && timesWritten < asked / 2, "\(timesWritten)")
}

#if canImport(ObjectiveC)
@objcMembers
#endif
private class Member: NSObject, PredicateObject {
    let name: String
    let age: Int
    var boss: Member?
    var reports: [Member] = []
    var badge: [String: Any] = [:]
    init(_ name: String, _ age: Int) { (self.name, self.age) = (name, age) }
    override var description: String { "<\(name)>" }
    var predicateValues: [String: Any?] { ["name": name, "age": age, "boss": boss, "reports": reports, "badge": badge] }
}
private final class NamedMember: Member {
    override func isEqual(_ object: Any?) -> Bool { (object as? NamedMember)?.name == name }
    override var hash: Int { name.hashValue }
}

// The same with objects that have each other under their keys, by paths of every kind: only what is on the paths of a predicate is written, and nothing may be missing.
@Test func objectsWithEachOtherAreReadAsByNSPredicate() throws {
    var random = Seeded(state: 11)
    func one<T>(_ items: [T]) -> T { items.randomElement(using: &random)! }
    func some(_ all: [Member], upTo count: Int) -> [Member] { (0..<Int.random(in: 0...count, using: &random)).map { _ in one(all) } }
    var (asked, isTrue) = (0, 0)
    for _ in 0..<4000 {
        let all = (0..<Int.random(in: 1...4, using: &random)).map { _ in Bool.random(using: &random) ? Member(one(["a", "b"]), Int.random(in: 1...3, using: &random)) : NamedMember(one(["a", "b"]), Int.random(in: 1...3, using: &random)) }
        for member in all {
            if Int.random(in: 0..<4, using: &random) > 0 { member.boss = one(all) }
            member.reports = some(all, upTo: 2)
            member.badge = ["of": one(all), "l": some(all, upTo: 2), "n": 2, "large": UInt64.max, "other": [1: 2]]
        }
        // x is the variable of a subquery, or nothing
        func object(_ x: String) -> String { one(["$v", "$w", "SELF", "\(x)boss", "\(x)boss.boss", "\(x)badge.of", "\(x)badge.of.boss", "FUNCTION(\(x)badge.of, 'valueForKeyPath:', 'boss')", x.isEmpty ? "boss" : String(x.dropLast())]) }
        func list(_ x: String) -> String { one(["$k", "\(x)reports", "\(x)badge.l", "\(x)boss.reports", "\(x)reports.boss", "{\(object(x)), \(object(x))}", "SUBQUERY(\(x)reports, $i, $i.age > 1)"]) }
        func comparison(_ x: String = "") -> String {
            one([
                "\(object(x)) == \(object(x))", "\(object(x)) != \(object(x))", "\(object(x)) == nil", "\(object(x)) IN \(list(x))", "ANY \(list(x)) == \(object(x))", "\(list(x)) == \(list(x))", "\(list(x)).@count > 1", "\(x)boss.name == \(x)name", "\(x)badge.of.boss.age == 2",
                "ANY \(x)reports.boss.name == 'a'", "\(x)reports.@max.age > \(x)age", "\(x)boss.description == '<a>'", "CAST(\(object(x)), 'NSString') == '<b>'", "\(x)badge.@count == 5", "\(x)name IN {'a', $v.name}", "$v.boss.name == \(x)boss.name",
            ])
        }
        let inside = comparison("$x."), format = one([comparison(), "\(comparison()) OR \(comparison())", "\(comparison()) AND NOT \(comparison())", "SUBQUERY(\(list("")), $x, $x != nil AND \(inside)).@count > 0"])
        let variables: [String: Any] = ["v": one(all), "w": one(all), "k": some(all, upTo: 3)]
        let theirs = NSPredicate(format: format), ours = try CompiledPredicate(format: format)
        let names = Set(variables.keys.filter { _ in Bool.random(using: &random) })
        let constants = ObjectConstants(variables.filter { names.contains($0.key) }, in: ours.tree)
        // three times each: as they are, with much more in them, and as they were
        for (given, more) in all.prefix(3).flatMap({ [($0, nil), ($0, String(repeating: "x", count: 600)), ($0, nil)] }) {
            all.forEach { $0.badge["more"] = more }
            let expected = theirs.evaluate(with: given, substitutionVariables: variables)
            #expect(try ours.appleResult(with: given, substitutionVariables: variables) == expected, "\(format)")
            #expect(try ours.appleResult(with: given, substitutionVariables: variables.filter { !names.contains($0.key) }, constants: constants) == expected, "\(format), where \(names) are constants")
            (asked, isTrue) = (asked + 1, isTrue + (expected ? 1 : 0))
        }
    }
    #expect(asked > 5000 && isTrue > asked / 5 && isTrue < asked * 4 / 5, "\(asked), \(isTrue)")
}

// How often the hash of one is asked for is how often it is written.
private final class Counted: Hashable {
    let x: Int
    nonisolated(unsafe) static var timesHashed = 0
    init(_ x: Int) { self.x = x }
    static func == (a: Counted, b: Counted) -> Bool { a.x == b.x }
    func hash(into hasher: inout Hasher) {
        Counted.timesHashed += 1
        hasher.combine(x)
    }
}

@Test func constantsAreWrittenOnce() throws {
    let ids = (0..<100).map { _ in UUID() }, rows: [[String: Any]] = ids.map { ["id": $0, "l": [$0]] } + (0..<100).map { _ in ["id": UUID(), "l": [UUID()]] }
    func check(_ format: String, _ values: [String: Any], _ variables: ([String: Any]) -> [String: Any] = { _ in [:] }, of rows: [[String: Any]], areEqual: Int, timesWritten: Int = 1) throws {
        let p = try CompiledPredicate(format: format)
        let constants = try #require(ObjectConstants(values, in: p.tree))
        let answers = try rows.map { try p.appleResult(with: $0, substitutionVariables: variables($0), constants: constants) }
        #expect(answers.count { $0 } == areEqual && constants.timesWritten == timesWritten, "\(format): \(answers.count { $0 }), written \(constants.timesWritten) times")
    }
    try check("id IN $ids", ["ids": ids], of: rows, areEqual: 100)
    try check("$ids CONTAINS id AND id != nil", ["ids": NSArray(array: ids)], of: rows, areEqual: 100)
    try check("id IN $ids", ["ids": Set(ids)], of: rows, areEqual: 100)
    try check("id == $a OR id == $b", ["a": ids[3], "b": ids[4]], of: rows, areEqual: 2)
    try check("$v IN $ids", ["ids": ids], { ["v": $0["id"]!] }, of: rows, areEqual: 100)
    try check("SUBQUERY(l, $i, $i IN $ids).@count == 1", ["ids": ids], of: rows, areEqual: 100)
    try check("ANY l IN $ids", ["ids": ids], of: rows, areEqual: 100)
    // two that are equal are compared once something is equal to both
    let readings = (0..<100).map { Reading(x: $0 / 2) }, others: [[String: Any]] = (0..<100).map { ["id": Reading(x: $0)] }
    try check("id IN $ids", ["ids": readings], of: others, areEqual: 50, timesWritten: 2)

    Counted.timesHashed = 0
    try check("id IN $ids", ["ids": (0..<100).map(Counted.init)], of: (50..<250).map { ["id": Counted($0)] }, areEqual: 50)
    #expect(Counted.timesHashed <= 100 * 4 + 200 * 2, "\(Counted.timesHashed)")
}

@Test func constantsThatCanChangeAreWrittenAgain() throws {
    let (first, second) = (UUID(), UUID())
    let list = NSMutableArray(array: [first])
    let p = try CompiledPredicate(format: "id IN $ids")
    let constants = ObjectConstants(["ids": [list, [list]] as [Any]], in: p.tree), alone = ObjectConstants(["ids": list], in: p.tree)
    func answers(_ id: Any) throws -> [Bool] { try [constants, alone].map { try p.appleResult(with: ["id": id], substitutionVariables: [:], constants: $0) } }
    #expect(try answers(second) == [false, false] && answers([first]) == [true, false])
    list.add(second)
    #expect(try answers(second) == [false, true] && answers([first]) == [false, false] && answers([first, second]) == [true, false])
    // whether two constants are equal is asked each time
    let (a, b) = (Kind(1), Kind(2))
    let q = try CompiledPredicate(format: "$a == $b OR $a.description == 'x'"), both = ObjectConstants(["a": a, "b": b], in: q.tree)
    #expect(try !q.appleResult(with: nil, substitutionVariables: [:], constants: both))
    b.name = 1
    #expect(try q.appleResult(with: nil, substitutionVariables: [:], constants: both))
}

private struct Weak { weak var object: ObjectConstants.Written? }

@Test func constantsAreKeptAsLongAsTheirPredicate() throws {
    let p = try CompiledPredicate(format: "id IN $ids")
    let object = Kind(1)
    var constants = ObjectConstants(["ids": [object, UUID()] as [Any]], in: p.tree)
    #expect(try p.appleResult(with: ["id": Kind(1)], substitutionVariables: [:], constants: constants))
    let number = try #require(try constants?.written(.objects)?.number)
    func isKept() -> Bool {
        var request = Request("{\"kept\":")
        request.append("\(number)}")
        return Library.call("forget_variables", request.bytes) { String(decoding: $0, as: UTF8.self) } == "{\"result\":true}"
    }
    let written = Weak(object: try constants?.written(.objects))
    #expect(written.object != nil)
    constants = nil
    #expect(written.object == nil && !isKept())
}

@Test func manyThreadsShareConstants() async throws {
    let objects = (0..<100).map { Level($0) }, ids = (0..<100).map { _ in UUID() }
    let p = try CompiledPredicate(format: "id IN $ids")
    let constants = ObjectConstants(["ids": objects as [Any] + ids + [Level(7)]], in: p.tree)
    await withTaskGroup(of: Void.self) { group in
        for thread in 0..<8 {
            group.addTask {
                for i in 0..<500 {
                    let n = (i * 7 + thread) % 200
                    let id: Any = n < 100 ? Level(n) : i % 2 == 0 ? ids[n - 100] : UUID()
                    let isThere = try? p.appleResult(with: ["id": id], substitutionVariables: [:], constants: constants)
                    #expect(isThere == (n < 100 || i % 2 == 0))
                }
            }
        }
    }
    #expect((2...17).contains(constants!.timesWritten))
}

@Test func numberingTakesNoLongerForMoreObjects() throws {
    struct Counted: Equatable {
        nonisolated(unsafe) static var asked = 0
        let x: Int
        static func == (a: Self, b: Self) -> Bool {
            asked += 1
            return a.x == b.x
        }
    }
    struct WithHash: Hashable {
        let x: Counted
        func hash(into hasher: inout Hasher) { hasher.combine(x.x) }
    }
    let count = 100_000
    let points = (0..<count).map { WithHash(x: Counted(x: $0)) }, names = (0..<count).map { Named("\($0)") }, plain = (0..<count).map { _ in Plain() }, readings = (0..<count).map { Counted(x: $0) }
    // with a hash each is found by it, and without one it is only compared with the variables
    #expect(try objects((points as [Any]) + names).contains("\"id\":\(2 * count),"))
    #expect(try objects((plain as [Any]) + readings, "$v IN SELF OR $w IN SELF OR SELF == nil", variables: ["v": plain[7], "w": Counted(x: 7)]).contains("\"id\":\(2 * count),"))
    // each with each would be tens of billions of comparisons
    #expect((count..<10 * count).contains(Counted.asked), "\(Counted.asked)")
}

@Test func aSetHasEachOfItsItems() throws {
    let text = try wire(NSSet(array: [10, 9.0, true, "a", NSNull(), [1], ["a": 1], NSSet(array: [2])]))
    for item in ["10", #"{"real":"9.0"}"#, "true", #""a""#, "null", "[1]", #"{"dictionary":{"a":1}}"#, #"{"set":[2]}"#] { #expect(text.contains(item)) }
    #expect(text.hasPrefix(#"{"set":["#) && text.utf8.count == #"{"set":[10,{"real":"9.0"},true,"a",null,[1],{"dictionary":{"a":1}},{"set":[2]}]}"#.utf8.count)
}

@Test func brokenTextIsRefused() throws {
    #expect(try wire(NSString(string: "a\u{FFFD}é")) == "\"a\u{FFFD}é\"")
    #if canImport(Darwin)
    let half: [unichar] = [0x61, 0xD800]
    let e = #expect(throws: ValueError.self) { try wire(NSString(characters: half, length: 2)) }
    #expect(e?.message.contains("surrogate") == true)
    #endif
}

// NSDate adds and subtracts doubles, and so the answers with fractions of a second have to be the same as Foundation's.
@Test func datesComputeAsFoundations() throws {
    let sum = try CompiledPredicate(format: "$d + $n == $e AND $e - $d == $m AND CAST(CAST($d, 'NSNumber'), 'NSDate') == $d AND $d <= CAST($s, 'NSDate')")
    for i in 0..<500 {
        let d = seconds(757_382_400 + Double(i) * 12_345.6789), n = Double(i) * 0.1
        let e = d.addingTimeInterval(n)
        #expect(try sum.evaluate(with: nil, substitutionVariables: ["d": d, "n": n, "e": e, "m": e.timeIntervalSince(d), "s": d.timeIntervalSinceReferenceDate]))
    }
}
