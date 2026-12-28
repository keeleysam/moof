import Foundation

/*
Objects numbers the objects of one evaluation that the library can't read: a URL, a UUID, and anything of a class or a struct of the program's own. The library gets a number for each, which is the same for two that are equal, and so it has NSPredicate's answers without asking anything of the program.

An evaluation has one of these for its object and its variables together, and no other evaluation uses it. The constants of the predicate have one of their own, which is made once and only read after that: see ObjectConstants.

One that has a hash is found by it. Any other can only be compared with each that it could be equal to, so that is done where the predicate asks for it and not otherwise. Most predicates compare what is in the object with a constant, and not the items of a large list with each other. So the variables come first, with a number of their own each, and an object of the evaluated object is compared with them alone. If it is equal to two of them, those are equal to each other too: haveToBeCompared says so, and all is numbered again with the variables compared.
*/
final class Objects {
    /// Whose values are written.
    enum Values { case constants, variables, object }

    private let reads: Reads
    /// Whether the objects are given back, which only the value of an expression does.
    private let givesBack: Bool
    // whether the variables, or the constants if this is for them, are compared with each other
    private let comparesAll: Bool
    /// The constants of the predicate, which have their numbers already.
    let constants: Objects?

    /// Whose values come now. This is for the constants alone or for the others.
    var values: Values
    /// Whether the next one is in what the items of a set have under a key, where equal ones count once. So it is compared with all of those, whatever the predicate asks.
    var isGathering = false
    /// Whether the next one has only its keys read here, so nothing asks what it is equal to. Looking for that takes a comparison with every other one if the class has no hash.
    var isOnlyRead = false
    private(set) var haveToBeCompared = false
    /// Whether the constants aren't equal to each other as they were when they were numbered, or haven't been compared with each other and two of them are equal.
    private(set) var constantsHaveToBeCompared = false
    /// Whether what was written can be something else the next time, other than which objects are equal to it: a list that things can be added to, or the text of an object of the program's own.
    var canChange = false

    /// The names of the types that a predicate can read keys of.
    var typesWithKeys: Set<String> = []

    /// The type of the last one. Whether a value is an object depends on its type alone.
    var lastType: Any.Type?

    // Every object that was written, where they are given back. Two that are equal are still two here.
    private var given: [Any] = []

    private var count: Int
    private var byValue: [AnyHashable: Int] = [:]
    // with the object, so that no other one gets its address in the meantime
    private var byIdentity: [ObjectIdentifier: (number: Int, object: AnyObject, values: Values, isGathered: Bool)] = [:]

    // The objects of a type and its subclasses, any two of which can be equal.
    private final class Family {
        let withHash: AnyEquals, withoutHash: AnyEquals

        init(_ type: any Equatable.Type) {
            func make<T: Equatable>(_: T.Type) -> AnyEquals { Equals<T>() }
            (withHash, withoutHash) = (make(type), make(type))
        }
    }

    private var families: [ObjectIdentifier: Family] = [:]
    // the class at the top of the family of each class
    private var tops: [ObjectIdentifier: AnyClass] = [:]
    // how many of the constants that are in a family have each number
    private var members: [Int: Int] = [:]

    // What is the same for every object of a type that has nothing of its own here, so that a long list of them costs few casts.
    private struct Other {
        let name: String
        let isDescribed: Bool
        // whether valueToCompare gives it back
        let isComparedAsItIs: Bool
    }

    private var others: [ObjectIdentifier: Other] = [:]

    init(_ reads: Reads, givesBack: Bool, comparesAll: Bool = false, values: Values = .variables, constants: Objects? = nil) {
        (self.reads, self.givesBack, self.values, self.constants) = (reads, givesBack, values, constants)
        self.comparesAll = comparesAll || !reads.compares.isDisjoint(with: values == .constants ? .constants : [.variables, .object])
        count = constants?.count ?? 0
    }

    /// An object that was given to the library with this place.
    func object(at place: Int) -> Any {
        let before = constants?.given.count ?? 0
        return place < before ? constants!.given[place] : given[place - before]
    }

    /// What the library is told of an object.
    struct Known {
        let number: Int
        let place: Int?
        let type: String
        var order: String?
        var values: [String: Any?] = [:]
    }

    func known(_ value: Any) -> Known {
        if givesBack { given.append((value as? URLOfURL)?.url as Any? ?? value) }
        let place = givesBack ? (constants?.given.count ?? 0) + given.count - 1 : nil
        let type = ObjectIdentifier(Swift.type(of: value))
        if let other = others[type] { return known(value, other, place) }
        // Swift's types and Foundation's classes are the same to a Mac
        if value is UUID || value is NSUUID, let id = value as? UUID ?? (value as? NSUUID).flatMap({ UUID(uuidString: $0.uuidString) }) {
            let number = number(ofFixed: id)
            if !reads.isOrdered && reads.names.isDisjoint(with: ["UUIDString", "description"]) { return Known(number: number, place: place, type: "UUID") }
            // the order of its bytes, which is that of its text
            let text = id.uuidString
            return Known(number: number, place: place, type: "UUID", order: text, values: ["UUIDString": text, "description": text].filter { reads.names.contains($0.key) })
        }
        if let part = value as? URLOfURL { return Known(number: number(ofFixed: part.url), place: place, type: "URL", values: values(of: part.url, level: part.level)) }
        if let url = Self.url(value) { return Known(number: number(ofFixed: url), place: place, type: "URL", values: values(of: url, level: 0)) }
        // the others that have an order: by each index, and by the start and then the duration
        if let path = value as? IndexPath { return Known(number: number(ofFixed: path as AnyHashable), place: place, type: "IndexPath", order: path.map { Self.digits(UInt64(truncatingIfNeeded: $0)) }.joined()) }
        if let interval = value as? DateInterval { return Known(number: number(ofFixed: interval as AnyHashable), place: place, type: "DateInterval", order: Self.digits(interval.start.timeIntervalSinceReferenceDate) + Self.digits(interval.duration)) }
        // what Foundation says of its own objects isn't the same everywhere
        let isOfFoundation = isOfFoundation(value)
        let isDescribed = reads.names.contains("description") && !isOfFoundation
        let other = Other(name: "\(Swift.type(of: value))", isDescribed: isDescribed, isComparedAsItIs: !isOfFoundation && Swift.type(of: valueToCompare(value)) == Swift.type(of: value))
        others[type] = other
        return known(value, other, place)
    }

    private func known(_ value: Any, _ other: Other, _ place: Int?) -> Known {
        canChange = canChange || other.isDescribed
        return Known(number: number(of: value, other), place: place, type: other.name, values: other.isDescribed ? ["description": describing(value)] : [:])
    }

    // Digits in the order of the numbers.
    private static func digits(_ number: UInt64) -> String {
        let digits = String(number, radix: 16)
        return String(repeating: "0", count: 16 - digits.count) + digits
    }

    private static func digits(_ number: Double) -> String {
        let bits = number.bitPattern
        return digits(number.sign == .minus ? ~bits : bits | 1 << 63)
    }

    // A cast to NSURL loses what a URL is relative to on Linux.
    private static func url(_ value: Any) -> NSURL? {
        guard type(of: value) == URL.self, let url = value as? URL else { return value as? NSURL }
        return NSURL(string: url.relativeString, relativeTo: url.baseURL) ?? url as AnyObject as? NSURL
    }

    // A URL that is the value of a key of another one, and how many there are around it.
    private struct URLOfURL {
        let url: NSURL
        let level: Int
    }

    // The values that KVC has for the keys of a URL. The URL of a URL has another one again, and there would be no end to them, so this has as many as anybody reads.
    private func values(of url: NSURL, level: Int) -> [String: Any?] {
        func given(_ value: Any?) -> Any? { value }
        func inner(_ value: URL?) -> Any? { value.flatMap(Self.url).map { URLOfURL(url: $0, level: level + 1) } }
        var values: [String: Any?] = [:]
        for key in reads.names {
            switch key {
            case "absoluteString": values[key] = given(url.absoluteString)
            case "relativeString": values[key] = given(url.relativeString)
            case "relativePath": values[key] = given(url.relativePath)
            case "scheme": values[key] = given(url.scheme)
            case "host": values[key] = given(url.host)
            case "port": values[key] = given(url.port)
            case "user": values[key] = given(url.user)
            case "password": values[key] = given(url.password)
            case "path": values[key] = given(url.path)
            case "fragment": values[key] = given(url.fragment)
            case "query": values[key] = given(url.query)
            case "lastPathComponent": values[key] = given(url.lastPathComponent)
            case "pathExtension": values[key] = given(url.pathExtension)
            case "pathComponents": values[key] = given(url.pathComponents)
            case "fileURL", "isFileURL": values[key] = url.isFileURL
            case "hasDirectoryPath": values[key] = url.hasDirectoryPath
            case "description": values[key] = url.description
            case "baseURL" where level < 3: values[key] = inner(url.baseURL)
            case "absoluteURL" where level < 3: values[key] = inner(url.absoluteURL)
            default: break
            }
        }
        return values
    }

    // MARK: Numbers

    // Whether something asks which other objects one of these values is equal to, except for the constants.
    private var isCompared: Bool { isGathering || !reads.compares.isDisjoint(with: values == .object ? [.object, .both] : [.variables, .both]) }

    // The number of a value that stays what it is, and that is equal to what has the same hash and nothing else.
    private func number(ofFixed value: AnyHashable) -> Int {
        if values == .constants { return !isGathering && reads.compares.isDisjoint(with: [.constants, .withConstants]) ? new() : numberByHash(value) }
        if reads.compares.contains(.withConstants), let number = constants?.byValue[value] { return number }
        return isCompared ? numberByHash(value) : new()
    }

    private func number(of value: Any, _ other: Other) -> Int {
        // a class is an object, and the same one everywhere
        if let type = value as? AnyClass { return number(ofFixed: ObjectIdentifier(type)) }
        if isOnlyRead && values != .constants { return new() }
        let object = type(of: value) is AnyClass ? value as AnyObject : nil
        var known = object.flatMap { byIdentity[ObjectIdentifier($0)] }
        // where the variables are only written, this is the first time that anything asks about it
        if known?.values != values, reads.compares.isDisjoint(with: [.variables, .both]) { known = nil }
        if isGathering && known?.isGathered == false { known = nil }
        // one that is a variable too can be equal to another variable, which nothing has asked yet
        if let known, known.values == values || comparesAll { return known.number }
        let number = values == .constants ? number(ofConstant: value, object, other) : numberByConstants(value, object, other) ?? (isCompared ? numberByValue(compared(value, other), known?.number) : nil) ?? known?.number ?? new()
        if let object { byIdentity[ObjectIdentifier(object)] = (number, object, values, isGathering) }
        return number
    }

    private func compared(_ value: Any, _ other: Other) -> Any { other.isComparedAsItIs ? value : valueToCompare(value) }

    private func new() -> Int {
        count += 1
        return count
    }

    private func numberByHash(_ value: AnyHashable) -> Int {
        if let number = byValue[value] { return number }
        byValue[value] = new()
        return count
    }

    // What a value is compared as.
    private struct Kind {
        let type: any Equatable.Type
        // of the type, or of the class at the top of those that it can be equal to one of
        let family: ObjectIdentifier
        let isStruct: Bool
    }

    // It is nil for one that says nothing of what it is equal to.
    private func kind(of value: Any) -> Kind? {
        guard let type = type(of: value) as? AnyClass else {
            guard let equatable = value as? any Equatable else { return nil }
            return Kind(type: Swift.type(of: equatable), family: ObjectIdentifier(Swift.type(of: value)), isStruct: true)
        }
        if value is NSObject { return Kind(type: NSObject.self, family: ObjectIdentifier(top(of: type) { $0 == NSObject.self }), isStruct: false) }
        guard value is any Equatable, let top = top(of: type, until: { !($0 is any Equatable.Type) }) as? any Equatable.Type else { return nil }
        return Kind(type: top, family: ObjectIdentifier(top), isStruct: false)
    }

    // It is nil for one that has none. A class can have an isEqual: without one.
    private func hash(of value: Any, _ kind: Kind) -> AnyHashable? {
        guard !kind.isStruct, let object = value as? NSObject else { return value as? AnyHashable }
        return object.hash == Self.plainHash(object) ? nil : AnyHashable(object)
    }

    private func family(_ kind: Kind) -> Family {
        if let family = families[kind.family] { return family }
        let family = Family(kind.type)
        families[kind.family] = family
        return family
    }

    // sameObject is the number that the object has as a variable.
    private func numberByValue(_ value: Any, _ sameObject: Int?) -> Int? {
        guard let kind = kind(of: value) else { return nil }
        let known = hash(of: value, kind)
        // two structs of different types are never equal
        if kind.isStruct, let known { return numberByHash(known) }
        if let known, let number = byValue[known] { return number }
        let family = family(kind)
        var number = sameObject
        func compare(with others: AnyEquals) {
            others.each(equalTo: value) { other in
                if number != nil, number != other { haveToBeCompared = true }
                number = number ?? other
                // no two of them are equal
                return !comparesAll && !haveToBeCompared
            }
        }
        if known == nil { compare(with: family.withHash) }
        if number == nil || !comparesAll, values == .object || comparesAll || isGathering || known != nil { compare(with: family.withoutHash) }
        let found = number ?? new()
        if let known { byValue[known] = found }
        // The items of the object are only kept for each other. A variable with a hash is kept even if it has the number of one without, since the next one without is only compared with those that have one.
        if number == nil && (values != .object || isGathering || reads.compares.contains(.object)) || known != nil && values != .object && !comparesAll { (known == nil ? family.withoutHash : family.withHash).append(value, found) }
        return found
    }

    // MARK: Constants

    /*
    The number of a constant that isn't a fixed one, whose fields a program can change at any time. So a hash can say no more than which of them were equal when they were numbered, and what is equal to one of them is asked again for every evaluation: that is what the families are for here.
    */
    private func number(ofConstant value: Any, _ object: AnyObject?, _ other: Other) -> Int {
        if !isGathering && reads.compares.isDisjoint(with: [.constants, .withConstants]) { return new() }
        let compared = compared(value, other)
        // a copy of an object doesn't change with it, and neither does what an error says of itself
        if compared is Failed || object.map({ !(type(of: compared) is AnyClass && compared as AnyObject === $0) }) ?? false { canChange = true }
        guard let kind = kind(of: compared) else { return new() }
        // whether two of the constants are equal can change as well
        if isGathering || reads.compares.contains(.constants) { canChange = true }
        let family = family(kind), known = hash(of: compared, kind)
        var number = known.flatMap { byValue[$0] }
        if number == nil, comparesAll {
            for others in known == nil ? [family.withHash, family.withoutHash] : [family.withoutHash] where number == nil {
                others.each(equalTo: compared) {
                    number = $0
                    return false
                }
            }
        }
        let found = number ?? new()
        if let known { byValue[known] = found }
        (known == nil ? family.withoutHash : family.withHash).append(compared, found)
        members[found, default: 0] += 1
        return found
    }

    // The number of the constant that a value is equal to. All of those that have the number have to be equal to it, and none that has another one.
    private func numberByConstants(_ value: Any, _ object: AnyObject?, _ other: Other) -> Int? {
        guard let constants, reads.compares.contains(.withConstants) else { return nil }
        var number = object.flatMap { constants.byIdentity[ObjectIdentifier($0)]?.number }
        var equal = 0
        if !constants.families.isEmpty {
            let compared = compared(value, other)
            if let kind = kind(of: compared), let family = constants.families[kind.family] {
                for others in [family.withHash, family.withoutHash] {
                    others.each(equalTo: compared) { other in
                        if number != nil, number != other { constantsHaveToBeCompared = true }
                        number = number ?? other
                        equal += 1
                        return !constantsHaveToBeCompared
                    }
                }
            }
        }
        if let number, equal != constants.members[number] ?? 0 { constantsHaveToBeCompared = true }
        return number
    }

    // The class at the top of those that this one inherits from, before one that isn't in the family.
    private func top(of type: AnyClass, until isOutside: (AnyClass) -> Bool) -> AnyClass {
        if let top = tops[ObjectIdentifier(type)] { return top }
        var top: AnyClass = type
        while let next = _getSuperclass(top), !isOutside(next) { top = next }
        tops[ObjectIdentifier(type)] = top
        return top
    }

    private static func plainHash(_ object: NSObject) -> Int {
        #if canImport(Darwin)
        Int(bitPattern: Unmanaged.passUnretained(object).toOpaque())
        #else
        ObjectIdentifier(object).hashValue
        #endif
    }
}

/*
ObjectConstants is the constants of a predicate or an expression that have an object in them which the library can't read. The library has them as variables, by names that no other variable of the predicate has.

They are written once and the library keeps them, as long as this is there, so that an evaluation costs what its own object and variables do and a list of thousands of constants nothing more. What is equal to one of them is asked again every time, because a program can change its objects. If two of the constants turn out to be equal that weren't, they are written again.

Some can only be written for each evaluation, as a list that things can be added to.
*/
final class ObjectConstants: @unchecked Sendable {
    /// What was written, with the number that the library keeps it by. Nothing changes it, so any number of evaluations can have it at once.
    final class Written: Sendable {
        nonisolated(unsafe) let objects: Objects
        let number: Int

        fileprivate init(_ objects: Objects, _ request: Request) throws {
            self.objects = objects
            number = try Library.keep(request)
        }

        deinit { Library.forget(number) }
    }

    let values: [String: Any]
    let readings: Readings
    /// What is read where the constants are written with the other variables.
    let readingsAsVariables: Readings
    private let lock = NSLock()
    private var written: Written?
    private var isWrittenEachTime = false
    /// How many times they were written to be kept.
    private(set) var timesWritten = 0

    /// It is nil if there are none. tree is what has the variables in the place of the constants.
    init?(_ values: [String: Any], in tree: Tree) {
        if values.isEmpty { return nil }
        (self.values, readings, readingsAsVariables) = (values, Readings(tree, constants: Set(values.keys)), Readings(tree))
    }

    /// The constants as the library keeps them, or nil if they have to be written for each evaluation. It takes those that aren't up to date, to be written again.
    func written(_ taking: Request.Taking, insteadOf old: Written? = nil) throws -> Written? {
        let (kept, isWrittenEachTime) = lock.withLock { (written, self.isWrittenEachTime) }
        if isWrittenEachTime { return nil }
        if let kept, kept !== old { return kept }
        // not under the lock, since this asks the program's objects, and they can evaluate as well
        let objects = Objects(readings.reads, givesBack: taking == .objectsToGiveBack, comparesAll: old != nil, values: .constants)
        var new: Written?
        do {
            let request = try Request(values, objects, readings, taking)
            if !objects.canChange { new = try Written(objects, request) }
        } catch is ValueError where readings.hasEverything {} // an evaluation can still do without the keys that this is about
        lock.withLock {
            (written, self.isWrittenEachTime) = (new, new == nil)
            timesWritten += 1
        }
        return new
    }
}

// Values that others are compared with, one after the other. They are of one type, so that a long list of them costs no casts.
private class AnyEquals {
    func append(_ value: Any, _ number: Int) {}
    /// Calls take with the number of each one that is equal, until it gives false.
    func each(equalTo value: Any, _ take: (Int) -> Bool) {}
}

private final class Equals<T: Equatable>: AnyEquals {
    private var others: [(value: T, number: Int)] = []

    override func append(_ value: Any, _ number: Int) { others.append((value as! T, number)) }

    override func each(equalTo value: Any, _ take: (Int) -> Bool) {
        if others.isEmpty { return }
        let value = value as! T
        for other in others where other.value == value && !take(other.number) { return }
    }
}

// A Measurement as NSMeasurement compares it: 1 km isn't 1000 m.
private struct Measured: Hashable {
    let value: Double
    let unit: Unit

    static func == (a: Measured, b: Measured) -> Bool { a.value == b.value && a.unit.isEqual(b.unit) }
    func hash(into hasher: inout Hasher) { hasher.combine(value) }
}

// An error as NSError compares it. On Linux the hash of an NSError itself ends the process.
private struct Failed: Hashable {
    let domain: String
    let code: Int
    let info: NSDictionary

    static func == (a: Failed, b: Failed) -> Bool { a.domain == b.domain && a.code == b.code && a.info.isEqual(b.info) }

    func hash(into hasher: inout Hasher) {
        hasher.combine(domain)
        hasher.combine(code)
    }
}

/*
What a value is compared as. A value of Foundation's own, such as an IndexSet, is the same as the object that it is in Objective-C, and those aren't equal in Swift. So this gives one of them for both.

An error is an NSError in Objective-C, which is equal to one with the same domain, code and user info. The domain is the type, and the code is the case of an enum without what comes with it.
*/
func valueToCompare(_ value: Any) -> Any {
    let isObject = type(of: value) is AnyClass
    if !isObject || value is NSObject {
        if let error = value as? NSError { return Failed(domain: error.domain, code: error.code, info: NSDictionary(dictionary: error.userInfo)) }
        if let error = value as? any CustomNSError { return Failed(domain: type(of: error).errorDomain, code: error.errorCode, info: NSDictionary(dictionary: error.errorUserInfo)) }
        if let error = value as? any Error { return Failed(domain: error._domain, code: error._code, info: [:]) }
    }
    if value is NSURL { return value }
    if let measurement = value as? NSMeasurement { return Measured(value: measurement.doubleValue, unit: measurement.unit) }
    #if canImport(Darwin)
    let object = value as AnyObject
    return isObject || "\(type(of: object))" == "__SwiftValue" ? value : object
    #else
    switch value {
    case let v as NSRange where !isObject: return NSValue(range: v)
    case let v as NSPoint where !isObject: return NSValue(point: v)
    case let v as NSSize where !isObject: return NSValue(size: v)
    case let v as NSRect where !isObject: return NSValue(rect: v)
    case let v as NSTimeZone where isObject: return TimeZone(identifier: v.name) ?? value
    case let v as NSNotification where isObject: return Notification(name: v.name, object: v.object, userInfo: v.userInfo)
    case let v as any _StructBridgeable where isObject: return v._bridgeToAny()
    default: return value
    }
    #endif
}

/// Whether a value is of one of Foundation's own types.
func isOfFoundation(_ value: Any) -> Bool { ["Foundation", "FoundationEssentials", "FoundationInternationalization", "FoundationNetworking", "FoundationXML", "__C"].contains(_typeName(type(of: value)).prefix { $0 != "." }) }

/// The text of an object as a Mac has it: its description, and for a value that is no object in Swift what a debugger shows.
func describing(_ value: Any) -> String { (value as? NSObject)?.description ?? (isOfFoundation(value) ? "\(value)" : String(reflecting: value)) }
