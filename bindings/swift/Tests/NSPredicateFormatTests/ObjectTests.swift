// Objects that a predicate knows nothing of but that they are there: a URL, a UUID and anything of a program's own. Like NSPredicateTests.swift this asks Apple's classes on a Mac and this library elsewhere.
import Foundation
import NSPredicateFormat
import Testing

#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

private class Plain: NSObject {}
private class Named: NSObject {
    var name: String
    init(_ name: String) { self.name = name }
    override func isEqual(_ object: Any?) -> Bool { (object as? Named)?.name == name }
    override var hash: Int { name.hashValue }
}
// Its hash isn't that of an equal one, which isEqual: asks for and == doesn't need.
private class Careless: NSObject {
    let name: String
    init(_ name: String) { self.name = name }
    override func isEqual(_ object: Any?) -> Bool { (object as? Careless)?.name == name }
}
private struct Point: Hashable { var x: Int }
private struct Reading: Equatable { var x: Int }
private struct Unequal { var x: Int }
private enum Color { case red, green }
private final class Station: Hashable {
    let x: Int
    init(_ x: Int) { self.x = x }
    static func == (a: Station, b: Station) -> Bool { a.x == b.x }
    func hash(into hasher: inout Hasher) { hasher.combine(x) }
}
private final class Sample: Equatable {
    let x: Int
    init(_ x: Int) { self.x = x }
    static func == (a: Sample, b: Sample) -> Bool { a.x == b.x }
}
private final class Handle {}

private let first = UUID(uuidString: "E621E1F8-C36C-495A-93FC-0C247A3E6E5F")!, second = UUID(uuidString: "F621E1F8-C36C-495A-93FC-0C247A3E6E5F")!
private func url(_ text: String) -> URL { URL(string: text)! }

// An object, another that was made alike, one that differs, and whether the first two are equal.
nonisolated(unsafe) private let kinds: [(object: Any, alike: Any, other: Any, areEqual: Bool)] = [
    (Plain(), Plain(), Plain(), false),
    (Named("a"), Named("a"), Named("b"), true),
    (Careless("a"), Careless("a"), Careless("b"), true),
    (url("https://a.b/c"), url("https://a.b/c"), url("https://a.b/d"), true),
    (url("https://a.b/c"), NSURL(string: "https://a.b/c")!, NSURL(string: "https://a.b/d")!, true),
    (first, UUID(uuidString: first.uuidString)!, second, true),
    (first, NSUUID(uuidString: first.uuidString)!, NSUUID(uuidString: second.uuidString)!, true),
    (Point(x: 1), Point(x: 1), Point(x: 2), true),
    (Reading(x: 1), Reading(x: 1), Reading(x: 2), true),
    (Color.red, Color.red, Color.green, true),
    (Station(1), Station(1), Station(2), true),
    (Sample(1), Sample(1), Sample(2), true),
    (Handle(), Handle(), Handle(), false),
]

@Test func anObjectIsEqualToItself() {
    for (x, alike, other, areEqual) in kinds {
        let object: [String: Any] = [
            "x": x, "alike": alike, "other": other, "nul": NSNull(), "one": 1, "text": "x", "l": [x, other], "a": [alike], "same": [x], "nulls": [NSNull(), x], "set": NSSet(array: [x]),
            "d": ["k": x], "e": ["k": alike], "deep": [["k": [x]]],
        ]
        func check(_ format: String, _ arguments: [Any] = [], is expected: Bool) {
            #expect(NSPredicate(format: format, argumentArray: arguments).evaluate(with: object, substitutionVariables: ["v": x, "w": alike, "many": [other, x]]) == expected, "\(format) with \(x)")
        }
        for format in [
            "x != nil AND NOT x == nil AND NOT nil == x", "x != nul AND NOT nul == x", "x != one AND x != text AND x != l AND x != d AND 1 != x",
            "x == x AND x ==[cd] x AND NOT x != x", "x != other AND NOT x == other", "x IN l AND l CONTAINS x AND x IN nulls AND x IN d AND x IN set", "NOT other IN same",
            "l.@count == 2 AND ANY l == x AND NOT ALL l == x AND NONE l == 1 AND ALL same == x", "SUBQUERY(l, $i, $i == x).@count == 1 AND SUBQUERY(l, $i, $i != x)[0] == other",
            "$v == $v AND $v != nil AND SUBQUERY($many, $i, $i == $v).@count == 1", "l == {x, other} AND same != l", "NOT x < nil AND NOT x LIKE nil AND NOT x IN nil",
        ] { check(format, is: true) }
        for format in ["x == alike", "alike == x", "alike IN l", "l CONTAINS alike", "same == a", "d == e", "$w == x", "x IN {1, $w}", "ANY l == alike", "SUBQUERY(l, $i, $i == $w).@count == 1", "ANY deep.k == a", "noindex:(x) == alike", "median:(a) == x"] {
            check(format, is: areEqual)
        }
        check("x == %@", [alike], is: areEqual)
        check("%@ == x", [alike], is: areEqual)
        check("x IN %@", [[1, alike] as [Any]], is: areEqual)
        check("d == %@", [["k": alike]], is: areEqual)
        check("x != %@ AND x != nil", [other], is: true)
        check("NONE l == %@", [1], is: true)
        // as the object itself
        #expect(NSPredicate(format: "SELF != nil AND SELF == SELF AND SELF IN {1, SELF}").evaluate(with: x))
        #expect(NSPredicate(format: "SELF == %@", argumentArray: [alike]).evaluate(with: x) == areEqual)
        #expect(NSPredicate(format: "SELF IN $l").evaluate(with: x, substitutionVariables: ["l": [other, alike]]) == areEqual)
        #expect([other, x, 1].filter { NSPredicate(format: "SELF == %@", argumentArray: [alike]).evaluate(with: $0) }.count == (areEqual ? 1 : 0))
        // in a predicate from parts, and with a variable filled in
        let p = NSComparisonPredicate(leftExpression: NSExpression(forKeyPath: "x"), rightExpression: NSExpression(forConstantValue: alike), modifier: .direct, type: .equalTo)
        #expect(p.evaluate(with: object) == areEqual && NSCompoundPredicate(notPredicateWithSubpredicate: p).evaluate(with: object) != areEqual)
        #expect(NSPredicate(format: "x == $v AND one == $n").withSubstitutionVariables(["v": alike, "n": 1]).evaluate(with: object) == areEqual)
        #expect(NSPredicate(format: "x IN $v").withSubstitutionVariables(["v": [1, alike]]).evaluate(with: object) == areEqual)
    }
}

// A struct that is neither an object nor Equatable is one of its own in each place that it is given.
@Test func aStructWithoutEquality() {
    let x = Unequal(x: 1)
    func answer(_ format: String) -> Bool { NSPredicate(format: format).evaluate(with: ["x": x, "same": x, "l": [x]], substitutionVariables: ["v": x]) }
    for format in ["x == x AND x != nil AND NOT x != x AND l == l", "$v == $v", "l.@count == 1 AND ALL l != nil", "x != same AND x != $v AND NOT x IN l"] { #expect(answer(format), "\(format)") }
    #expect(NSPredicate(format: "SELF == SELF AND SELF != %@", argumentArray: [x]).evaluate(with: x))
}

@Test func whatAPredicateReadsOfAURL() {
    let object: [String: Any] = [
        "u": url("https://me:pw@a.b:8080/c%20d/e.txt?q=1%202#f"), "r": URL(string: "e/../f.x", relativeTo: url("http://h/d/"))!, "f": URL(fileURLWithPath: "/tmp/a b", isDirectory: true), "m": url("mailto:x@y.z"),
        "n": NSURL(string: "https://a.b")!, "l": [url("https://a.b/c"), url("http://d")],
    ]
    var formats = [
        "u.absoluteString == 'https://me:pw@a.b:8080/c%20d/e.txt?q=1%202#f' AND u.relativeString == u.absoluteString AND u.description == u.absoluteString",
        "u.scheme == 'https' AND u.host == 'a.b' AND u.port == 8080 AND u.user == 'me' AND u.password == 'pw' AND u.query == 'q=1%202' AND u.fragment == 'f'",
        "u.path == '/c d/e.txt' AND u.relativePath == u.path AND u.lastPathComponent == 'e.txt' AND u.pathExtension == 'txt' AND u.pathComponents == {'/', 'c d', 'e.txt'}",
        "u.fileURL == NO AND u.isFileURL == NO AND u.hasDirectoryPath == NO AND u.baseURL == nil",
        "r.absoluteString == 'http://h/d/f.x' AND r.relativeString == 'e/../f.x' AND r.relativePath == 'e/../f.x' AND r.path == '/d/f.x' AND r.host == 'h' AND r.port == nil AND r.user == nil",
        "r.description == 'e/../f.x -- http://h/d/' AND r.baseURL.absoluteString == 'http://h/d/' AND r.absoluteURL.relativeString == 'http://h/d/f.x' AND r.absoluteURL != r",
        "f.isFileURL == YES AND f.path == '/tmp/a b' AND f.absoluteString == 'file:///tmp/a%20b/' AND f.hasDirectoryPath == YES AND f.host == nil AND f.pathComponents.@count == 3",
        "n.path == '' AND n.lastPathComponent == '' AND n.pathExtension == '' AND n.pathComponents == {} AND n.host == 'a.b'",
        "l.host == {'a.b', 'd'} AND ANY l.scheme == 'http' AND SUBQUERY(l, $u, $u.scheme == 'https')[0].absoluteString == 'https://a.b/c' AND l[1].host == 'd'",
        "CAST(n, 'NSString') == 'https://a.b' AND (n).host BEGINSWITH 'a' AND n.host MATCHES 'a.b'",
        "m.scheme == 'mailto' AND m.host == nil",
    ]
    // On a Mac these are Apple's classes, and before macOS 27 such a URL has a path.
    if #available(macOS 27, *) { formats.append("m.path == nil AND m.lastPathComponent == nil AND m.pathExtension == nil AND m.pathComponents == nil AND m.relativePath == nil") }
    for format in formats {
        for part in format.components(separatedBy: " AND ") { #expect(NSPredicate(format: part).evaluate(with: object), "\(part)") }
        #expect(NSPredicate(format: format).evaluate(with: object), "\(format)")
    }
    #expect(NSPredicate(format: "$u.host == 'a.b' AND %@.host == 'c'", argumentArray: [url("http://c")]).evaluate(with: nil, substitutionVariables: ["u": object["u"]!]))
    #expect(NSPredicate(format: "scheme == 'https' AND SELF.host == 'a.b'").evaluate(with: object["u"]))
    #expect([url("https://a.b/c"), url("http://d")].filter { NSPredicate(format: "scheme == 'http'").evaluate(with: $0) } == [url("http://d")])
}

@Test func filteringByObjects() {
    let id = UUID()
    let devices: [[String: Any]] = [
        ["id": id, "page": url("https://example.com/1"), "badges": [Point(x: 1), Point(x: 7)]],
        ["id": UUID(), "page": url("https://example.com/2"), "badges": [Point(x: 1)]],
    ]
    let mine = NSPredicate(format: "id == %@ AND %@ IN badges AND page.host == 'example.com'", argumentArray: [id, Point(x: 7)])
    #expect(devices.filter { mine.evaluate(with: $0) }.count == 1)
    #expect((devices as NSArray).filtered(using: mine).count == 1)
}

@Test func whatAPredicateReadsOfAUUID() {
    let object: [String: Any] = ["a": first, "b": second as NSUUID, "l": [["k": second], ["k": first]], "nul": NSNull()]
    for format in [
        "a < b AND a <= b AND b > a AND b >= a AND NOT b < a AND a <= a", "a BETWEEN {a, b} AND NOT b BETWEEN {a, a}", "l.@max.k == b AND l.@min.k == a", "NOT a < nil AND NOT nul > a",
        "a.UUIDString == 'E621E1F8-C36C-495A-93FC-0C247A3E6E5F' AND a.description == a.UUIDString AND CAST(a, 'NSString') == a.UUIDString",
    ] { #expect(NSPredicate(format: format).evaluate(with: object), "\(format)") }
    #expect(NSPredicate(format: "a < %@ AND NOT %@ < a", argumentArray: [second, first]).evaluate(with: object))
}

@Test func theValueIsTheObjectThatWasGiven() throws {
    func value(_ format: String, _ arguments: [Any] = [], with object: Any? = nil, context: NSMutableDictionary? = nil) -> Any? { NSExpression(format: format, argumentArray: arguments).expressionValue(with: object, context: context) }
    let (x, alike, other) = (Named("a"), Named("a"), Named("b"))
    let object: [String: Any] = ["x": x, "alike": alike, "l": [x, alike, other], "d": ["k": alike], "p": Point(x: 3), "u": url("https://a.b/c")]
    for format in ["x", "l[0]", "noindex:(x)", "CAST(x, nil)", "l[FIRST]", "$v"] { #expect(value(format, with: object, context: ["v": x]) as? Named === x, "\(format)") }
    for format in ["alike", "l[1]", "d.k", "d['k']", "SUBQUERY(l, $i, $i == x)[1]", "median:({alike})"] { #expect(value(format, with: object) as? Named === alike, "\(format)") }
    let list = try #require(value("l", with: object) as? [Named])
    #expect(list.count == 3 && list[0] === x && list[1] === alike && list[2] === other)
    let found = try #require(value("SUBQUERY(l, $i, $i != %@)", [x], with: object) as? [Named])
    #expect(found.count == 1 && found[0] === other)
    #expect((value("d", with: object) as? [String: Named])?["k"] === alike)
    #expect((value("{1, $v}", context: ["v": x]) as? [Any])?.last as? Named === x)
    #expect(value("p", with: object) as? Point == Point(x: 3) && value("{p}", with: object) as? [Point] == [Point(x: 3)])
    #expect(value("u", with: object) as? URL == url("https://a.b/c") && value("l.@count", with: object) as? Int == 3 && value("u.host", with: object) as? String == "a.b")
    #expect(NSExpression(forConstantValue: x).constantValue as? Named === x && NSExpression(forConstantValue: x).expressionValue(with: nil, context: nil) as? Named === x)
    #expect(NSExpression(format: "%@", x).constantValue as? Named === x && value("SELF", with: x) as? Named === x)
}

@Test func aNullIsNSNull() {
    let object: [String: Any] = ["nul": NSNull(), "l": [NSNull(), 1], "d": ["k": NSNull()], "p": ["q": NSNull()], "u": url("https://a.b")]
    func value(_ format: String) -> Any? { NSExpression(format: format).expressionValue(with: object, context: ["z": NSNull()]) }
    for format in ["nul", "l[0]", "l[FIRST]", "d.k", "d['k']", "noindex:(nul)", "CAST(nul, nil)", "nul.k", "p.q", "nul.@count", "{nil}[0]", "SUBQUERY(l, $i, $i == nil)[0]"] { #expect(value(format) is NSNull, "\(format)") }
    for format in ["missing", "missing.k", "d.missing", "d['missing']", "nil", "$z", "noindex:($z)", "noindex:(missing)", "u.port", "missing.@count"] { #expect(value(format) == nil, "\(format)") }
    // the object itself, and a constant
    for e in [NSExpression(forKeyPath: "a"), NSExpression(forKeyPath: "a.b"), NSExpression(format: "a.@max.k")] + ["SELF", "noindex:(SELF)", "noindex:(a)", "SELF.a", "CAST(SELF, nil)", "CAST(CAST(SELF, nil), nil)", "{SELF}[0]"].map({ NSExpression(format: $0) }) { #expect(e.expressionValue(with: NSNull(), context: nil) is NSNull, "\(e)") }
    for format in ["%@", "noindex:(%@)", "CAST(%@, nil)", "noindex:(noindex:(%@))"] { #expect(NSExpression(format: format, argumentArray: [NSNull()]).expressionValue(with: nil, context: nil) is NSNull, "\(format)") }
    for (items, isNull) in [([["k": NSNull()], [:]], true), ([[:], ["k": NSNull()]], true), ([["k": NSNull()]], true), ([NSNull()], true), ([[:], [:]], false), ([], false)] as [([Any], Bool)] {
        for format in ["l.@max.k", "l.@min.k"] { #expect((NSExpression(format: format).expressionValue(with: ["l": items], context: nil) is NSNull) == isNull, "\(format) of \(items)") }
    }
    #expect((value("l") as? [Any])?.first is NSNull && (value("d") as? [String: Any])?["k"] is NSNull && (value("{missing}") as? [Any])?.first is NSNull)
}

@Test func objectsArePrintedAsOnAMac() {
    #expect(NSPredicate(format: "a == %@", argumentArray: [first]).predicateFormat == "a == \(first)")
    #expect(NSPredicate(format: "a == %@ AND b == 1", argumentArray: [url("https://a.b/c")]).predicateFormat == "a == https://a.b/c AND b == 1")
    #expect(NSExpression(forConstantValue: first) == NSExpression(forConstantValue: first) && NSExpression(forConstantValue: first) != NSExpression(forConstantValue: second))
}

// Foundation's types that are strings to a Mac, and so to a predicate.
nonisolated(unsafe) private let strings: [Any] = [
    Notification.Name("a"), URLResourceKey(rawValue: "a"), URLFileResourceType(rawValue: "a"), RunLoop.Mode("a"), NSExceptionName(rawValue: "a"), NSCalendar.Identifier(rawValue: "a"), StringTransform(rawValue: "a"), Stream.PropertyKey(rawValue: "a"),
    StreamSocketSecurityLevel(rawValue: "a"), StreamSOCKSProxyConfiguration(rawValue: "a"), StreamSOCKSProxyVersion(rawValue: "a"), StreamNetworkServiceTypeValue(rawValue: "a"), Progress.FileOperationKind(rawValue: "a"), ProgressKind(rawValue: "a"),
    ProgressUserInfoKey(rawValue: "a"), NSAttributedString.Key("a"), NSLocale.Key(rawValue: "a"), NSTextCheckingKey(rawValue: "a"), HTTPCookiePropertyKey("a"), FileAttributeType(rawValue: "a"), FileAttributeKey(rawValue: "a"), FileProtectionType(rawValue: "a"),
    "xa".dropFirst(),
]

@Test func aStringOfFoundationIsAString() {
    for x in strings {
        let object: [String: Any] = ["x": x, "s": "a", "l": [x], "u": url("http://a")]
        for format in ["x == 'a' AND NOT x != 'a' AND x != 'b'", "x IN {'a', 'b'} AND 'a' IN l", "x == s AND x < 'b' AND x LIKE '?' AND x BEGINSWITH 'a'", "u != nil AND x.length == 1 AND $v == 'a' AND SUBQUERY(l, $i, $i == 'a').@count == 1"] {
            #expect(NSPredicate(format: format).evaluate(with: object, substitutionVariables: ["v": x]), "\(format) with \(type(of: x))")
        }
        #expect(NSPredicate(format: "s == %@ AND s IN %@", argumentArray: [x, [x]]).evaluate(with: object) && NSPredicate(format: "SELF == 'a'").evaluate(with: x), "\(type(of: x))")
        #expect(NSPredicate(format: "x == %@", argumentArray: [x]).predicateFormat == "x == \"a\"")
    }
    // and as a key
    #expect(NSPredicate(format: "k.a == 1 AND n.a == 2 AND c.a == 3").evaluate(with: ["k": [URLResourceKey(rawValue: "a"): 1], "n": [NSAttributedString.Key("a"): 2], "c": [HTTPCookiePropertyKey("a"): 3]]))
    #expect(NSPredicate(format: "a == 1").evaluate(with: [Notification.Name("a"): 1]))
}

private enum Number: Int { case one = 1 }
private enum Letter: String { case a }
private struct Tag: RawRepresentable, Hashable { var rawValue: String }
private struct Flags: OptionSet { let rawValue: Int }
private struct Pair: Collection, Equatable {
    var startIndex: Int { 0 }
    var endIndex: Int { 2 }
    func index(after i: Int) -> Int { i + 1 }
    subscript(i: Int) -> Int { i }
}

// What Foundation makes an object of, and not the value that it looks like: with one made alike, and that value.
@Test func whatLooksLikeAValueIsAnObject() {
    let others: [(Any, alike: Any, value: Any)] = [
        (Number.one, Number.one, 1), (Letter.a, Letter.a, "a"), (Tag(rawValue: "a"), Tag(rawValue: "a"), "a"), (Flags(rawValue: 1), Flags(rawValue: 1), 1), (String.Encoding.utf8, String.Encoding.utf8, 4), (String.CompareOptions.caseInsensitive, String.CompareOptions.caseInsensitive, 1),
        (Calendar.Component.day, Calendar.Component.day, "day"), (Character("a"), Character("a"), "a"), (Unicode.Scalar("a"), Unicode.Scalar("a"), "a"), ([1, 2, 3][0..<2], [1, 2, 3][0..<2], [1, 2]), (ContiguousArray([1, 2]), ContiguousArray([1, 2]), [1, 2]), (0..<2, 0..<2, [0, 1]), (0...1, 0...1, [0, 1]),
        (["a": 1].keys, ["a": 1].keys, ["a"]), (Pair(), Pair(), [0, 1]), (IndexSet([1, 2]), IndexSet([1, 2]), [1, 2]), (IndexPath(indexes: [1, 2]), IndexPath(indexes: [1, 2]), [1, 2]), (NSAttributedString(string: "a"), NSAttributedString(string: "a"), "a"), (NSString.self, NSString.self, "NSString"),
    ]
    var wide: [(Any, alike: Any, value: Any)] = []
    if #available(macOS 15, *) { wide = [(Int128(1), Int128(1), 1)] }
    for (x, alike, value) in others + wide {
        let object: [String: Any] = ["x": x, "alike": alike, "value": value, "l": [x], "values": [value]]
        for format in ["x == alike AND NOT x != alike AND x != nil", "x != value AND NOT x == value AND NOT value == x", "x IN l AND alike IN l AND NOT value IN l AND NOT x IN values", "l != values AND ANY l == alike"] { #expect(NSPredicate(format: format).evaluate(with: object), "\(format) with \(x)") }
        #expect(NSPredicate(format: "x == %@ AND value != %@ AND NOT value IN %@", argumentArray: [alike, alike, [alike]]).evaluate(with: object), "\(x)")
        #expect(NSPredicate(format: "x == $v AND value != $v").evaluate(with: object, substitutionVariables: ["v": alike]) && NSPredicate(format: "value == $v").withSubstitutionVariables(["v": alike]).evaluate(with: object) == false, "\(x)")
    }
    #expect((NSExpression(format: "x").expressionValue(with: ["x": [1, 2, 3][0..<2]], context: nil) as? ArraySlice<Int>) == [1, 2])
    #expect(NSPredicate(format: "x == %@", argumentArray: [[1, 2][0..<1]]).predicateFormat == "x == ArraySlice([1])")
}

private enum Failure: Error { case a(Int), b }
private struct Reason: Error { var x: Int }
private struct Informed: CustomNSError { var x: Int; var errorUserInfo: [String: Any] { ["x": x] } }

// A value of Foundation's own, with one made alike, the object that it is in Objective-C, and one that differs.
@Test func aValueAndItsObjectAreEqual() {
    let range = NSRange(location: 1, length: 2), calendar = Calendar(identifier: .gregorian), zone = TimeZone(identifier: "Europe/Paris")!, interval = DateInterval(start: Date(timeIntervalSinceReferenceDate: 0), duration: 5)
    let meters = Measurement(value: 1000, unit: UnitLength.meters), rect = NSRect(origin: NSPoint(x: 1, y: 2), size: NSSize(width: 3, height: 4)), day = DateComponents(year: 2020, month: 2), page = URLRequest(url: url("http://a"))
    let components = NSDateComponents()
    (components.year, components.month) = (2020, 2)
    let all: [(Any, alike: Any, object: Any, other: Any)] = [
        (IndexSet([1, 2]), IndexSet([1, 2]), NSIndexSet(indexesIn: range), NSIndexSet(index: 1)), (IndexPath(indexes: [1, 2]), IndexPath(indexes: [1, 2]), NSIndexPath(indexes: [1, 2], length: 2), IndexPath(indexes: [1])), (range, range, NSValue(range: range), NSRange(location: 1, length: 1)),
        (NSPoint(x: 1, y: 2), NSPoint(x: 1, y: 2), NSValue(point: NSPoint(x: 1, y: 2)), NSSize(width: 1, height: 2)), (NSSize(width: 1, height: 2), NSSize(width: 1, height: 2), NSValue(size: NSSize(width: 1, height: 2)), NSValue(point: NSPoint(x: 1, y: 2))), (calendar, Calendar(identifier: .gregorian), NSCalendar(identifier: .gregorian)!, Calendar(identifier: .buddhist)),
        (zone, TimeZone(identifier: "Europe/Paris")!, NSTimeZone(name: "Europe/Paris")!, TimeZone(identifier: "Europe/Rome")!), (Locale(identifier: "fr_FR"), Locale(identifier: "fr_FR"), NSLocale(localeIdentifier: "fr_FR"), Locale(identifier: "fr_CA")),
        (CharacterSet(charactersIn: "ab"), CharacterSet(charactersIn: "ab"), NSCharacterSet(charactersIn: "ab"), CharacterSet(charactersIn: "abc")), (interval, interval, NSDateInterval(start: interval.start, duration: 5), DateInterval(start: interval.start, duration: 6)),
        (URLComponents(string: "http://a")!, URLComponents(string: "http://a")!, NSURLComponents(string: "http://a")!, URLComponents(string: "http://b")!), (URLQueryItem(name: "a", value: "b"), URLQueryItem(name: "a", value: "b"), NSURLQueryItem(name: "a", value: "b"), URLQueryItem(name: "a", value: nil)),
        (rect, rect, NSValue(rect: rect), NSRect(origin: rect.origin, size: NSSize(width: 3, height: 5))), (day, DateComponents(year: 2020, month: 2), components, DateComponents(year: 2020)), (page, URLRequest(url: url("http://a")), NSURLRequest(url: url("http://a")), URLRequest(url: url("http://b"))),
        (Notification(name: .init("a")), Notification(name: .init("a")), NSNotification(name: .init("a"), object: nil), Notification(name: .init("b"))),
        // the unit counts, though == converts it
        (meters, Measurement(value: 1000, unit: UnitLength.meters), NSMeasurement(doubleValue: 1000, unit: UnitLength.meters), Measurement(value: 1, unit: UnitLength.kilometers)),
        // an error is its domain and its code, whatever else it has, unless that is in its user info
        (Reason(x: 1), Reason(x: 2), Reason(x: 3), Failure.b), (Failure.a(1), Failure.a(2), Failure.a(1), Failure.b), (Informed(x: 1), Informed(x: 1), Informed(x: 1), Informed(x: 2)), (CocoaError(.fileNoSuchFile), CocoaError(.fileNoSuchFile), NSError(domain: NSCocoaErrorDomain, code: 4), CocoaError(.fileReadUnknown)),
        (URLError(.badURL), URLError(.badURL), NSError(domain: NSURLErrorDomain, code: -1000), URLError(.cancelled)),
    ]
    for (x, alike, same, other) in all {
        let object: [String: Any] = ["x": x, "alike": alike, "same": same, "other": other, "l": [other, same]]
        for format in ["x == alike", "x == same", "same == x", "x != other", "NOT other == same", "x IN l", "ANY l == alike", "SUBQUERY(l, $i, $i == $v)[0] == x"] { #expect(NSPredicate(format: format).evaluate(with: object, substitutionVariables: ["v": alike]), "\(format) with \(x)") }
        #expect(NSPredicate(format: "same == %@ AND other != %@", argumentArray: [x, x]).evaluate(with: object), "\(x)")
    }
    // those that Foundation can put in order
    let ordered: [String: Any] = ["a": IndexPath(indexes: [1]), "b": NSIndexPath(indexes: [1, 0], length: 2), "c": IndexPath(indexes: [2]), "i": interval, "j": DateInterval(start: interval.start, duration: 6), "k": NSDateInterval(start: interval.start - 9, duration: 9)]
    for format in ["a < b AND b < c AND a <= a AND c > b AND b BETWEEN {a, c}", "i < j AND k < i AND NOT j < k AND i >= i"] { #expect(NSPredicate(format: format).evaluate(with: ordered), "\(format)") }
}

private class Species: NSObject {
    let name: String
    init(_ name: String) { self.name = name }
    override func isEqual(_ object: Any?) -> Bool { (object as? Species)?.name == name }
}
private final class Breed: Species { override var hash: Int { name.hashValue } }
private class Base: Equatable {
    let x: Int
    init(_ x: Int) { self.x = x }
    static func == (a: Base, b: Base) -> Bool { a.x == b.x }
}
private final class Derived: Base {}

@Test func anObjectOfASubclassCanBeEqual() {
    for (x, y, z) in [(Species("a"), Breed("a"), Breed("b")), (Breed("a"), Species("a"), Species("b"))] {
        let object: [String: Any] = ["x": x, "y": y, "z": z, "l": [z, y], "again": Breed("a")]
        for format in ["x == y AND y == x AND x != z", "x IN l AND ANY l == x", "x == $v AND $v IN l", "again == x AND again == y", "SUBQUERY(l, $i, $i == $v).@count == 1"] { #expect(NSPredicate(format: format).evaluate(with: object, substitutionVariables: ["v": Species("a")]), "\(format)") }
    }
    let object: [String: Any] = ["x": Base(1), "y": Derived(1), "z": Derived(2)]
    #expect(NSPredicate(format: "x == y AND y == x AND x != z AND x IN {z, y} AND x == $v AND z != $v").evaluate(with: object, substitutionVariables: ["v": Derived(1)]))
}

// However many there are, one that is equal is found, also where nothing but isEqual: or == says so.
@Test func manyObjectsWithoutAHash() {
    let careless = (0..<3000).map { Careless("\($0 / 2)") }, readings = (0..<3000).map { Reading(x: $0) }, plain = (0..<3000).map { _ in Plain() }
    let object: [String: Any] = ["careless": careless, "readings": readings, "plain": plain, "one": Careless("1400"), "a": Careless("x"), "b": Careless("x"), "r": Reading(x: 2900)]
    func answer(_ format: String, _ arguments: Any...) -> Bool { NSPredicate(format: format, argumentArray: arguments).evaluate(with: object, substitutionVariables: ["w": Careless("1300"), "many": careless]) }
    #expect(answer("$w IN careless AND %@ IN careless AND NOT %@ IN careless", Careless("1499"), Careless("1500")))
    #expect(answer("%@ IN readings AND NOT %@ IN readings", Reading(x: 2999), Reading(x: 3000)))
    #expect(answer("SUBQUERY(careless, $i, $i == %@).@count == 2", Careless("1200")))
    #expect(answer("one IN careless AND r IN readings") && answer("plain.@count == 3000 AND a == b") && answer("one IN $many AND a != one") && answer("$w IN $many"))
    // equal to two of the arguments, which are equal themselves
    #expect(answer("a == %@ AND b == %@ AND a != %@", Careless("x"), Careless("x"), Careless("y")))
    #expect(NSPredicate(format: "SELF IN %@", argumentArray: [careless]).evaluate(with: Careless("1499")))
}

@Test func whatComparesNoObjectsIsFast() {
    struct Counted: Equatable {
        nonisolated(unsafe) static var asked = 0
        let x: Int
        static func == (a: Self, b: Self) -> Bool {
            asked += 1
            return a.x == b.x
        }
    }
    let readings = (0..<100_000).map { Counted(x: $0) }, plain = (0..<100_000).map { _ in Plain() }
    let object: [String: Any] = ["readings": readings, "plain": plain, "n": 5]
    for format in ["readings.@count == 100000 AND plain.@count == 100000 AND n == 5", "readings != nil AND ALL plain != nil AND NOT 5 IN readings", "SUBQUERY(readings, $i, $i != nil).@count == 100000"] { #expect(NSPredicate(format: format).evaluate(with: object), "\(format)") }
    #expect(NSPredicate(format: "%@ IN readings AND NOT %@ IN plain", argumentArray: [Counted(x: 99_999), Plain()]).evaluate(with: object))
    // each with the constant, and each with each would be billions
    #expect(Counted.asked < 1_000_000, "\(Counted.asked)")
}

@Test func theURLOfAURLIsAURL() {
    let r = URL(string: "e", relativeTo: url("http://h/d/"))!
    func value(_ format: String) -> Any? { NSExpression(format: format).expressionValue(with: ["r": r, "u": url("http://a"), "l": [r, url("http://a")]], context: nil) }
    #expect(value("r.baseURL") as? URL == url("http://h/d/") && value("r.absoluteURL") as? URL == url("http://h/d/e") && value("l.absoluteURL") as? [URL] == [url("http://h/d/e"), url("http://a")])
    #expect(value("u.baseURL") == nil && value("u.absoluteURL") as? URL == url("http://a") && value("r.baseURL.baseURL") == nil && value("r.absoluteURL.baseURL") == nil)
    #expect(value("r.absoluteURL.absoluteURL") as? URL == url("http://h/d/e") && value("r.absoluteURL.absoluteURL.host") as? String == "h" && value("r.baseURL.absoluteURL.path") as? String == value("r.baseURL.path") as? String)
}

@Test func aKeyThatIsAConstantIsRead() {
    let e = NSExpression(forFunction: NSExpression(forKeyPath: "u"), selectorName: "valueForKeyPath:", arguments: [NSExpression(forConstantValue: "host")])
    #expect(e.expressionValue(with: ["u": url("https://a.b")], context: nil) as? String == "a.b")
}

@Test func manyObjects() {
    struct Counted: Hashable {
        nonisolated(unsafe) static var asked = 0
        let x: Int
        static func == (a: Self, b: Self) -> Bool {
            asked += 1
            return a.x == b.x
        }
        func hash(into hasher: inout Hasher) { hasher.combine(x) }
    }
    let points = (0..<20_000).map { Counted(x: $0) }, objects = (0..<20_000).map { _ in Plain() }, names = (0..<20_000).map { Named("\($0 / 2)") }
    let object: [String: Any] = ["points": points, "objects": objects, "names": names]
    #expect(NSPredicate(format: "%@ IN points AND NOT %@ IN points", argumentArray: [Counted(x: 19_999), Counted(x: 20_000)]).evaluate(with: object))
    #expect(NSPredicate(format: "$o IN objects AND objects.@count == 20000").evaluate(with: object, substitutionVariables: ["o": objects[19_999]]))
    #expect(NSPredicate(format: "SUBQUERY(names, $n, $n == %@).@count == 2", argumentArray: [Named("7000")]).evaluate(with: object))
    // those with a hash are found by it
    #expect(Counted.asked < 200_000, "\(Counted.asked)")
}

nonisolated(unsafe) private let shared = NSPredicate(format: "x == %@ AND x IN l AND NOT other IN l", argumentArray: [Point(x: 1)])

@Test func threadsWithTheirOwnObjects() async {
    await withTaskGroup(of: Bool.self) { group in
        for i in 0..<8 {
            group.addTask {
                (0..<200).allSatisfy { n in
                    let object: [String: Any] = i % 2 == 0 ? ["other": Named("\(n)"), "x": Point(x: 1), "l": [Point(x: n), Point(x: 1)]] : ["x": Point(x: 2), "l": [Point(x: 2)], "other": Handle()]
                    return shared.evaluate(with: object) == (i % 2 == 0)
                }
            }
        }
        for await answer in group { #expect(answer) }
    }
}

@Test func whatWouldHaveToReadAnObjectEndsTheProcess() async {
    await #expect(processExitsWith: .failure) { _ = NSPredicate(format: "x < 5").evaluate(with: ["x": Plain()]) }
    await #expect(processExitsWith: .failure) { _ = NSPredicate(format: "x.name == nil").evaluate(with: ["x": Plain()]) }
    await #expect(processExitsWith: .failure) { _ = NSPredicate(format: "x LIKE '*'").evaluate(with: ["x": first]) }
    await #expect(processExitsWith: .failure) { _ = NSPredicate(format: "u.name == nil").evaluate(with: ["u": url("https://a.b")]) }
    await #expect(processExitsWith: .failure) { _ = NSPredicate(format: "ANY x == 1").evaluate(with: ["x": [1, 2][0..<1]]) }
    await #expect(processExitsWith: .failure) { _ = NSPredicate(format: "x LIKE 'a'").evaluate(with: ["x": Character("a")]) }
    await #expect(processExitsWith: .failure) { _ = NSPredicate(format: "ANY u == 1").evaluate(with: ["u": url("https://a.b")]) }
}

// An object that counts how often its hash is asked for. On Linux and Windows that is how often it is written for the library, and a Mac never asks.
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

@Test func aListOfConstantsIsReadOnce() {
    let list = (0..<100).map(Counted.init), rows = (50..<250).map { ["id": Counted($0), "l": [Counted($0)]] as [String: Any] }
    let one = Counted(7)
    for p in [
        NSPredicate(format: "id IN %@", list), NSPredicate(format: "%@ CONTAINS id", NSArray(array: list)), NSPredicate(format: "id IN $ids").withSubstitutionVariables(["ids": list]), NSPredicate(format: "ANY l IN %@", list),
        NSCompoundPredicate(andPredicateWithSubpredicates: [NSPredicate(format: "id IN %@", list), NSPredicate(format: "id != %@", argumentArray: [one])]),
    ] {
        Counted.timesHashed = 0
        #expect(rows.filter { p.evaluate(with: $0) }.count == 50 && NSArray(array: rows).filtered(using: p).count == 50, "\(p.predicateFormat.prefix(20))")
        // each row can be hashed a few times, and the list isn't for each of them
        #expect(Counted.timesHashed < 3000, "\(Counted.timesHashed)")
    }
    Counted.timesHashed = 0
    let equal = NSExpression(format: "SUBQUERY(%@, $i, $i == id)", list)
    for (n, row) in rows.enumerated() { #expect((equal.expressionValue(with: row, context: nil) as? [Any])?.first as? Counted === (n < 50 ? list[n + 50] : nil)) }
    #expect(Counted.timesHashed < 3000, "\(Counted.timesHashed)")
}

@Test func constantsThatChange() {
    let a = Named("a"), list = NSMutableArray(array: [a, first])
    let p = NSPredicate(format: "x IN %@", list), q = NSPredicate(format: "x == %@", a)
    for _ in 0..<3 { #expect(p.evaluate(with: ["x": Named("a")]) && !p.evaluate(with: ["x": second]) && p.evaluate(with: ["x": first]) && q.evaluate(with: ["x": Named("a")])) }
    list.add(second)
    #expect(p.evaluate(with: ["x": second]))
    a.name = "b"
    #expect(!p.evaluate(with: ["x": Named("a")]) && p.evaluate(with: ["x": Named("b")]) && !q.evaluate(with: ["x": Named("a")]) && q.evaluate(with: ["x": Named("b")]))
}

@Test func anArgumentThatIsNotUsedIsIgnored() {
    let link = url("https://a.b/c")
    for arguments in [[link], [Point(x: 1), 2], [UInt64.max, NSExpression(forKeyPath: "a")], [["k": first]]] as [[Any]] {
        #expect(NSPredicate(format: "a == 1", argumentArray: arguments).evaluate(with: ["a": 1]))
        #expect(NSPredicate(format: "a == %@ AND '%@' != a AND x == %@", argumentArray: [1, link] + arguments).evaluate(with: ["a": 1, "x": link]))
        #expect(NSExpression(format: "a + %d", argumentArray: [1] + arguments).expressionValue(with: ["a": 1], context: nil) as? Int == 2)
    }
}

private class Unhashed: NSObject {
    let name: String
    init(_ name: String) { self.name = name }
    override func isEqual(_ object: Any?) -> Bool { (object as? Unhashed)?.name == name }
}
private final class Hashed: Unhashed { override var hash: Int { name.hashValue } }

@Test func aVariableWithTheNameOfAConstantDoesNotReplaceIt() {
    let (u, w) = (UUID(), UUID())
    #expect(NSPredicate(format: "x == %@", argumentArray: [u]).evaluate(with: ["x": u], substitutionVariables: ["object_0": w]))
    #expect(NSPredicate(format: "x IN %@", argumentArray: [[u]]).evaluate(with: ["x": u], substitutionVariables: ["object_0": w, "object_1": w]))
    let host = NSExpression(format: "%@.host", argumentArray: [URL(string: "https://a/")!])
    #expect(host.expressionValue(with: nil, context: ["object_0": URL(string: "https://b/")!]) as? String == "a")
}

// The same object in the evaluated object and in a variable can be equal to others in both.
@Test func anObjectThatIsAVariableToo() {
    let x = Careless("x"), y = Careless("y")
    func answer(_ format: String, _ object: [String: Any], _ variables: [String: Any]) -> Bool { NSPredicate(format: format).evaluate(with: object, substitutionVariables: variables) }
    #expect(answer("a == $v AND a == $w AND a != $u", ["a": x], ["v": x, "w": Careless("x"), "u": y]))
    // one with a hash is equal to those without
    let (hashed, plain) = (Hashed("x"), (0..<3).map { _ in Unhashed("x") })
    #expect(answer("a IN $k AND a == $w", ["a": Hashed("x")], ["k": [plain[0], hashed, plain[1]], "w": plain[2]]))
    #expect(answer("a IN l AND $k.@count == 1", ["a": Careless("x"), "l": [y, x]], ["k": [x]]))
    #expect(NSPredicate(format: "a == %@ AND a == %@ AND a == $v", argumentArray: [x, Careless("x")]).evaluate(with: ["a": x], substitutionVariables: ["v": Careless("x")]))
}
