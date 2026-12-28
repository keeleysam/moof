// This file is written as an app for Apple's platforms is, with the import of NSPredicateFormat added. On a Mac it asks Apple's NSPredicate, which shows that what it expects is right, and elsewhere this library.
import Foundation
import NSPredicateFormat
import Testing

private var ann: [String: Any] {
    ["name": "Ann", "age": 34, "height": 1.7, "admin": true, "tags": ["a", "b"], "address": ["city": "Oslo"], "born": Date(timeIntervalSinceReferenceDate: -300_000_000)]
}
private var bob: [String: Any] {
    ["name": "bob", "age": 19, "height": 1.8, "admin": false, "tags": [String](), "address": ["city": "Paris"], "born": Date(timeIntervalSinceReferenceDate: 0)]
}

private func names(_ p: NSPredicate) -> [String] { [ann, bob].filter { p.evaluate(with: $0) }.map { $0["name"] as! String } }

@Test func formatsWithArguments() {
    let minimum = 21
    let name = "Ann"
    let small: Int32 = 34
    let float: Float = 1.75
    #expect(names(NSPredicate(format: "age > 21")) == ["Ann"])
    #expect(names(NSPredicate(format: "name == %@", name)) == ["Ann"])
    #expect(names(NSPredicate(format: "name == %@", name as NSString)) == ["Ann"])
    #expect(names(NSPredicate(format: "age >= %d", minimum)) == ["Ann"])
    #expect(names(NSPredicate(format: "age >= %ld", minimum)) == ["Ann"])
    #expect(names(NSPredicate(format: "age == %d", small)) == ["Ann"])
    #expect(names(NSPredicate(format: "height > %f", 1.75)) == ["bob"])
    #expect(names(NSPredicate(format: "height > %f", float)) == ["bob"])
    #expect(names(NSPredicate(format: "admin == %@", NSNumber(value: true))) == ["Ann"])
    #expect(names(NSPredicate(format: "age == %@", NSNumber(value: 19))) == ["bob"])
    #expect(names(NSPredicate(format: "%K == %@", "address.city", "Oslo")) == ["Ann"])
    #expect(names(NSPredicate(format: "% K == %@ AND name != '%K'", "address.city", "Oslo")) == ["Ann"])
    #expect(names(NSPredicate(format: "%K BEGINSWITH[cd] %@ OR age < %d", "name", "ÁN", 20)) == ["Ann", "bob"])
    #expect(names(NSPredicate(format: "name IN %@", ["Ann", "Eve"])) == ["Ann"])
    #expect(names(NSPredicate(format: "name IN %@", ["bob"] as NSArray)) == ["bob"])
    #expect(names(NSPredicate(format: "ANY tags == %@", "b")) == ["Ann"])
    #expect(names(NSPredicate(format: "SUBQUERY(tags, $t, $t == 'a' AND age == 34).@count == 1")) == ["Ann"])
    #expect(names(NSPredicate(format: "%K == %@ AND age > %@", argumentArray: ["name", "Ann", 30])) == ["Ann"])
    #expect(names(NSPredicate(format: "name LIKE 'b*'", argumentArray: nil)) == ["bob"])
}

@Test func datesInAFormat() {
    #expect(names(NSPredicate(format: "born < %@", Date(timeIntervalSinceReferenceDate: -1) as NSDate)) == ["Ann"])
    #expect(names(NSPredicate(format: "born > %@ AND born < %@", Date.distantPast as NSDate, Date.distantFuture as NSDate)) == ["Ann", "bob"])
    #expect(NSPredicate(format: "SELF == %@", Date.distantFuture as NSDate).evaluate(with: Date.distantFuture))
    #expect(NSPredicate(format: "CAST(%@, 'NSString') == '0001-01-01 00:00:00 +0000'", Date.distantPast as NSDate).evaluate(with: nil))
}

@Test func withTheRestOfFoundation() {
    let both = NSCompoundPredicate(andPredicateWithSubpredicates: [NSPredicate(format: "age > 1"), NSCompoundPredicate(notPredicateWithSubpredicate: NSPredicate(format: "name == 'Ann'"))])
    #expect(names(both) == ["bob"])
    #expect(NSArray(array: [1, 5, 9]).filtered(using: NSPredicate(format: "SELF > %d", 4)).count == 2)
    let array = NSMutableArray(array: ["apple", "banana", "avocado"])
    array.filter(using: NSPredicate(format: "SELF BEGINSWITH 'a'"))
    #expect(array.count == 2)
    #expect(NSSet(array: ["a", "b"]).filtered(using: NSPredicate(format: "SELF == 'a'")).count == 1)
}

@Test func objectsOfAnyKind() {
    #expect(NSPredicate(format: "SELF MATCHES %@", "[A-Z0-9a-z._%+-]+@[A-Za-z0-9.-]+\\.[A-Za-z]{2,}").evaluate(with: "ann@example.com"))
    let made: NSPredicate = .init(format: "SELF == 1")
    #expect(made.evaluate(with: 1) && made.evaluate(with: true) && !made.evaluate(with: 2))
    let build: (String) -> NSPredicate = { NSPredicate(format: "SELF CONTAINS[c] %@", $0) }
    #expect(build("NAN").evaluate(with: "banana"))
    #expect(NSPredicate(format: "a == nil").evaluate(with: nil))
}

@Test func propertiesOfValues() {
    #expect(names(NSPredicate(format: "name.length == 3 AND name.uppercaseString == 'ANN'")) == ["Ann"])
    #expect(names(NSPredicate(format: "age.stringValue BEGINSWITH '3'")) == ["Ann"])
    #expect(NSPredicate(format: "SELF.length == {1, 2}").evaluate(with: ["a", "bc"]))
    #expect(NSPredicate(format: "SELF.length == 2").evaluate(with: "😀"))
}

@Test func variables() {
    let p = NSPredicate(format: "age > $limit AND name == $name")
    #expect(p.evaluate(with: ann, substitutionVariables: ["limit": 30, "name": "Ann"]))
    #expect(names(p.withSubstitutionVariables(["limit": 10, "name": "bob"])) == ["bob"])
    let half = p.withSubstitutionVariables(["limit": 10])
    #expect(half.evaluate(with: bob, substitutionVariables: ["limit": 100, "name": "bob"]))
    #expect(names(NSCompoundPredicate(orPredicateWithSubpredicates: [p, p]).withSubstitutionVariables(["limit": 10, "name": "Ann"])) == ["Ann"])
}

private final class Model {
    var name = "Ann"
    var predicate: NSPredicate?
    lazy var byName = NSPredicate(format: "name == %@", name)
}

@Test func predicatesInProperties() {
    let model = Model()
    model.predicate = NSPredicate(format: "admin == YES")
    #expect(names(model.predicate!) + names(model.byName) == ["Ann", "Ann"])
}

// What Apple's class raises an exception for, Swift can't catch, so there and here the process ends.
@Test func errorsEndTheProcess() async {
    await #expect(processExitsWith: .failure) { _ = NSPredicate(format: "age >=") }
    await #expect(processExitsWith: .failure) { _ = NSPredicate(format: "age == %@ AND name == %@", argumentArray: [1]) }
    await #expect(processExitsWith: .failure) { _ = NSPredicate(format: "SELF BEGINSWITH 'a'").evaluate(with: 5) }
    await #expect(processExitsWith: .failure) { _ = NSPredicate(format: "SELF == $x").evaluate(with: 5) }
}

// Below are NSComparisonPredicate, NSCompoundPredicate and NSExpression, taken apart and put together.

private func compare(_ left: NSExpression, _ type: NSComparisonPredicate.Operator, _ right: NSExpression, _ options: NSComparisonPredicate.Options = []) -> NSComparisonPredicate {
    NSComparisonPredicate(leftExpression: left, rightExpression: right, modifier: .direct, type: type, options: options)
}
private func key(_ path: String) -> NSExpression { NSExpression(forKeyPath: path) }
private func constant(_ value: Any?) -> NSExpression { NSExpression(forConstantValue: value) }

@Test func predicatesFromParts() {
    let adult = compare(key("age"), .greaterThanOrEqualTo, constant(21))
    let named = NSComparisonPredicate(leftExpression: key("name"), rightExpression: constant("A"), modifier: .direct, type: .beginsWith, options: [.caseInsensitive, .diacriticInsensitive])
    #expect(names(adult) == ["Ann"] && names(NSCompoundPredicate(andPredicateWithSubpredicates: [adult, named])) == ["Ann"])
    #expect(names(NSCompoundPredicate(orPredicateWithSubpredicates: [adult, NSPredicate(format: "name == 'bob'")])) == ["Ann", "bob"])
    #expect(names(NSCompoundPredicate(notPredicateWithSubpredicate: adult)) == ["bob"])
    #expect(names(NSCompoundPredicate(type: .and, subpredicates: [])) == ["Ann", "bob"] && names(NSCompoundPredicate(type: .or, subpredicates: [])) == [])
    // only the first of these counts
    #expect(names(NSCompoundPredicate(type: .not, subpredicates: [adult, NSPredicate(value: true)])) == ["bob"])
    #expect(names(NSComparisonPredicate(leftExpression: key("tags"), rightExpression: constant("b"), modifier: .any, type: .equalTo)) == ["Ann"])
    #expect(adult.leftExpression.keyPath == "age" && adult.rightExpression.constantValue as? Int == 21 && adult.predicateOperatorType == .greaterThanOrEqualTo)
    #expect(named.options == [.caseInsensitive, .diacriticInsensitive] && named.comparisonPredicateModifier == .direct)
    #expect(adult.evaluate(with: ["age": NSExpression(format: "30")].mapValues { $0.constantValue! }))
}

@Test func aPredicateFromAFormatIsOneOfTheClasses() throws {
    let p = NSPredicate(format: "NONE tags == 'x' AND (age > %d OR name IN {'bob', $other})", 30)
    let and = try #require(p as? NSCompoundPredicate)
    #expect(and.compoundPredicateType == .and && and.subpredicates.count == 2)
    let not = try #require(and.subpredicates[0] as? NSCompoundPredicate), or = try #require(and.subpredicates.last as? NSCompoundPredicate)
    let any = try #require(not.subpredicates.first as? NSComparisonPredicate)
    #expect(not.compoundPredicateType == .not && any.comparisonPredicateModifier == .any && or.compoundPredicateType == .or)
    let parts = or.subpredicates.compactMap { $0 as? NSComparisonPredicate }
    #expect(parts.map(\.predicateOperatorType) == [.greaterThan, .in])
    let list = try #require(parts[1].rightExpression.collection as? [NSExpression])
    #expect(list.map(\.expressionType) == [.constantValue, .variable] && list[1].variable == "other" && list[0].constantValue as? String == "bob")
    #expect(names(NSCompoundPredicate(orPredicateWithSubpredicates: [parts[0], any])) == ["Ann"])
    #expect(NSPredicate(format: "a == 1") is NSComparisonPredicate && !(NSPredicate(format: "TRUEPREDICATE") is NSCompoundPredicate) && !(NSPredicate(format: "a == 1") is NSCompoundPredicate))
    #expect(NSPredicate(format: "TRUEPREDICATE").evaluate(with: nil) && !NSPredicate(format: "FALSEPREDICATE").evaluate(with: nil))
}

@Test func everyTypeOfExpression() throws {
    func left(_ format: String) throws -> NSExpression { try #require(NSPredicate(format: format + " == 1") as? NSComparisonPredicate).leftExpression }
    let sum = try left("a + 2")
    #expect(sum.expressionType == .function && sum.function == "add:to:" && sum.arguments?.count == 2 && sum.operand.expressionType == .constantValue)
    let path = try left("$x.b.c")
    #expect(path.function == "valueForKeyPath:" && path.operand.variable == "x")
    let specifier = try #require(path.arguments?.first)
    #expect(specifier.expressionType.rawValue == 10 && specifier.keyPath == "b.c")
    #expect(try left("l[FIRST]").arguments?.last?.expressionType.rawValue == 11)
    let subquery = try left("SUBQUERY(l, $y, $y > 1)")
    #expect(subquery.expressionType == .subquery && subquery.variable == "y" && (subquery.collection as? NSExpression)?.keyPath == "l" && subquery.predicate is NSComparisonPredicate)
    #expect(try left("SELF").expressionType == .evaluatedObject)
    let built = NSExpression(forSubquery: key("l"), usingIteratorVariable: "y", predicate: compare(NSExpression(forVariable: "y"), .greaterThan, constant(1)))
    #expect(built == subquery && built.predicate == subquery.predicate)
    let called = NSExpression(forFunction: NSExpression(forVariable: "x"), selectorName: "valueForKeyPath:", arguments: [constant("b.c")])
    #expect(called.operand.variable == "x" && called.arguments?.first?.constantValue as? String == "b.c" && called != path)
    let set = NSExpression(forUnionSet: key("a"), with: key("b")), other = NSExpression(forIntersectSet: key("a"), with: key("b")), minus = NSExpression(forMinusSet: key("a"), with: key("b"))
    #expect(set.expressionType == .unionSet && set.left.keyPath == "a" && set.right.keyPath == "b" && other.expressionType == .intersectSet && minus.expressionType == .minusSet && set != other)
    let either = NSExpression(forConditional: NSPredicate(format: "a == 1"), trueExpression: key("b"), falseExpression: constant(2))
    #expect(either.expressionType == .conditional && either.true.keyPath == "b" && either.false.constantValue as? Int == 2 && either.predicate is NSComparisonPredicate)
    #expect(NSExpression.expressionForAnyKey().expressionType == .anyKey && NSExpression(forAggregate: [key("a")]).expressionType == .aggregate)
}

// One that is made of parts has the value that the same one has in a format.
@Test func theLessCommonExpressionsHaveValues() {
    let key = { NSExpression(forKeyPath: $0) }, constant = { NSExpression(forConstantValue: $0) }
    func isEqual(_ a: NSExpression, _ b: NSExpression) -> NSPredicate { NSComparisonPredicate(leftExpression: a, rightExpression: b, modifier: .direct, type: .equalTo) }
    func sorted(_ value: Any?) -> [String] { ((value as? NSSet)?.allObjects ?? value as? [Any] ?? [value ?? "nil"]).map { "\($0)" }.sorted() }
    let object: [String: Any] = ["s": Set([1, 2]), "l": [2, 3], "n": 1, "name": "Ann", "rows": [["l": [1, 2], "n": 1], ["l": [2], "n": 1]] as [[String: Any]]]
    for (made, format, expected) in [
        (NSExpression(forUnionSet: key("s"), with: key("l")), "s UNION l", NSSet(array: [1, 2, 3])), (NSExpression(forIntersectSet: key("s"), with: key("l")), "s INTERSECT l", NSSet(array: [2])), (NSExpression(forMinusSet: key("s"), with: constant([2, 3])), "s MINUS {2, 3}", NSSet(array: [1])),
        (NSExpression(forUnionSet: NSExpression(forMinusSet: key("s"), with: key("l")), with: NSExpression(forAggregate: [constant(7), key("n")])), "(s MINUS l) UNION {7, n}", NSSet(array: [1, 7])),
        (NSExpression(forConditional: NSPredicate(format: "n == 1"), trueExpression: key("name"), falseExpression: constant("none")), "TERNARY(n == 1, name, 'none')", "Ann"), (NSExpression(forConditional: NSPredicate(format: "n > %@", argumentArray: [1]), trueExpression: key("name"), falseExpression: constant(2)), "TERNARY(n > 1, name, 2)", 2),
        (NSExpression(forFunction: "bitwiseOr:with:", arguments: [key("n"), constant(6)]), "n | 6", 7), (NSExpression(forFunction: "onesComplement:", arguments: [key("n")]), "~n", -2), (NSExpression(forFunction: "leftshift:by:", arguments: [key("n"), constant(3)]), "n << 3", 8),
        (NSExpression(forFunction: "objectFrom:withIndex:", arguments: [key("l"), key("n")]), "l[n]", 3), (key("rows.@unionOfArrays.l"), "rows.@unionOfArrays.l", [1, 2, 2]), (key("rows.@distinctUnionOfObjects.n"), "rows.@distinctUnionOfObjects.n", [1]),
    ] as [(NSExpression, String, Any)] {
        for expression in [made, NSExpression(format: format)] {
            let value = expression.expressionValue(with: object, context: nil)
            #expect((value is NSSet) == (expected is NSSet) && sorted(value) == sorted(expected), "\(format): \(String(describing: value))")
            #expect(isEqual(expression, constant(expected)).evaluate(with: object) && !isEqual(expression, constant("other")).evaluate(with: object), "\(format)")
        }
    }
    // the number of an assignment, which has no name on a Mac
    #expect(NSExpression(format: "$x := 1").expressionType.rawValue == 12)
}

@Test func constantsAreFoundationsObjects() throws {
    let number = constant(5).constantValue
    #expect(number as? Int == 5 && number as? Double == 5 && number as? NSNumber == 5 && constant(1.5).constantValue as? Double == 1.5 && constant(1.5).constantValue as? Int == nil)
    #expect(constant("a").constantValue as? String == "a" && constant("a").constantValue as? NSString == "a" && constant(true).constantValue as? Bool == true)
    #expect(constant([1, 2]).constantValue as? [Int] == [1, 2] && constant(["a": 1]).constantValue as? [String: Int] == ["a": 1] && constant(Set(["a"])).constantValue as? Set<String> == ["a"])
    #expect(constant(nil).constantValue == nil && constant(Date(timeIntervalSinceReferenceDate: 1)).constantValue as? Date == Date(timeIntervalSinceReferenceDate: 1))
    let comparison = try #require(NSPredicate(format: "a == 5 AND b IN %@", ["x", "y"]) as? NSCompoundPredicate).subpredicates.compactMap { $0 as? NSComparisonPredicate }
    #expect(comparison[0].rightExpression.constantValue as? Double == 5 && comparison[1].rightExpression.constantValue as? [String] == ["x", "y"])
    let id = UUID()
    #expect(constant(id).constantValue as? UUID == id)
}

@Test func valuesOfExpressions() {
    func value(_ format: String, _ context: NSMutableDictionary? = nil) -> Any? { NSExpression(format: format).expressionValue(with: ["a": 2, "l": [3, 1, 2], "s": "x"] as [String: Any], context: context) }
    #expect(value("1 + 2 * 3") as? Int == 7 && value("a / 4.0") as? Double == 0.5 && value("a ** 3") as? Int == 8 && value("7 / 2") as? NSNumber == 3)
    #expect(value("s") as? String == "x" && value("missing") == nil && value("max:(l)") as? Int == 3 && value("SUBQUERY(l, $x, $x > 1)") as? [Int] == [3, 2])
    #expect(value("a + $more", ["more": 5]) as? Int == 7)
    #expect(NSExpression(format: "%K * %d", "a", 4).expressionValue(with: ["a": 3], context: nil) as? Int == 12)
    #expect(NSExpression(format: "%K * %@", argumentArray: ["a", 4]).expressionValue(with: ["a": 3], context: nil) as? Double == 12)
    #expect(NSExpression(forFunction: "abs:", arguments: [constant(-3)]).expressionValue(with: nil, context: nil) as? Int == 3)
    #expect(NSExpression.expressionForEvaluatedObject().expressionValue(with: "me", context: nil) as? String == "me" && key("a").expressionValue(with: ["a": "b"], context: nil) as? String == "b")
}

@Test func equalPredicates() {
    let p = NSPredicate(format: "a == 1 AND b BEGINSWITH 'x'")
    let q = NSCompoundPredicate(andPredicateWithSubpredicates: [compare(key("a"), .equalTo, constant(1.0)), compare(key("b"), .beginsWith, constant("x"))])
    #expect(p == q && q == p && p.hash == q.hash && Set([p, q, NSPredicate(format: "a == 1")]).count == 2)
    #expect(p != NSPredicate(format: "a == 1 AND b BEGINSWITH[c] 'x'") && p != NSPredicate(format: "a == 1 OR b BEGINSWITH 'x'") && NSPredicate(format: "a == 1") != p && p != NSPredicate(value: true))
    #expect(NSPredicate(format: "(a == 1 AND b == 1) AND c == 1") != NSCompoundPredicate(andPredicateWithSubpredicates: [NSPredicate(format: "a == 1 AND b == 1"), NSPredicate(format: "c == 1")]))
    #expect(key("a") == key("a") && key("a") != key("b") && constant(1) == constant(true) && constant(1) != constant("1") && constant(Double.nan) == constant(Double.nan) && key("a") != NSExpression(forVariable: "a"))
    #expect(key("a").copy() as? NSExpression == key("a") && q.copy() as? NSPredicate == q && q.copy() is NSCompoundPredicate && (p.copy() as? NSPredicate)?.evaluate(with: ["a": 1, "b": "xy"]) == true)
    #expect([p, q].firstIndex(of: q) == 0)
}

@Test func compoundsWithClosures() {
    let long = NSPredicate { object, _ in ((object as? [String: Any])?["name"] as? String)?.count == 3 }
    let limited = NSPredicate { _, variables in variables?["limit"] as? Int == 10 }
    let p = NSCompoundPredicate(andPredicateWithSubpredicates: [long, NSPredicate(format: "age > $limit")])
    #expect(!p.evaluate(with: bob, substitutionVariables: ["limit": 20]) && p.evaluate(with: ann, substitutionVariables: ["limit": 20]))
    #expect(names(p.withSubstitutionVariables(["limit": 20])) == ["Ann"])
    #expect(NSCompoundPredicate(orPredicateWithSubpredicates: [limited, NSPredicate(value: false)]).evaluate(with: nil, substitutionVariables: ["limit": 10]))
    #expect(names(NSCompoundPredicate(notPredicateWithSubpredicate: NSCompoundPredicate(orPredicateWithSubpredicates: [NSPredicate(value: false), p.withSubstitutionVariables(["limit": 20])]))) == ["bob"])
    #expect(!limited.withSubstitutionVariables(["limit": 10]).evaluate(with: nil))
}

@Test func substitutionKeepsTheClass() {
    let comparison: NSComparisonPredicate = compare(key("age"), .greaterThan, NSExpression(forVariable: "limit")).withSubstitutionVariables(["limit": 20])
    #expect(names(comparison) == ["Ann"] && comparison.rightExpression.constantValue as? Int == 20)
    let compound: NSCompoundPredicate = NSCompoundPredicate(notPredicateWithSubpredicate: NSPredicate(format: "age > $limit AND name == $name")).withSubstitutionVariables(["limit": 20])
    #expect(compound.compoundPredicateType == .not && !compound.evaluate(with: ann, substitutionVariables: ["name": "Ann"]) && compound.evaluate(with: bob, substitutionVariables: ["name": "bob"]))
    #expect(NSPredicate(format: "a == $x").withSubstitutionVariables(["x": 1]) is NSComparisonPredicate)
    #expect(NSPredicate(format: "a == $x").withSubstitutionVariables(["x": 1]) == NSPredicate(format: "a == 1"))
}

private class Always: NSPredicate {
    #if !canImport(Darwin)
    // Foundation's class has no init() for a subclass to get
    init() { super.init(value: true) }
    #endif
    override func evaluate(with object: Any?, substitutionVariables bindings: [String: Any]?) -> Bool { true }
}
private class Opposite: NSComparisonPredicate {
    let note: String
    init(_ note: String) {
        self.note = note
        super.init(leftExpression: key("age"), rightExpression: constant(21), modifier: .direct, type: .greaterThan, options: [])
    }
    required init?(coder: NSCoder) { nil }
    override func evaluate(with object: Any?, substitutionVariables bindings: [String: Any]?) -> Bool { !super.evaluate(with: object, substitutionVariables: bindings) }
}
private class All: NSCompoundPredicate {
    override var description: String { "all of " + super.description }
}

@Test func classesOfYourOwn() {
    let opposite = Opposite("a note")
    #expect(names(opposite) == ["bob"] && opposite.leftExpression.keyPath == "age")
    let both = All(type: .and, subpredicates: [Always(), opposite])
    #expect(All(type: .and, subpredicates: [NSPredicate(format: "a == 1")]).description.hasPrefix("all of a == 1"))
    #expect(names(both) == ["bob"] && (both.subpredicates[1] as? Opposite)?.note == "a note")
    #expect(names(NSCompoundPredicate(notPredicateWithSubpredicate: both)) == ["Ann"])
    #expect(Always().withSubstitutionVariables(["a": 1]).evaluate(with: nil))
}

// A program that goes through a predicate, to make another query language of it.
private func query(_ p: NSPredicate) -> String {
    switch p {
    case let compound as NSCompoundPredicate:
        let parts = compound.subpredicates.map { query($0 as! NSPredicate) }
        switch compound.compoundPredicateType {
        case .not: return "not \(parts[0])"
        case .and: return "(" + parts.joined(separator: " and ") + ")"
        case .or: return "(" + parts.joined(separator: " or ") + ")"
        @unknown default: return "?"
        }
    case let comparison as NSComparisonPredicate:
        let sides = [comparison.leftExpression, comparison.rightExpression].map(query)
        switch comparison.predicateOperatorType {
        case .equalTo: return sides.joined(separator: " = ")
        case .lessThan, .lessThanOrEqualTo: return sides.joined(separator: " < ")
        case .contains, .in, .beginsWith, .endsWith, .like, .matches: return "\(comparison.predicateOperatorType.rawValue)(\(sides.joined(separator: ", ")))"
        default: return "?"
        }
    default: return "true"
    }
}
private func query(_ e: NSExpression) -> String {
    switch e.expressionType {
    case .constantValue: return e.constantValue.map { "<\($0)>" } ?? "null"
    case .keyPath: return e.keyPath
    case .variable: return ":" + e.variable
    case .function: return e.function + "(" + (e.arguments ?? []).map(query).joined(separator: ", ") + ")"
    case .aggregate: return "[" + (e.collection as! [NSExpression]).map(query).joined(separator: ", ") + "]"
    default: return "?"
    }
}

@Test func aProgramThatReadsPredicates() {
    let p = NSPredicate(format: "(name == 'Ann' OR NOT age < 3 + $n) AND a.b IN {1, 2.5, nil} AND x CONTAINS %@ AND TRUEPREDICATE", "y")
    #expect(query(p) == "((name = <Ann> or not age < add:to:(<3>, :n)) and 10(a.b, [<1>, <2.5>, null]) and 99(x, <y>) and true)")
}

private enum Shared {
    nonisolated(unsafe) static let adults = NSPredicate(format: "age >= 21")
    nonisolated(unsafe) static let age = NSExpression(forKeyPath: "age")
    nonisolated(unsafe) static let built = NSCompoundPredicate(andPredicateWithSubpredicates: [adults, compare(age, .lessThan, constant(100))])
}

@Test func predicatesThatThreadsShare() async {
    await withTaskGroup(of: Bool.self) { group in
        for i in 0..<100 { group.addTask { Shared.built.evaluate(with: ["age": i]) == (i >= 21) && Shared.adults.evaluate(with: ["age": i]) == (i >= 21) && Shared.age.expressionValue(with: ["age": i], context: nil) as? Int == i } }
        for await right in group { #expect(right) }
    }
}

@Test func moreErrorsEndTheProcess() async {
    await #expect(processExitsWith: .failure) { _ = NSExpression(format: "a +") }
    await #expect(processExitsWith: .failure) { _ = NSExpression(format: "a == 1") }
    await #expect(processExitsWith: .failure) { _ = NSExpression(forKeyPath: "a").constantValue }
    await #expect(processExitsWith: .failure) { _ = NSExpression(forVariable: "a").expressionValue(with: nil, context: nil) }
    await #expect(processExitsWith: .failure) { _ = NSCompoundPredicate(type: .not, subpredicates: []) }
    await #expect(processExitsWith: .failure) { _ = NSComparisonPredicate(leftExpression: NSExpression(forKeyPath: "a"), rightExpression: NSExpression(forConstantValue: 1), modifier: .direct, type: .beginsWith).evaluate(with: ["a": 1]) }
}

@Test func aBetweenHasNoOptions() {
    let between = NSComparisonPredicate(leftExpression: NSExpression(forKeyPath: "a"), rightExpression: NSExpression(forConstantValue: [1, 2]), modifier: .direct, type: .between, options: .caseInsensitive)
    #expect(between.options == [])
    #expect(between.evaluate(with: ["a": 2]))
}
