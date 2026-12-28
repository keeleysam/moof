import Foundation

/// An object of a type of your own that a predicate can read: it gives the values of its keys.
///
/// A key it doesn't give reads as nil, as a missing key of a dictionary does. Apple's NSPredicate raises for a key that an object doesn't have.
///
/// This is for this library alone. Apple's NSPredicate on a Mac reads the `@objc` properties of an `NSObject` and never asks for `predicateValues`, so a class for both needs those too.
///
/// ```swift
/// struct Person: PredicateObject {
///     var name: String
///     var age: Int
///     var predicateValues: [String: Any?] { ["name": name, "age": age] }
/// }
/// ```
public protocol PredicateObject {
    /// The values of the keys that a predicate can read. It is asked for in each evaluation that reads a key of the object, and what the predicate doesn't read can be anything, or lead back to the object.
    var predicateValues: [String: Any?] { get }
}

extension CompiledPredicate {
    /// A value that a predicate can't take: one of a type that has no counterpart in a predicate, or a number or date out of range.
    public struct ValueError: Swift.Error, Equatable, Sendable, CustomStringConvertible, LocalizedError {
        public let message: String

        public var description: String { message }
        public var errorDescription: String? { message }

        // of names what the value is of the caller's, such as "object 3".
        func of(_ name: String) -> ValueError { ValueError(message: "\(name): \(message)") }
    }
}

typealias ValueError = CompiledPredicate.ValueError

// An Optional inside an Any, whatever it wraps.
protocol AnyOptional {
    var wrapped: Any? { get }
}

extension Optional: AnyOptional {
    var wrapped: Any? { map { $0 } }
}

private func unwrapped(_ value: Any?) -> Any? {
    var value = value
    // the most common ones, which cost no cast
    if let value, case let type = type(of: value), type == String.self || type == Int.self || type == Double.self { return value }
    while let inner = value, let optional = inner as? any AnyOptional { value = optional.wrapped }
    return value
}

private protocol AnySet {
    var items: [Any] { get }
}

extension Set: AnySet {
    fileprivate var items: [Any] { map { $0 } }
}

// The collections that are Foundation's own classes to a Mac.
private protocol AnyFoundationCollection {}

extension Array: AnyFoundationCollection {}
extension Dictionary: AnyFoundationCollection {}
extension Set: AnyFoundationCollection {}

// Foundation's types that are strings in Objective-C, and so to NSPredicate. A type of a program's own with a string in it isn't one of these, and neither is an enum.
private let stringTypes: Set<ObjectIdentifier> = Set(
    [
        Notification.Name.self, URLResourceKey.self, URLFileResourceType.self, RunLoop.Mode.self, NSExceptionName.self, NSCalendar.Identifier.self, StringTransform.self, Stream.PropertyKey.self, StreamSocketSecurityLevel.self,
        StreamSOCKSProxyConfiguration.self, StreamSOCKSProxyVersion.self, StreamNetworkServiceTypeValue.self, Progress.FileOperationKind.self, ProgressKind.self, ProgressUserInfoKey.self, NSAttributedString.Key.self, NSLocale.Key.self, NSTextCheckingKey.self,
        FileAttributeType.self, FileAttributeKey.self, FileProtectionType.self,
    ].map { (type: Any.Type) in ObjectIdentifier(type) })

private func string(of value: Any) -> String? {
    if let part = value as? Substring { return String(part) }
    guard let value = value as? any RawRepresentable, let string = value.rawValue as? String else { return nil }
    // one is in FoundationNetworking on Linux and Windows, which this library doesn't need otherwise
    return stringTypes.contains(ObjectIdentifier(type(of: value))) || ["FoundationNetworking.HTTPCookiePropertyKey", "__C.NSHTTPCookiePropertyKey"].contains(_typeName(type(of: value))) ? string : nil
}

/// The text of a request, with values as spec/foundation/wire.md writes them.
struct Request {
    private(set) var bytes: [UInt8] = []

    /*
    What happens to an object that the library can't read. It is a ``ValueError`` for a `CompiledPredicate`, and for Apple's classes on Linux and Windows the library gets it to compare. The value of an expression can have it in it, so there it is given back too.

    Those classes also take fewer types for a value. A `CompiledPredicate` reads any collection as a list, any number as a number and a `Character` as a string, and to a Mac an `ArraySlice`, an `Int128` and a `Character` are objects.
    */
    enum Taking { case nothing, objects, objectsToGiveBack }

    private var taking = Taking.nothing
    /// Those objects, once there is one.
    private(set) var objects: Objects?

    // What the objects are made with, once there is one. Without it there can't be any.
    private struct Source {
        let readings: Readings
        let constants: Objects?
        let comparesAll: Bool
        var values = Objects.Values.variables
    }

    private var source: Source?
    // how many bytes there can be, for one that is only for what is short
    private var limit = Int.max
    /// Why the objects that may be asked for any of their keys are there without them.
    private(set) var refused: ValueError?
    // whether an NSNull that isn't in a set can be another answer than nil
    private var tellsNull = false
    // the keys that were left out for an NSNull, each with the type of its object
    private var leftOut: Set<[String]> = []
    /// A key that is a null here and an NSNull in an object, and that the value of an expression can be.
    private(set) var nullOfValue: (key: String, type: String)?
    // whether an error in the members of the value itself says which of them it is in
    private var namesKeys = false
    /// What the objects gave as their keys, in the order that they were asked, for the value of an expression. A program can give something else the next time.
    private(set) var read: [[String: Any?]] = []
    // the type of the last one that gave its keys, for an error
    private var lastWithKeys: Any.Type?
    /// Whether an NSOrderedSet can be anywhere, for a constant that is also kept as it was given.
    var takesOrderedSets = false
    // how many lists the next value is in, and whether it is in a dictionary that is read as a whole, for the NSOrderedSets that Reading refuses
    private var lists = 0, isInWhole = false
    /*
    Where the next value is. Two items of a set can't be written alike, or the library has one of them, so an item that isn't written in full has something of its own in it. And what the items have under a key is a set too, where equal ones count once.

    A list in one of these places has its items in the same place.
    */
    private enum Place { case free, item, keyOfItem }

    private var place = Place.free
    // whether there is a list between the value and the set, since the keys of a list keep what is nil
    private var isListed = false
    // whether this is in such a value that is written in full
    private var isGathering = false
    // the last number that stands for an item which nothing reads. No program has these.
    private var placeholder = Int64.min / 2
    /// The constants that this has the number of. They have to be there until the library has answered.
    private(set) var constants: ObjectConstants.Written?

    // The library reads this many levels of JSON, of which a dictionary takes two, and what is around a value takes one or more. So nothing it reads is refused here, and the encoding of a value that holds itself ends within the 512 KB of stack that Swift's concurrent code has on Apple's platforms.
    private static let maximumDepth = 128

    init(_ start: StaticString, taking: Taking = .nothing) {
        self.taking = taking
        append(start)
    }

    /// What to say of an error of the library: why a value that it can't read is there without its keys, if that is what it is about.
    func reason(for error: CompiledPredicate.Error) -> any Swift.Error {
        if error.code != .valueNotReadable { return error }
        if let refused { return refused }
        if let key = leftOut.first(where: { error.message.contains("\"\($0[0])\"") && error.message.contains("of type \($0[1]) ") }) { return Self.nullOfKey(key[0], key[1]) }
        guard [objects, constants?.objects].contains(where: { $0?.typesWithKeys.contains { error.message.contains("a value of type \($0) ") } == true }) else { return error }
        return ValueError(message: "\(error); use one of its keys instead")
    }

    static func nullOfKey(_ key: String, _ type: String) -> ValueError {
        ValueError(message: "the key \"\(key)\" of an object of type \(type) is an NSNull, which this library can't tell from nil in an object. Give nil for it, or a dictionary instead of the object")
    }

    /// Why the library can't take a value, even where it takes one that it can't read as an object. It is nil for one that it can.
    static func problem(_ value: Any?) -> String? {
        var request = Request("", taking: .objects)
        request.takesOrderedSets = true
        request.source = Source(readings: Readings(Tree(.constant, [.boolean(true)])), constants: nil, comparesAll: false)
        do { try request.append(value: value) } catch { return "\(error)" }
        return nil
    }

    /// The constants of a predicate, for the library to keep.
    init(_ constants: [String: Any], _ objects: Objects, _ readings: Readings, _ taking: Taking) throws {
        (self.taking, self.objects, tellsNull) = (taking, objects, readings.tellsNull)
        append("{\"variables\":")
        try append(members: constants, depth: 0, readings.variables, .keys, .variable)
        append("}")
    }

    init(format: String, arguments: [Any?], release: String?) throws {
        append("{\"format\":")
        append(string: format)
        try append(arguments: arguments)
        append(release: release)
        append("}")
    }

    mutating func append(_ text: StaticString) { bytes.append(contentsOf: UnsafeBufferPointer(start: text.utf8Start, count: text.utf8CodeUnitCount)) }
    mutating func append(_ text: [UInt8]) { bytes.append(contentsOf: text) }
    mutating func append(_ text: String) { bytes.append(contentsOf: text.utf8) }

    mutating func append(string: String) {
        bytes.append(UInt8(ascii: "\""))
        for byte in string.utf8 {
            switch byte {
            case UInt8(ascii: "\""), UInt8(ascii: "\\"):
                bytes.append(UInt8(ascii: "\\"))
                bytes.append(byte)
            case 8: append("\\b")
            case 9: append("\\t")
            case 10: append("\\n")
            case 12: append("\\f")
            case 13: append("\\r")
            case 0..<0x20:
                append("\\u00")
                bytes.append(byte < 0x10 ? UInt8(ascii: "0") : UInt8(ascii: "1"))
                bytes.append("0123456789abcdef".utf8CString.withUnsafeBufferPointer { UInt8($0[Int(byte & 15)]) })
            default:
                bytes.append(byte)
            }
        }
        bytes.append(UInt8(ascii: "\""))
    }

    /// Writes the arguments of a format. The library takes a string for `%K`, so each one is a value.
    mutating func append(arguments: [Any?]) throws {
        append(",\"arguments\":[")
        for (i, argument) in arguments.enumerated() {
            append(i == 0 ? "{\"value\":" : ",{\"value\":")
            do { try append(value: argument) } catch let e as ValueError { throw e.of("argument \(i + 1)") }
            append("}")
        }
        append("]")
    }

    /*
    Writes the object and the variables of an evaluation in full, if they are short and have nothing in them that the library can't read.

    It costs more to find out what a predicate reads than to write a few values that it doesn't. So that is for one that is asked again, and for more than this takes.
    */
    mutating func append(short object: Any?, variables: [String: Any?], upTo count: Int = 500) -> Bool {
        var short = Request("", taking: taking)
        short.limit = count
        do {
            short.append(",\"object\":")
            try short.append(value: object)
            if !variables.isEmpty {
                short.append(",\"variables\":")
                try short.append(members: variables, depth: 0, .whole, .value)
            }
        } catch { return false }
        append(short.bytes)
        return true
    }

    /*
    Writes the object and the variables of an evaluation, as members that follow others, and of each only what the predicate reads.

    The objects in the variables are numbered first, since an object under a key mostly has to be compared with them alone. Objects says when it has to be done again.
    */
    mutating func append(object: Any?, variables: [String: Any?], readings: Readings) throws {
        if let problem = readings.problem { throw problem }
        try append(object: object, variables: variables, constants: nil, readings: readings)
    }

    private mutating func append(object: Any?, variables: [String: Any?], constants: Objects?, readings: Readings) throws {
        let start = bytes.count
        do { return try append(object, variables, constants, readings) } catch let e as ValueError where taking != .nothing && refused == nil && readings.hasEverything {
            // Which key is read depends on a value, and it may be none. So the objects are there without their keys, and this is the error if one is read.
            bytes.removeSubrange(start...)
            refused = e
        }
        try append(object, variables, constants, readings)
    }

    private mutating func append(_ object: Any?, _ variables: [String: Any?], _ constants: Objects?, _ readings: Readings) throws {
        let start = bytes.count
        tellsNull = readings.tellsNull
        for comparesAll in [false, true] {
            source = taking == .nothing ? nil : Source(readings: readings, constants: constants, comparesAll: comparesAll)
            (objects, read) = (nil, [])
            var written: [UInt8] = []
            if !variables.isEmpty {
                try append(variables: variables, readings: readings)
                written = Array(bytes[start...])
                bytes.removeSubrange(start...)
            }
            objects?.values = .object
            source?.values = .object
            append(",\"object\":")
            try append(object: object, readings: readings)
            append(written)
            if objects?.haveToBeCompared != true { return }
            bytes.removeSubrange(start...)
        }
    }

    /// Writes those of a predicate with constants that the library keeps.
    mutating func append(object: Any?, variables: [String: Any?], constants: ObjectConstants) throws {
        if let problem = constants.readings.problem { throw problem }
        let start = bytes.count
        self.constants = try constants.written(taking)
        for isAgain in [false, true] {
            guard let written = self.constants else { return try append(object: object, variables: variables.merging(constants.values) { $1 }, readings: constants.readingsAsVariables) }
            // a variable of the caller that has the name of a constant is not that constant
            try append(object: object, variables: variables.filter { constants.values[$0.key] == nil }, constants: written.objects, readings: constants.readings)
            if isAgain || objects?.constantsHaveToBeCompared != true {
                append(",\"kept\":\(written.number)")
                return
            }
            bytes.removeSubrange(start...)
            self.constants = try constants.written(taking, insteadOf: written)
        }
    }

    /// Writes the variables that are read, and nothing in the place of the others.
    mutating func append(variables: [String: Any?], readings: Readings) throws {
        if variables.isEmpty { return }
        append(",\"variables\":")
        try append(members: variables, depth: 0, readings.variables, .keys, .variable)
        appendUnread(variables, readings)
    }

    /// Writes the variables that a predicate is given for good, whole, since they are a part of it then. It has none for one that it doesn't read.
    mutating func append(filling variables: [String: Any?], readings: Readings) throws {
        append(",\"variables\":")
        try append(members: variables.filter { readings.variables[$0.key] != nil }, depth: 0, .whole, .value, .variable)
        appendUnread(variables, readings)
    }

    // One that isn't in the parts of a predicate still has to be there if its format has it, as the last one of CAST(1, 'NSNumber', $a).
    private mutating func appendUnread(_ variables: [String: Any?], _ readings: Readings) {
        for name in variables.keys where readings.variables[name] == nil {
            bytes.removeLast()
            append(bytes.last == UInt8(ascii: "{") ? "" : ",")
            append(string: name)
            append(":null}")
        }
    }

    /// Writes an object, and nothing in the place of one that isn't read.
    mutating func append(object: Any?, readings: Readings) throws {
        namesKeys = true
        defer { namesKeys = false }
        let reading = readings.object
        try append(value: object, reading, reading.use, reading.counts)
    }

    mutating func append(release: String?) {
        // An empty release is the default, as in the other bindings.
        guard let release, !release.isEmpty else { return }
        append(",\"release\":")
        append(string: release)
    }

    mutating func append(now: Date?) throws {
        guard let now else { return }
        append(",\"now\":")
        append(string: try text(of: now))
    }

    /// The seed of random() and randomn:. In a batch each item's is the call's plus its place, so a part of one is sent that of its first item. Without one the library takes a new one from the system.
    mutating func append(random: UInt64?, before: Int = 0) {
        guard let random else { return }
        append(",\"random\":\"\(random &+ UInt64(before))\"")
    }

    mutating func append(value: Any?, depth: Int = 0, _ reading: Reading = .whole, _ use: Reading.Use = .value, _ counts: Reading.Count = .none) throws {
        if reading.makesSet && place == .free {
            place = .item
            defer { place = .free }
            return try append(value: value, depth: depth, reading, use, counts)
        }
        if place == .free {
            if use == .none && counts == .none { return append("null") }
        } else if !isGathering, use != .everything, place == .item && counts != .none || place == .keyOfItem && reading.isGathered || reading.isSearched {
            // which of them are equal matters
            isGathering = true
            defer { isGathering = false }
            return try append(value: value, depth: depth, reading, .value)
        } else if use == .none || use == .keys && reading.members.isEmpty {
            // {1, true} is one item on some releases, so those are written as they are
            if let value, !Self.isScalar(value) { return appendPlaceholder() }
        }
        let isPicked = reading.picks.contains(lists), isNumbered = reading.numbers.contains(lists)
        // otherwise only what kind of value it is and how many things are in it matter
        let isRead = isPicked || isNumbered || use == .value || use == .everything || !reading.members.isEmpty
        // Only this function and the ones for a value's parts call each other, so that a nested value takes little of a thread's stack: write needs most of it, and has returned by then.
        var rest = value
        while let value = rest {
            guard depth < Request.maximumDepth else { throw tooDeep }
            if bytes.count > limit { throw Self.tooLong }
            if !isRead && value is Data { return append("{\"data\":\"\"}") }
            switch isRead ? try write(value) : try writeUnread(value) {
            case .nothing: return
            case .value(let inner): rest = inner
            case .items(let items): return try append(items: items, depth: depth, reading, use, counts)
            case .ordered(let items):
                // a small value with one of these in it is read as any other, since there is more to find out about it
                if limit != .max { throw Self.tooLong }
                if !takesOrderedSets && (isInWhole || lists >= reading.refusesOrderedSets) { throw Self.orderedSet }
                return try append(items: items, depth: depth, reading, use, counts)
            case .set(let items): return try append(set: items, depth: depth, reading, use, counts)
            case .dictionary(let dictionary): return try append(dictionary: dictionary, depth: depth, reading, isPicked ? .everything : use, counts)
            case .members(let members):
                if isNumbered && members.contains(where: { $0.0 == nil }) { throw Self.otherKeys }
                return try append(dictionary: members, depth: depth, reading, isPicked ? .everything : use, counts)
            case .object(let object): return try append(object: object, nil, depth: depth, reading, use)
            case .withKeys(let object):
                lastWithKeys = type(of: object)
                if taking == .nothing {
                    // As a part of a set it is one item whatever is in it, which this can't tell from the values that are there where the predicate reads all of them.
                    if place != .free && limit != .max { throw Self.tooLong }
                    // what is nil is a key that isn't there, and a null would be an NSNull
                    return try append(dictionary: object.predicateValues.compactMapValues(unwrapped), depth: depth, reading, isPicked ? .everything : use, counts)
                }
                // Nothing compares this one, so its keys are as good as those of a dictionary.
                if depth == 0, use == .keys, counts == .none, !isPicked, reading["description"] == nil, reading["self"] == nil { return try append(keysOf: object, reading) }
                if objects == nil && source == nil { throw Self.unreadable(object) }
                return try append(object: object, object, depth: depth, reading, use)
            }
        }
        append("null")
    }

    private static let orderedSet = ValueError(message: "an NSOrderedSet is an array to this library, which can have another answer here than on a Mac. One can be counted, added up, read by place, gone through with ANY, ALL or SUBQUERY, or be on the right side of IN. For anything else give its array or its set instead")

    private static let otherKeys = ValueError(message: "the keys of a dictionary have to be strings")

    private static let tooLong = ValueError(message: "this isn't short")

    private var tooDeep: ValueError {
        let message = "the value is nested too deeply for a predicate, or holds itself"
        guard let lastWithKeys else { return ValueError(message: message) }
        return ValueError(message: "\(message). The predicateValues of \(lastWithKeys) may lead back to the object, so have the predicate name the keys that it reads, such as an id, instead of reading all of it. With a := in the predicate, or a key that only the evaluation finds out, all of it is read whatever the predicate names")
    }

    /// What is left to write of a value.
    private enum Rest {
        case nothing
        case value(Any?)
        case items([Any])
        case set([Any])
        case ordered([Any])
        case dictionary([String: Any])
        // without a name for a key that isn't a string
        case members([(String?, Any)])
        case object(Any)
        case withKeys(any PredicateObject)
    }

    /// Whether an NSOrderedSet is anywhere in a set in a value, for a request that isn't sent.
    mutating func hasOrderedSetInSet(_ value: Any?, isInSet: Bool = false) throws -> Bool {
        guard let value else { return false }
        defer { bytes.removeAll() }
        switch try write(value) {
        case .nothing, .object, .withKeys: return false
        case .value(let inner): return try hasOrderedSetInSet(inner, isInSet: isInSet)
        case .ordered(let items): return try isInSet || items.contains { try hasOrderedSetInSet($0) }
        case .items(let items): return try items.contains { try hasOrderedSetInSet($0, isInSet: isInSet) }
        case .set(let items): return try items.contains { try hasOrderedSetInSet($0, isInSet: true) }
        case .dictionary(let members): return try members.contains { try hasOrderedSetInSet($0.value, isInSet: isInSet) }
        case .members(let members): return try members.contains { try hasOrderedSetInSet($0.1, isInSet: isInSet) }
        }
    }

    // The same for a value that nothing reads, where one that is out of range is as good as any other of its kind.
    private mutating func writeUnread(_ value: Any) throws -> Rest {
        let start = bytes.count
        do { return try write(value) } catch let e as ValueError {
            bytes.removeSubrange(start...)
            switch value {
            case is String, is NSString: return try write("")
            case is Date, is NSDate: return try write(Date(timeIntervalSinceReferenceDate: 0))
            case is any BinaryInteger, is NSNumber: return try write(0)
            default: throw e
            }
        }
    }

    // write writes a value that has no parts, or gives its parts.
    private mutating func write(_ value: Any) throws -> Rest {
        let type = type(of: value)
        // a list mostly has more of the same
        if let objects, objects.lastType == type { return .object(value) }
        if type == lastWithKeys, let v = value as? any PredicateObject { return .withKeys(v) }
        // Most objects are made of these, and it would take a cast to each type before them to get there.
        if type == [String: Any].self, let v = value as? [String: Any] { return .dictionary(v) }
        if type == [Any].self, let v = value as? [Any] { return .items(v) }
        if type == Int.self, let v = value as? Int {
            append(integer: v)
            return .nothing
        }
        if type == Double.self, let v = value as? Double {
            append(real: v)
            return .nothing
        }
        if type == Bool.self, let v = value as? Bool {
            append(v ? "true" : "false")
            return .nothing
        }
        // A Foundation object converts to Swift's own types so freely that an NSNumber of 1 is also a Bool, so it goes by its class.
        if type is AnyClass { return try write(object: value) }
        // So does one inside an Optional or an AnyHashable, which have to be opened before the casts to numbers.
        if type == AnyHashable.self, let v = value as? AnyHashable { return .value(v.base) }
        switch value {
        case let v as String:
            if v.utf8.count > limit { throw Self.tooLong }
            append(string: v)
        case let v as any AnyOptional: return .value(v.wrapped)
        case let v as any PredicateObject:
            return .withKeys(v)
        case let v as Date: try append(date: v)
        case let v as Data: try append(data: v)
        // what a constant gives for an item of a set that Swift can't hash in time
        case let v as CompiledPredicate.Constant: append(constant: v)
        case _ where taking != .nothing && Self.isObject(value): return try rest(value)
        case let v as any BinaryInteger:
            guard let i = Int64(exactly: v) else { throw ValueError(message: "the integer \(v) is outside the signed 64-bit range") }
            append(integer: i)
        case let v as Decimal: append(real: NSDecimalNumber(decimal: v).doubleValue)
        case let v as any BinaryFloatingPoint: append(real: Double(v))
        case let v as any StringProtocol: append(string: String(v))
        case let v as Character: append(string: String(v))
        case let v as [String: Any]: return .dictionary(v)
        case let v as [AnyHashable: Any]: return .members(v.map { (name(ofKey: $0.key), $0.value) })
        case let v as any AnySet: return .set(v.items)
        case let v as any Collection:
            if v.count > limit { throw Self.tooLong }
            return .items(v.map { $0 as Any })
        default:
            guard let string = string(of: value) else { return try rest(value) }
            append(string: string)
        }
        return .nothing
    }

    // An object, where those are taken.
    private func rest(_ value: Any) throws -> Rest {
        if objects != nil || source != nil {
            objects?.lastType = type(of: value)
            return .object(value)
        }
        throw Self.unreadable(value)
    }

    private static func unreadable(_ value: Any) -> ValueError {
        ValueError(message: "a value of type \(type(of: value)) isn't one a predicate can read; a type of your own can adopt PredicateObject")
    }

    // Whether a value that is no object in Swift is one to a Mac, other than those that write has looked for already.
    private static func isObject(_ value: Any) -> Bool {
        switch value {
        // first, since these are the most common
        case is any AnyFoundationCollection: false
        case is Int8, is Int16, is Int32, is Int64, is UInt8, is UInt16, is UInt32, is UInt64, is UInt, is Float, is CGFloat, is Decimal: false
        default: string(of: value) == nil
        }
    }

    // Whether an object of Foundation that is read as a value can be another one later, or has what is in it changed.
    private static func canChange(_ object: Any) -> Bool {
        object is NSMutableArray || object is NSMutableDictionary || object is NSMutableSet || object is NSMutableOrderedSet || object is NSMutableString || object is NSMutableData
    }

    private mutating func write(object: Any) throws -> Rest {
        if let objects, objects.values == .constants, Self.canChange(object) { objects.canChange = true }
        switch object {
        case is NSNull: append("null")
        case let v as NSString:
            let text = String(describing: v)
            // half of a surrogate pair becomes this character, and two different strings one
            if text.unicodeScalars.contains("\u{FFFD}"), v.data(using: String.Encoding.utf8.rawValue) == nil { throw ValueError(message: "a string with half of a surrogate pair isn't one a predicate can read") }
            append(string: text)
        case let v as NSNumber: try append(number: v)
        case let v as NSDate: try append(date: Date(timeIntervalSinceReferenceDate: v.timeIntervalSinceReferenceDate))
        case let v as NSData: try append(data: Data(referencing: v))
        case let v as NSArray:
            if v.count > limit { throw Self.tooLong }
            return .items(v.map { $0 })
        case let v as NSDictionary:
            if v.count > limit { throw Self.tooLong }
            return .members(v.map { (name(ofKey: $0.key), $0.value) })
        case let v as NSSet: return .set(v.map { $0 })
        case let v as NSOrderedSet: return .ordered(v.map { $0 })
        case let v as any PredicateObject: return .withKeys(v)
        default: return try rest(object)
        }
        return .nothing
    }

    // The keys that FileManager and others give are strings on a Mac.
    private func name(ofKey key: Any) -> String? { key as? String ?? string(of: (key as? AnyHashable)?.base ?? key) }

    private mutating func append(date: Date) throws {
        append("{\"date\":")
        append(string: try text(of: date))
        append("}")
    }

    private mutating func append(number: NSNumber) throws {
        #if canImport(Darwin)
        if CFGetTypeID(number) == CFBooleanGetTypeID() { return append(number.boolValue ? "true" : "false") }
        #else
        // Foundation has one object for each boolean there.
        if number === NSNumber(value: true) || number === NSNumber(value: false) { return append(number.boolValue ? "true" : "false") }
        #endif
        switch UInt8(bitPattern: number.objCType.pointee) {
        case UInt8(ascii: "d"), UInt8(ascii: "f"): append(real: number.doubleValue)
        case UInt8(ascii: "Q") where number.uint64Value > UInt64(Int64.max): throw ValueError(message: "the integer \(number) is outside the signed 64-bit range")
        default: append(integer: number.int64Value)
        }
    }

    private mutating func append(integer: some FixedWidthInteger) { bytes.append(contentsOf: String(integer).utf8) }

    private mutating func append(real: Double) {
        append("{\"real\":\"")
        if real.isNaN {
            append("NaN")
        } else if real.isInfinite {
            append(real < 0 ? "-Inf" : "+Inf")
        } else {
            bytes.append(contentsOf: real.description.utf8)
        }
        append("\"}")
    }

    private mutating func append(data: Data) throws {
        if data.count > limit { throw Self.tooLong }
        append("{\"data\":\"")
        bytes.append(contentsOf: data.base64EncodedString().utf8)
        append("\"}")
    }

    private mutating func append(items: [Any], depth: Int, _ reading: Reading, _ use: Reading.Use, _ counts: Reading.Count) throws {
        let counts = counts == .items ? counts : .none
        append("[")
        let wasListed = isListed
        isListed = !reading.makesSet
        lists += 1
        defer { (isListed, lists) = (wasListed, lists - 1) }
        var first = true
        for item in items {
            if !first { append(",") }
            first = false
            try append(value: item, depth: depth + 1, reading, use, counts)
        }
        append("]")
    }

    private mutating func append(set items: [Any], depth: Int, _ reading: Reading, _ use: Reading.Use, _ counts: Reading.Count) throws {
        append("{\"set\":")
        let around = (place, isListed)
        (place, isListed) = (.item, false)
        lists += 1
        defer { ((place, isListed), lists) = (around, lists - 1) }
        append("[")
        let counts = counts == .items ? counts : .none
        for (i, item) in items.enumerated() {
            if i > 0 { append(",") }
            // in JSON a set is a level more than a list
            try append(value: item, depth: depth + 2, reading, use, counts)
        }
        append("]}")
    }

    // Whether it is written as it is, which nil is too. The type says it for most, and a cast of each object of a large set takes far longer.
    private static func isScalar(_ value: Any) -> Bool {
        if type(of: value) is AnyClass {
            let object = value as AnyObject
            return object is NSString || object is NSNumber || object is NSNull
        }
        guard let value = unwrapped(value) else { return true }
        return value is String || value is Bool || value is Int || value is Double
    }

    private mutating func appendPlaceholder() {
        placeholder += 1
        append(integer: placeholder)
    }

    private mutating func append<Value>(dictionary: [String: Value], depth: Int, _ reading: Reading, _ use: Reading.Use, _ counts: Reading.Count = .none) throws {
        append("{\"dictionary\":")
        try append(members: dictionary, depth: depth + 1, reading, use, depth == 0 && namesKeys ? .key : .none, counts)
        endItem(use)
    }

    private mutating func append(dictionary: [(String?, Any)], depth: Int, _ reading: Reading, _ use: Reading.Use, _ counts: Reading.Count) throws {
        let naming = depth == 0 && namesKeys ? Naming.key : .none
        append("{\"dictionary\":{")
        let around = enterKeys()
        defer { place = around }
        var first = true
        let isWhole = use == .value || use == .everything
        for (i, (key, value)) in dictionary.enumerated() {
            if key == nil && isWhole { throw Self.otherKeys }
            // nothing reads one that isn't a string, so where they are counted any name will do
            let key = key ?? "\u{1}\(i)", member = reading.member(key)
            if !isWhole && counts == .none && member == nil { continue }
            try append(key, value, first, depth: depth + 1, use, of: member, naming)
            first = false
        }
        append("}")
        place = around
        endItem(use)
    }

    // What is under the keys of an item of a set isn't an item. This gives the place to go back to.
    private mutating func enterKeys() -> Place {
        defer { if place == .item { place = .keyOfItem } }
        return place
    }

    // Closes the tag of a dictionary, with a key in it that no other item has if this is one and isn't there in full.
    private mutating func endItem(_ use: Reading.Use) {
        if place == .item && use != .value && use != .everything {
            bytes.removeLast()
            append(bytes.last == UInt8(ascii: "{") ? "\"\\u0001\":" : ",\"\\u0001\":")
            appendPlaceholder()
            append("}")
        }
        append("}")
    }

    private mutating func append(object: Any, _ withKeys: (any PredicateObject)?, depth: Int, _ reading: Reading, _ use: Reading.Use) throws {
        let objects = objects(with: object)
        // of two equal ones under a key of the items of a set only one is there to read, and they can have other values
        objects.isGathering = isGathering || place == .keyOfItem
        // the key self is the object
        objects.isOnlyRead = use <= .keys && !objects.isGathering && !reading.makesSet && !(reading.isSearched && place != .free) && reading["self"] == nil
        let known = objects.known(object)
        append("{\"opaque\":{\"id\":\(known.number)")
        if withKeys != nil { objects.typesWithKeys.insert(known.type) }
        if let place = known.place { append(",\"instance\":\(place)") }
        append(",\"name\":")
        append(string: known.type)
        if let order = known.order {
            append(",\"order\":")
            append(string: order)
        }
        let use = use == .everything && refused != nil ? .value : use
        if let withKeys, use == .everything || !reading.members.isEmpty {
            // where it has its values from is its own affair
            objects.canChange = true
            append(",\"keys\":")
            var values = values(of: withKeys)
            if (use == .everything || reading["description"] != nil) && values["description"] == nil { values["description"] = known.values["description"] ?? describing(object) }
            try append(keys: values, of: known.type, depth: depth + 2, reading, use)
        } else if !known.values.isEmpty {
            append(",\"keys\":")
            try append(dictionary: known.values, depth: depth + 2, .whole, .value)
        }
        append("}}")
    }

    // No key path goes through more of them than the library reads levels.
    private mutating func values(of object: any PredicateObject) -> [String: Any?] {
        let values = object.predicateValues
        if taking == .objectsToGiveBack && read.count < Request.maximumDepth { read.append(values) }
        return values
    }

    // A dictionary has a null as an NSNull, and what is nil here is a key that isn't there.
    private mutating func append(keysOf object: any PredicateObject, _ reading: Reading) throws {
        let values = values(of: object)
        append("{\"dictionary\":{")
        var first = true
        for member in reading.members {
            guard let value = unwrapped(values[member.name] ?? nil) else { continue }
            try append(member.name, value, first, depth: 2, .keys, of: member, namesKeys ? .key : .none)
            first = false
        }
        append("}}")
    }

    // Those of the program's objects that an evaluation has, made for the first of them.
    private mutating func objects(with object: Any) -> Objects {
        if let objects { return objects }
        let source = source!
        let made = Objects(source.readings.reads, givesBack: taking == .objectsToGiveBack, comparesAll: source.comparesAll, constants: source.constants)
        made.values = source.values
        objects = made
        return made
    }

    /*
    The library has an error for a key that an object doesn't have, so what is nil is written.

    A Mac leaves it out of the set of what the items of a set have under the key, and an NSNull stays in there. So does @unionOfObjects of a list, and on the right side of UNION an NSNull is an error. They are both a null here, so an NSNull is left out for that error.
    */
    private mutating func append(keys values: [String: Any?], of type: String, depth: Int, _ reading: Reading, _ use: Reading.Use) throws {
        append("{\"dictionary\":{")
        let isAnyTold = place != .free && !isListed || use == .everything && tellsNull
        let nulls = isAnyTold || tellsNull ? Set(values.filter { (isAnyTold || reading[$0.key]?.tellsNull == true) && unwrapped($0.value) is NSNull }.keys) : []
        for key in nulls where use == .everything || reading[key] != nil { leftOut.insert([key, type]) }
        if taking == .objectsToGiveBack, let key = values.first(where: { (use == .everything || reading[$0.key]?.isValue == true) && unwrapped($0.value) is NSNull })?.key { nullOfValue = (key, type) }
        let values = nulls.isEmpty ? values : values.filter { !nulls.contains($0.key) }, around = enterKeys()
        defer { place = around }
        var first = true
        if use == .everything {
            for (key, value) in values {
                try append(key, value, first, depth: depth + 1, use, of: nil)
                first = false
            }
        } else {
            // self is the object again
            var all = [reading]
            while let next = all.last?["self"], all.count < 100 { all.append(next) }
            for member in (all.count == 1 ? reading : reading.merged(with: Array(all.dropFirst()))).members where !(member.isPath || nulls.contains(member.name)) || values[member.name] != nil {
                try append(member.name, values[member.name] ?? nil, first, depth: depth + 1, .keys, of: member)
                first = false
            }
        }
        append("}}")
    }

    // What an error calls a member.
    private enum Naming { case none, key, variable }

    // Writes the members that are read.
    private mutating func append<Value>(members: [String: Value], depth: Int, _ reading: Reading, _ use: Reading.Use, _ naming: Naming = .none, _ counts: Reading.Count = .none) throws {
        append("{")
        let around = enterKeys()
        defer { place = around }
        var first = true
        let isWhole = use == .value || use == .everything || counts != .none
        if isWhole || members.count <= 12 {
            for (key, value) in members {
                let member = reading.member(key)
                if !isWhole && member == nil { continue }
                try append(key, value, first, depth: depth, use, of: member, naming)
                first = false
            }
        } else {
            for member in reading.members {
                // the key as it is written there, unless it can only be the same
                guard let value = members[member.name] else { continue }
                try append(member.isPlain ? member.name : members[members.index(forKey: member.name)!].key, value, first, depth: depth, use, of: member, naming)
                first = false
            }
        }
        append("}")
    }

    // Writes a member, for a use of what it is in.
    private mutating func append(_ key: String, _ value: Any?, _ isFirst: Bool, depth: Int, _ use: Reading.Use, of member: Reading.Member?, _ naming: Naming = .none) throws {
        if !isFirst { bytes.append(UInt8(ascii: ",")) }
        if let member, member.isPlain {
            bytes.append(contentsOf: member.text)
        } else {
            append(string: key)
            append(":")
        }
        let reading: Reading, itsUse: Reading.Use, around = isInWhole
        defer { isInWhole = around }
        isInWhole = isInWhole || use == .value || use == .everything
        switch use {
        case .everything: (reading, itsUse) = (.everything, .everything)
        case .value:
            reading = member?.reading ?? .whole
            itsUse = reading.use == .everything ? .everything : .value
        default:
            reading = member?.reading ?? .nothing
            itsUse = reading.use
        }
        do { try append(value: value, depth: depth + 1, reading, itsUse, reading.counts) } catch let e as ValueError {
            switch naming {
            case .none: throw e
            case .key: throw e.of("key \(key)")
            case .variable: throw e.of("variable $\(key)")
            }
        }
    }
}

// The days from 1970-01-01 to 2001-01-01, where a Date counts from.
private let referenceDay = 11_323

// text writes a date in RFC 3339 to the nanosecond.
private func text(of date: Date) throws -> String {
    let time = date.timeIntervalSinceReferenceDate
    // the years 0000 to 9999
    guard time >= -63_145_526_400, time < 252_423_993_600 else { throw ValueError(message: "a date outside the years 0000 to 9999 isn't one a predicate can read") }
    var seconds = Int(time.rounded(.down))
    var nanoseconds = Int(((time - time.rounded(.down)) * 1e9).rounded())
    if nanoseconds == 1_000_000_000 { (seconds, nanoseconds) = (seconds + 1, 0) }
    return dateText(of: seconds, fraction: nanoseconds == 0 ? "" : digits(nanoseconds, 9))
}

private func digits(_ n: Int, _ width: Int) -> String {
    let s = String(n)
    return String(repeating: "0", count: max(0, width - s.count)) + s
}

// The text of a number of seconds since 2001 and the digits of the rest.
private func dateText(of seconds: Int, fraction: String) -> String {
    var (days, second) = seconds.quotientAndRemainder(dividingBy: 86_400)
    if second < 0 { (days, second) = (days - 1, second + 86_400) }

    // days since 0000-03-01, in eras of 400 years
    let z = days + referenceDay + 719_468
    let era = (z >= 0 ? z : z - 146_096) / 146_097
    let day = z - era * 146_097
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365
    let dayOfYear = day - (365 * year + year / 4 - year / 100)
    let m = (5 * dayOfYear + 2) / 153
    let month = m < 10 ? m + 3 : m - 9
    var out = digits(year + era * 400 + (month <= 2 ? 1 : 0), 4) + "-" + digits(month, 2) + "-" + digits(dayOfYear - (153 * m + 2) / 5 + 1, 2)
    out += "T" + digits(second / 3600, 2) + ":" + digits(second / 60 % 60, 2) + ":" + digits(second % 60, 2)
    return out + (fraction.isEmpty ? "" : "." + fraction) + "Z"
}

// The seconds from 2001 to a date that is given as year, month, day, hour, minute and second.
private func seconds(_ n: [Int]) -> Int {
    let y = n[1] <= 2 ? n[0] - 1 : n[0]
    let era = (y >= 0 ? y : y - 399) / 400
    let year = y - era * 400
    let dayOfYear = (153 * (n[1] > 2 ? n[1] - 3 : n[1] + 9) + 2) / 5 + n[2] - 1
    let days = era * 146_097 + year * 365 + year / 4 - year / 100 + dayOfYear - 719_468 - referenceDay
    return days * 86_400 + n[3] * 3600 + n[4] * 60 + n[5]
}

/// A date as the library writes it, which is in UTC with a Z and without zeros at the end of the fraction (spec/foundation/wire.md, "Values"), from any way to write it. It is nil for what isn't a date from the years 0000 to 9999.
func normalized(_ text: String) -> String? {
    let bytes = Array(text.utf8), shape = Array("0000-00-00T00:00:00".utf8)
    func isDigit(_ byte: UInt8) -> Bool { byte >= UInt8(ascii: "0") && byte <= UInt8(ascii: "9") }
    guard bytes.count > shape.count, zip(bytes, shape).allSatisfy({ $1 == UInt8(ascii: "0") ? isDigit($0) : $0 == $1 || $1 == UInt8(ascii: "T") && $0 == UInt8(ascii: "t") }) else { return nil }
    func numbers(_ bytes: ArraySlice<UInt8>) -> [Int] { bytes.split { !isDigit($0) }.map { $0.reduce(0) { $0 * 10 + Int($1) - 48 } } }
    var date = numbers(bytes[..<shape.count]), rest = bytes[shape.count...], fraction: ArraySlice<UInt8> = []
    guard (1...12).contains(date[1]), (1...31).contains(date[2]), date[3] < 24, date[4] < 60, date[5] <= 60 else { return nil }
    if rest.first == UInt8(ascii: ".") {
        fraction = rest.dropFirst().prefix(while: isDigit)
        guard (1...9).contains(fraction.count) else { return nil }
        rest = rest[fraction.endIndex...]
        while fraction.last == UInt8(ascii: "0") { fraction.removeLast() }
    }
    if rest.count == 6, let sign = rest.first, sign == UInt8(ascii: "+") || sign == UInt8(ascii: "-"), zip(rest.dropFirst(), "00:00".utf8).allSatisfy({ $1 == UInt8(ascii: "0") ? isDigit($0) : $0 == $1 }) {
        let offset = numbers(rest)
        guard offset[0] < 24, offset[1] < 60 else { return nil }
        date[5] -= (offset[0] * 3600 + offset[1] * 60) * (sign == UInt8(ascii: "+") ? 1 : -1)
    } else if rest.count != 1 || rest.first! | 0x20 != UInt8(ascii: "z") { return nil }
    let time = seconds(date)
    guard time >= -63_145_526_400, time < 252_423_993_600 else { return nil }
    return dateText(of: time, fraction: String(decoding: fraction, as: UTF8.self))
}

// The date that a text of one is, or the text itself for one that has no other way to write it.
func normalDate(_ text: String) -> String { normalized(text) ?? text }

// dateOf reads a date as the library writes it, such as 2001-01-01T00:00:00.5Z, and any other way to write one. One that the library has worked out can have a year of more digits, or one before 0000.
func dateOf(_ given: String) -> Date? {
    let text = normalDate(given)
    let isBefore = text.hasPrefix("-")
    let parts = text.dropFirst(isBefore ? 1 : 0).dropLast().split(whereSeparator: { "-T:.".contains($0) })
    var n = parts.prefix(6).compactMap { Int($0) }
    guard n.count == 6, n[0] < 1_000_000_000_000 else { return nil }
    if isBefore { n[0].negate() }
    return Date(timeIntervalSinceReferenceDate: Double(seconds(n)) + (parts.count > 6 ? Double("0." + parts[6]) ?? 0 : 0))
}

/// A value in an answer of the library.
struct Answered: Decodable, Sendable {
    let constant: CompiledPredicate.Constant

    private enum Tag: String, CodingKey { case real, date, data, dictionary, set }

    init(from decoder: any Decoder) throws {
        typealias Token = CompiledPredicate.Constant.Token
        let tokens: [Token]
        if let tagged = try? decoder.container(keyedBy: Tag.self), let tag = tagged.allKeys.first {
            switch tag {
            case .real:
                let text = try tagged.decode(String.self, forKey: tag)
                tokens = [.init(real: text == "+Inf" ? .infinity : text == "-Inf" ? -.infinity : Double(text) ?? .nan)]
            case .date:
                let text = try tagged.decode(String.self, forKey: tag)
                guard dateOf(text) != nil else { throw DecodingError.dataCorruptedError(forKey: tag, in: tagged, debugDescription: text) }
                tokens = [.date(text)]
            case .data: tokens = [.data([UInt8](Data(base64Encoded: try tagged.decode(String.self, forKey: tag)) ?? Data()))]
            case .dictionary:
                let members = try tagged.decode([String: Answered].self, forKey: tag)
                tokens = [.dictionary(members.count)] + CompiledPredicate.Constant.sorted(members.map { ($0.key, $0.value.constant.tokens[...]) })!
            case .set:
                let items = try tagged.decode([Answered].self, forKey: tag)
                tokens = [.set(items.count)] + items.flatMap(\.constant.tokens)
            }
        } else {
            let single = try decoder.singleValueContainer()
            if single.decodeNil() {
                tokens = [.null]
            } else if let v = try? single.decode(Bool.self) {
                tokens = [.boolean(v)]
            } else if let v = try? single.decode(Int64.self) {
                tokens = [.integer(v)]
            } else if let v = try? single.decode(String.self) {
                tokens = [.string(v)]
            } else {
                let items = try single.decode([Answered].self)
                tokens = [.array(items.count)] + items.flatMap(\.constant.tokens)
            }
        }
        constant = CompiledPredicate.Constant(tokens: tokens)
    }

    var value: Any? { constant.value }
}
