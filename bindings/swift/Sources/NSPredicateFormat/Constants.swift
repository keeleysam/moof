import Foundation

extension CompiledPredicate {
    /// The value of a constant in a predicate, which is nil, a boolean, a number, a string, a `Date`, `Data`, or an array, set or dictionary of these.
    ///
    /// You can write one as a literal, so `.constantValue(18)` and `.constantValue(["a", "b"])` work. For a set, and for a value that you have in a variable, use ``init(_:)``. Two are equal if the types are too, so 1, 1.0 and true are three different ones, in a set as well. The order of a set makes no difference.
    public struct Constant: Sendable {
        /// A value and what is in it, one after the other: a list is how many items it has and then those, and a dictionary the same with a key before each. So nothing that goes through one has to recurse.
        enum Token: Sendable {
            case null
            case boolean(Bool)
            case integer(Int64)
            // the bits, which are the same for every NaN
            case real(UInt64)
            case string(String)
            // as a view has it, since a Date holds fewer digits. It can be written in another way than the library does.
            case date(String)
            case data([UInt8])
            case array(Int)
            // with every item that was given, also one that is there twice
            case set(Int)
            case dictionary(Int)
            case key(String)
            // one of the objects that the library can't read, by its place among those that it was given. Only the value of an expression of Apple's classes on Linux and Windows has any.
            case object(Int)

            /// Whether the values after this one are in it.
            var isAround: Bool {
                switch self {
                case .array, .set, .dictionary: true
                default: false
                }
            }
        }

        let tokens: [Token]
        // the text-differs that came with one that was read from a predicate, which isn't a part of what the constant is
        var differs: [Warning] = []

        init(tokens: [Token]) { self.tokens = tokens }

        /// Takes any value that a predicate can, and throws a ``ValueError`` for another.
        public init(_ value: Any?) throws { try self.init(value, taking: .nothing) }

        /// With .objects it throws for what is an object to a Mac, though a predicate can read it otherwise.
        init(_ value: Any?, taking: Request.Taking) throws {
            var request = Request("", taking: taking)
            request.takesOrderedSets = taking != .nothing
            try request.append(value: value)
            self = try request.bytes.withUnsafeBufferPointer {
                var json = JSONReader($0)
                return try json.constant()
            }
        }

        /// The value as an `Int`, a `Double`, a `String` and so on, or nil. A set is a `Set<AnyHashable>`, which has only one of 1 and 1.0, and a `Date` holds less than a stored date can, so a fraction of a second may lose its last digits.
        ///
        /// Swift takes twice as long to hash a set for each level of sets in it. So an item with more than 8 levels of sets in it is there as its own `Constant`.
        public var value: Any? { value(array: { $0 }, set: { Set($0.map(hashable)) }, dictionary: { $0 }, scalar: { $0 }, object: { $0 }, setsInSets: 8) }

        // value makes the value from its last token to its first, so that what is in a list is there before the list is.
        func value(array: ([Any?]) -> Any, set: ([Any?]) -> Any, dictionary: ([String: Any?]) -> Any, scalar: (Any) -> Any, object: (Int) -> Any, setsInSets: Int = .max) -> Any? {
            // where each one is in the tokens, and how many levels of sets are in it
            var values: [(value: Any?, tokens: Range<Int>, sets: Int)] = []
            var keys: [String] = []
            for (i, token) in tokens.enumerated().reversed() {
                func take(_ count: Int) -> [(value: Any?, tokens: Range<Int>, sets: Int)] {
                    defer { values.removeLast(count) }
                    return values.suffix(count).reversed()
                }
                func add(_ value: Any?, of items: [(value: Any?, tokens: Range<Int>, sets: Int)] = [], isSet: Bool = false) {
                    values.append((value, i..<(items.last?.tokens.upperBound ?? i + 1), (items.map(\.sets).max() ?? 0) + (isSet ? 1 : 0)))
                }
                switch token {
                case .null: add(nil)
                case .boolean(let v): add(scalar(v))
                case .integer(let v): add(scalar(Int(v)))
                case .real(let v): add(scalar(Double(bitPattern: v)))
                case .string(let v): add(scalar(v))
                case .date(let v): add(scalar(dateOf(v)!))
                case .data(let v): add(scalar(Data(v)))
                case .object(let v): add(object(v))
                case .key(let v): keys.append(v)
                case .array(let count):
                    let items = take(count)
                    add(array(items.map(\.value)), of: items)
                case .set(let count):
                    let items = take(count)
                    add(set(items.map { $0.sets > setsInSets ? Constant(tokens: Array(tokens[$0.tokens])) : $0.value }), of: items, isSet: true)
                case .dictionary(let count):
                    let items = take(count), names = keys.suffix(count).reversed()
                    keys.removeLast(count)
                    add(dictionary(Dictionary(zip(names, items.map(\.value)), uniquingKeysWith: { a, _ in a })), of: items)
                }
            }
            return values[0].value
        }

        /// The constant as NSPredicate's `isEqual:` sees it, by which a number or a boolean is only its value.
        var asApple: Constant {
            Constant(tokens: tokens.map { token in
                switch token {
                case .boolean(let v): return .integer(v ? 1 : 0)
                case .real(let v): return Int64(exactly: Double(bitPattern: v)).map(Token.integer) ?? token
                default: return token
                }
            })
        }
    }
}

/// A value as an item of a set. What is in it has to be hashable for that, and a nil is one of any type.
private func hashable(_ value: Any?) -> AnyHashable {
    switch value {
    case nil: AnyHashable(AnyHashable?.none)
    case let v as [Any?]: AnyHashable(v.map(hashable))
    case let v as [String: Any?]: AnyHashable(v.mapValues(hashable))
    default: value as! AnyHashable
    }
}

// The bytes of two texts, since a String is equal to another that has the same characters in other scalars.
func sameText(_ a: String, _ b: String) -> Bool { a.utf8.elementsEqual(b.utf8) }

extension CompiledPredicate.Constant.Token: Equatable {
    static func == (a: Self, b: Self) -> Bool {
        switch (a, b) {
        case (.null, .null): true
        case (.boolean(let a), .boolean(let b)): a == b
        case (.integer(let a), .integer(let b)): a == b
        case (.real(let a), .real(let b)): a == b
        case (.string(let a), .string(let b)), (.key(let a), .key(let b)): sameText(a, b)
        case (.date(let a), .date(let b)): normalDate(a) == normalDate(b)
        case (.data(let a), .data(let b)): a == b
        case (.array(let a), .array(let b)), (.set(let a), .set(let b)), (.dictionary(let a), .dictionary(let b)), (.object(let a), .object(let b)): a == b
        default: false
        }
    }
}

extension CompiledPredicate.Constant: Hashable {
    public static func == (a: Self, b: Self) -> Bool {
        if a.tokens == b.tokens { return true }
        return a.hasSets && b.hasSets && a.bytes.compared == b.bytes.compared
    }

    public func hash(into hasher: inout Hasher) {
        var hash = FNV1a()
        hash.add(self)
        hasher.combine(hash.value)
    }

    private var hasSets: Bool { tokens.contains { if case .set = $0 { true } else { false } } }

    /*
    The bytes of spec/foundation/wire.md, "Equality and hashes of nodes" and "Sets": those that two constants have in common only if they are equal, and those that the hash is made of. They differ where there is a set in a set.

    Each set is written once, after the items in it, however deep it is.
    */
    fileprivate var bytes: (compared: [UInt8], hashed: [UInt8]) {
        struct Bytes {
            var compared: [UInt8] = [], hashed: [UInt8] = []

            mutating func add(_ bytes: some Sequence<UInt8>) {
                compared.append(contentsOf: bytes)
                hashed.append(contentsOf: bytes)
            }
            mutating func add(_ type: UInt8, _ number: UInt64) { add([type] + Self.bytes(of: number)) }
            mutating func add(text: String) {
                add(Self.bytes(of: UInt64(text.utf8.count)))
                add(text.utf8)
            }
            static func bytes(of number: UInt64) -> [UInt8] { (0..<8).map { UInt8(truncatingIfNeeded: number >> ($0 * 8)) } }
        }
        // the lists, sets and dictionaries around the next token: how many of their values are left, and for a set its items so far
        var around: [(left: Int, items: [Bytes]?)] = []
        // what is written now, and what is around each set that this is an item of
        var out = Bytes(), outside: [Bytes] = []

        func begin(_ count: Int, isSet: Bool = false) {
            around.append((count, isSet ? [] : nil))
            if !isSet { return }
            outside.append(out)
            out = Bytes()
        }
        // a value has ended
        func end() {
            if around.isEmpty { return }
            around[around.count - 1].left -= 1
            if around.last!.items == nil { return }
            around[around.count - 1].items!.append(out)
            out = Bytes()
        }
        for token in tokens {
            switch token {
            case .null: out.add([0])
            case .boolean(let v): out.add([1, v ? 1 : 0])
            case .integer(let v): out.add(2, UInt64(bitPattern: v))
            case .real(let v): out.add(3, v)
            case .string(let v):
                out.add([4])
                out.add(text: v)
            case .date(let v):
                out.add([5])
                out.add(text: normalDate(v))
            case .data(let v):
                out.add(6, UInt64(v.count))
                out.add(v)
            case .object(let v): out.add(9, UInt64(v))
            case .key(let v):
                out.add(text: v)
                continue
            case .array(let count):
                out.add(7, UInt64(count))
                begin(count)
            case .dictionary(let count):
                out.add(8, UInt64(count))
                begin(count)
            case .set(let count): begin(count, isSet: true)
            }
            if !token.isAround { end() }
            while let last = around.last, last.left == 0 {
                around.removeLast()
                if var items = last.items {
                    items.sort { $0.compared.lexicographicallyPrecedes($1.compared) }
                    let different = items.indices.filter { $0 == 0 || items[$0 - 1].compared != items[$0].compared }.map { items[$0] }
                    out = outside.removeLast()
                    out.add(10, UInt64(different.count))
                    different.forEach { out.compared += $0.compared }
                    out.hashed += Bytes.bytes(of: different.reduce(0) { $0 &+ FNV1a(of: $1.hashed).value })
                }
                end()
            }
        }
        return (out.compared, out.hashed)
    }
}

extension CompiledPredicate.Constant: CustomStringConvertible {
    public var description: String {
        guard let value else { return "nil" }
        return written(value, asApple: false)
    }
}

/// The text of a value: as Swift has it, or as it is in the text of Apple's predicates, where a list, a string, a number and a date can be read back.
func written(_ value: Any?, asApple: Bool) -> String {
    guard let value else { return "nil" }
    func joined(_ items: [String]) -> String { asApple ? "{" + items.joined(separator: ", ") + "}" : "[" + items.joined(separator: ", ") + "]" }
    switch value {
    case let v as any AnyOptional: return written(v.wrapped, asApple: asApple)
    case let v as String:
        if !asApple { return String(reflecting: v) }
        var text = Request("")
        text.append(string: v)
        return String(decoding: text.bytes, as: UTF8.self)
    case let v as [Any?]: return joined(v.map { written($0, asApple: asApple) })
    case let v as NSArray: return joined(v.map { written($0, asApple: asApple) })
    case let v as [String: Any?]:
        if v.isEmpty && !asApple { return "[:]" }
        return joined(v.sorted { $0.key < $1.key }.map { "\(written($0.key, asApple: asApple))\(asApple ? " =" : ":") \(written($0.value, asApple: asApple))" })
    case let v as NSSet: return joined(v.map { written($0, asApple: asApple) }.sorted())
    case let v as Date where asApple: return "CAST(\(v.timeIntervalSinceReferenceDate), \"NSDate\")"
    case let v as Data where asApple: return "{length = \(v.count), bytes = 0x\(v.map { String(format: "%02x", $0) }.joined())}"
    case is NSNull where asApple: return "<null>"
    default: return "\(value)"
    }
}

extension CompiledPredicate.Constant: ExpressibleByNilLiteral, ExpressibleByBooleanLiteral, ExpressibleByIntegerLiteral, ExpressibleByFloatLiteral, ExpressibleByStringInterpolation, ExpressibleByArrayLiteral, ExpressibleByDictionaryLiteral {
    public init(nilLiteral: ()) { self.init(tokens: [.null]) }
    public init(booleanLiteral value: Bool) { self.init(tokens: [.boolean(value)]) }
    public init(integerLiteral value: Int64) { self.init(tokens: [.integer(value)]) }
    public init(floatLiteral value: Double) { self.init(tokens: [.init(real: value)]) }
    public init(stringLiteral value: String) { self.init(tokens: [.string(value)]) }
    public init(arrayLiteral elements: Self...) { self.init(tokens: [.array(elements.count)] + elements.flatMap(\.tokens)) }

    public init(dictionaryLiteral elements: (String, Self)...) {
        guard let members = Self.sorted(elements.map { ($0.0, $0.1.tokens[...]) }) else { fatalError("a dictionary literal has a key twice") }
        self.init(tokens: [.dictionary(elements.count)] + members)
    }

    // The members of a dictionary in the order of the bytes of their keys, or nil if there are two of one.
    static func sorted(_ members: [(key: String, value: ArraySlice<Token>)]) -> [Token]? {
        let members = members.sorted { $0.key.utf8.lexicographicallyPrecedes($1.key.utf8) }
        if zip(members, members.dropFirst()).contains(where: { sameText($0.key, $1.key) }) { return nil }
        return members.flatMap { [.key($0.key)] + $0.value }
    }
}

extension CompiledPredicate.Constant.Token {
    init(real: Double) { self = .real(real.isNaN ? 0x7ff8_0000_0000_0000 : real.bitPattern) }
}

/// The hash of a node (spec/foundation/wire.md, "Equality and hashes of nodes").
struct FNV1a {
    private(set) var value: UInt64 = 0xcbf2_9ce4_8422_2325

    init() {}
    init(of bytes: [UInt8]) { bytes.forEach { add(byte: $0) } }

    mutating func add(byte: UInt8) { value = (value ^ UInt64(byte)) &* 0x100_0000_01b3 }

    mutating func add(number: UInt64) {
        for shift in stride(from: UInt64(0), to: 64, by: 8) { add(byte: UInt8(truncatingIfNeeded: number >> shift)) }
    }

    mutating func add(bytes: some Collection<UInt8>) {
        add(number: UInt64(bytes.count))
        for byte in bytes { add(byte: byte) }
    }

    mutating func add(_ constant: CompiledPredicate.Constant) { constant.bytes.hashed.forEach { add(byte: $0) } }
}

extension Request {
    /// Writes a constant as a view has it.
    mutating func append(constant: CompiledPredicate.Constant) {
        // the lists and dictionaries around the next token: how many of their values are left, and how each ends
        var around: [(left: Int, end: StaticString)] = []
        for token in constant.tokens {
            switch token {
            case .null: append("null")
            case .boolean(let v): append(v ? "true" : "false")
            case .integer(let v): append(String(v))
            case .real(let v): append(tag: "real", text(of: Double(bitPattern: v)))
            case .string(let v): append(string: v)
            case .date(let v): append(tag: "date", v)
            case .data(let v): append(tag: "data", Data(v).base64EncodedString())
            case .object: fatalError("an object is no constant to the library")
            case .key(let v):
                append(string: v)
                append(":")
                continue
            case .array(let count):
                append("[")
                around.append((count, "]"))
                if count > 0 { continue }
            case .set(let count):
                append("{\"set\":[")
                around.append((count, "]}"))
                if count > 0 { continue }
            case .dictionary(let count):
                append("{\"dictionary\":{")
                around.append((count, "}}"))
                if count > 0 { continue }
            }
            // a value has ended, and with it every list that it was the last one of
            if let last = around.last, last.left > 0 { around[around.count - 1].left -= 1 }
            while let last = around.last {
                if last.left > 0 {
                    append(",")
                    break
                }
                append(last.end)
                around.removeLast()
                if !around.isEmpty { around[around.count - 1].left -= 1 }
            }
        }
    }

    private mutating func append(tag: StaticString, _ text: String) {
        append("{\"")
        append(tag)
        append("\":\"")
        append(text)
        append("\"}")
    }
}

// text writes a real as the library does: the fewest digits that read back as the same, with an exponent below 1e-6 and from 1e21 on.
private func text(of real: Double) -> String {
    if real.isNaN { return "NaN" }
    if real.isInfinite { return real < 0 ? "-Inf" : "+Inf" }
    let sign = real.sign == .minus ? "-" : ""
    if real == 0 { return sign + "0" }
    // Swift has the same digits and other rules for where the point is
    let parts = real.magnitude.description.split(separator: "e")
    let mantissa = parts[0].split(separator: ".")
    let whole = String(mantissa[0]), fraction = mantissa.count > 1 && mantissa[1] != "0" ? String(mantissa[1]) : ""
    let all = whole + fraction
    let digits = all.drop { $0 == "0" }
    // how many digits are before the point
    let point = whole.count - (all.count - digits.count) + (parts.count > 1 ? Int(parts[1])! : 0)
    let kept = String(digits.reversed().drop { $0 == "0" }.reversed())
    if real.magnitude < 1e-6 || real.magnitude >= 1e21 {
        return "\(sign)\(kept.prefix(1))\(kept.count > 1 ? "." : "")\(kept.dropFirst())\(point > 0 ? "e+" : "e")\(point - 1)"
    }
    if point <= 0 { return sign + "0." + String(repeating: "0", count: -point) + kept }
    if point >= kept.count { return sign + kept + String(repeating: "0", count: point - kept.count) }
    return "\(sign)\(kept.prefix(point)).\(kept.dropFirst(point))"
}

/*
JSONReader reads what the library writes: views, and values as spec/foundation/wire.md has them.

It takes JSON the way the library writes it, with the members in their order and no spaces, and throws for anything else. JSONDecoder can't do this, since it doesn't tell a constant's text and has a limit on depth.
*/
struct JSONReader {
    private let bytes: UnsafeBufferPointer<UInt8>
    private var next = 0

    // The library's own limit for a constant in an encoding is 155 levels of JSON.
    private static let maximumDepth = 160

    init(_ bytes: UnsafeBufferPointer<UInt8>) { self.bytes = bytes }

    /// What hasn't been read.
    var rest: UnsafeBufferPointer<UInt8> { UnsafeBufferPointer(rebasing: bytes[next...]) }

    func invalid(_ what: String) -> CompiledPredicate.Error {
        CompiledPredicate.Error(code: .viewInvalid, message: "this isn't a view: \(what) at byte \(next)", phase: .request, position: nil, warnings: [])
    }

    mutating func take(_ text: some StringProtocol) -> Bool {
        guard bytes[next...].starts(with: text.utf8) else { return false }
        next += text.utf8.count
        return true
    }

    mutating func expect(_ text: some StringProtocol) throws {
        guard take(text) else { throw invalid("no \(text)") }
    }

    /// Reads a whole number, as only its digits.
    mutating func number<T: FixedWidthInteger>(_ type: T.Type) throws -> T {
        let digits = String(decoding: bytes[next...].prefix { $0 == UInt8(ascii: "-") || ($0 >= UInt8(ascii: "0") && $0 <= UInt8(ascii: "9")) }, as: UTF8.self)
        // one with a fraction or an exponent goes on after its digits, and is no member of anything then
        guard let number = T(digits), String(number) == digits else { throw invalid("no whole number") }
        next += digits.utf8.count
        return number
    }

    mutating func string() throws -> String {
        try expect("\"")
        var text: [UInt8] = []
        while true {
            let plain = bytes[next...].prefix { $0 != UInt8(ascii: "\"") && $0 != UInt8(ascii: "\\") && $0 >= 0x20 }
            next += plain.count
            text += plain
            if take("\"") { break }
            guard take("\\"), next < bytes.count else { throw invalid("a string without an end") }
            next += 1
            switch bytes[next - 1] {
            case UInt8(ascii: "\""): text.append(UInt8(ascii: "\""))
            case UInt8(ascii: "\\"): text.append(UInt8(ascii: "\\"))
            case UInt8(ascii: "/"): text.append(UInt8(ascii: "/"))
            case UInt8(ascii: "b"): text.append(8)
            case UInt8(ascii: "f"): text.append(12)
            case UInt8(ascii: "n"): text.append(10)
            case UInt8(ascii: "r"): text.append(13)
            case UInt8(ascii: "t"): text.append(9)
            case UInt8(ascii: "u"): text += try escaped().utf8
            default: throw invalid("an unknown escape")
            }
        }
        let string = String(decoding: text, as: UTF8.self)
        guard string.utf8.elementsEqual(text) else { throw invalid("text that isn't UTF-8") }
        return string
    }

    // escaped reads what is after \u, which is two of them for a character past U+FFFF.
    private mutating func escaped() throws -> String {
        func unit(_ reader: inout JSONReader) throws -> UInt16 {
            let digits = reader.bytes[reader.next...].prefix(4)
            guard digits.count == 4, digits.allSatisfy({ Character(Unicode.Scalar($0)).isHexDigit }), let unit = UInt16(String(decoding: digits, as: UTF8.self), radix: 16) else { throw reader.invalid("no four digits after \\u") }
            reader.next += 4
            return unit
        }
        var units = [try unit(&self)]
        if UTF16.isLeadSurrogate(units[0]), take("\\u") { units.append(try unit(&self)) }
        guard units.count == 2 ? UTF16.isTrailSurrogate(units[1]) : !UTF16.isSurrogate(units[0]) else { throw invalid("half of a surrogate pair") }
        return String(decoding: units, as: UTF16.self)
    }

    mutating func constant() throws -> CompiledPredicate.Constant {
        typealias Token = CompiledPredicate.Constant.Token
        // The lists and dictionaries around what is next: where each one's token is, its number of values, and for a dictionary its keys with where they are.
        struct Around {
            let token: Int
            let end: StaticString
            var count = 0
            var keys: [(key: String, start: Int)]?
        }
        var tokens: [Token] = []
        var around: [Around] = []

        func key(_ reader: inout JSONReader) throws {
            let key = try reader.string()
            try reader.expect(":")
            around[around.count - 1].keys!.append((key, tokens.count))
            tokens.append(.key(key))
        }

        reading: while true {
            if around.count > Self.maximumDepth { throw invalid("a constant that is too deep") }
            if take("[") {
                around.append(Around(token: tokens.count, end: "]"))
                tokens.append(.array(0))
                if !take("]") { continue }
            } else if take("{\"set\":[") {
                around.append(Around(token: tokens.count, end: "]}"))
                tokens.append(.set(0))
                if !take("]}") { continue }
            } else if take("{\"dictionary\":{") {
                around.append(Around(token: tokens.count, end: "}}", keys: []))
                tokens.append(.dictionary(0))
                if !take("}}") {
                    try key(&self)
                    continue
                }
            } else {
                tokens.append(try scalar())
                if around.isEmpty { return CompiledPredicate.Constant(tokens: tokens) }
                around[around.count - 1].count += 1
                if take(",") {
                    if around.last!.keys != nil { try key(&self) }
                    continue
                }
                try expect("\(around.last!.end)")
            }
            // the end of a list or a dictionary, and of each that it is the last value of
            while let ended = around.popLast() {
                if let keys = ended.keys {
                    tokens[ended.token] = .dictionary(ended.count)
                    let ends = keys.dropFirst().map(\.start) + [tokens.count]
                    guard let sorted = CompiledPredicate.Constant.sorted(zip(keys, ends).map { ($0.key, tokens[($0.start + 1)..<$1]) }) else { throw invalid("a key twice") }
                    tokens.replaceSubrange((ended.token + 1)..., with: sorted)
                } else if case .set = tokens[ended.token] {
                    tokens[ended.token] = .set(ended.count)
                } else {
                    tokens[ended.token] = .array(ended.count)
                }
                if around.isEmpty { return CompiledPredicate.Constant(tokens: tokens) }
                around[around.count - 1].count += 1
                if take(",") {
                    if around.last!.keys != nil { try key(&self) }
                    continue reading
                }
                try expect("\(around.last!.end)")
            }
        }
    }

    // scalar reads a value that isn't a list or a dictionary.
    private mutating func scalar() throws -> CompiledPredicate.Constant.Token {
        guard next < bytes.count else { throw invalid("no value") }
        switch bytes[next] {
        case UInt8(ascii: "\""): return .string(try string())
        case UInt8(ascii: "{"): return try tagged()
        default:
            if take("null") { return .null }
            if take("true") { return .boolean(true) }
            if take("false") { return .boolean(false) }
            return .integer(try number(Int64.self))
        }
    }

    private mutating func tagged() throws -> CompiledPredicate.Constant.Token {
        try expect("{")
        let tag = try string()
        try expect(":")
        if tag == "opaque" { return try object() }
        let text = try string()
        try expect("}")
        switch tag {
        case "real":
            switch text {
            case "NaN": return .init(real: .nan)
            case "+Inf": return .init(real: .infinity)
            case "-Inf": return .init(real: -.infinity)
            default:
                guard text.utf8.allSatisfy({ "0123456789+-.eE".utf8.contains($0) }), let real = Double(text) else { throw invalid("no real before") }
                return .init(real: real)
            }
        case "date":
            guard normalized(text) != nil || isWorkedOut(text) else { throw invalid("no date before") }
            return .date(text)
        case "data":
            guard let data = Data(base64Encoded: text) else { throw invalid("no data before") }
            return .data([UInt8](data))
        default: throw invalid("an unknown type of value before")
        }
    }

    // object reads the members of an object that the library was given, of which its place says which one it is.
    private mutating func object() throws -> CompiledPredicate.Constant.Token {
        try expect("{\"id\":")
        _ = try number(Int.self)
        try expect(",\"instance\":")
        let place = try number(Int.self)
        try expect(",\"name\":")
        _ = try string()
        try expect("}}")
        return .object(place)
    }

    // Whether the text is a date that the library worked out, with a longer year or a sign. The library only writes those, so a predicate can't be made with one.
    private func isWorkedOut(_ text: String) -> Bool {
        let unsigned = text.dropFirst(text.hasPrefix("-") ? 1 : 0), year = unsigned.prefix { $0 != "-" }
        guard (4...12).contains(year.utf8.count), year.utf8.allSatisfy({ (0x30...0x39).contains($0) }) else { return false }
        // the rest is as in a year that there is
        return text.hasSuffix("Z") && normalized("2000" + unsigned.dropFirst(year.count)) != nil
    }
}
