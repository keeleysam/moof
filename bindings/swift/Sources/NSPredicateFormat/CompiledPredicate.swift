import Foundation

/// An NSPredicate format, compiled once for one macOS release to be evaluated many times, on macOS, Linux and Windows alike.
///
/// ```swift
/// let adults = try CompiledPredicate(format: "%K >= %@ AND name BEGINSWITH[c] $prefix", "age", 18)
/// try adults.evaluate(with: ["name": "Ana", "age": 34], substitutionVariables: ["prefix": "a"])
/// ```
///
/// It never changes, and threads can share it. `==` and hashing are strict: the release, the format and each constant's type count. Two that were made from nodes are equal if their nodes are, and the releases they were made for. ``isEqual(to:)`` compares as NSPredicate does.
///
/// An object, a variable or an argument is a string, a number, a boolean, a `Date`, `Data`, nil, an array, set or other collection, a dictionary with string keys, the Foundation class of any of these, or a type of your own that adopts ``PredicateObject``. Whole number types are integers and floating point types are reals, which differ as they do to NSPredicate: `7 / 2` is 3 and `7.0 / 2` is 3.5. A `Decimal` is a real with the precision of a `Double`. A value of another type throws a ``ValueError`` if the predicate can read it: a dictionary can have anything under a key that the predicate doesn't name.
public struct CompiledPredicate: Sendable {
    // What one without a format is compared by. It is there from the start, so that == never has to ask the library.
    private struct Built {
        let tree: Tree
        // as it was asked for, or nil for none
        let release: String?
    }

    private final class Storage: @unchecked Sendable {
        let encoding: String
        // The encoding, and an id that the library knows it by once it has read it.
        let byEncoding: [UInt8]
        let byID: [UInt8]
        let canonical: Made.Derived.Canonical
        let key: String
        let treeKey: String
        let appleKey: String
        let appleNumbers: [String?]
        let kind: String
        let release: String
        let warnings: [Warning]
        let built: Built?
        // the text-differs of what one without a format was made from, which the library can't say of it
        let differs: [Warning]
        // what the predicate is made of, which is read when it is first asked for
        let tree: Kept<Tree>
        let readings = Kept<Readings>()

        init(encoding: String, derived: Made.Derived, release: String, warnings: [Warning], built: Built?, differs: [Warning] = []) {
            self.encoding = encoding
            byEncoding = Array(encoding.utf8)
            // The library doesn't remember a longer encoding, so it is always sent.
            byID = byEncoding.count > 1 << 20 ? [] : Array("{\"id\":\"\(derived.id)\"}".utf8)
            canonical = derived.canonical
            key = derived.key
            treeKey = derived.tree_key
            appleKey = derived.apple_key
            appleNumbers = derived.apple_numbers ?? []
            kind = derived.kind
            self.release = release
            self.warnings = warnings
            self.built = built
            self.differs = differs
            tree = Kept(built?.tree)
        }
    }

    private let storage: Storage

    // tree is what the predicate is made from, for one that is made from nodes, and differs are the text-differs of the predicate that this one is made from otherwise.
    private init(_ op: StaticString, _ request: Request, tree: Tree? = nil, differs: [Warning] = []) throws {
        let made = Library.call(op, request.bytes) { Library.decode(Made.self, from: $0) }
        if let error = made.error { throw error.error(made.warnings) }
        guard let encoding = made.compiled, let derived = made.derived, let release = made.release else { fatalError("moof: the library's answer has no predicate") }
        let storage = { Storage(encoding: encoding, derived: derived, release: release, warnings: made.warnings.map(\.warning), built: $0, differs: $1) }
        guard let head = Self.headWithoutFormat(encoding) else {
            self.storage = storage(nil, [])
            return
        }
        let asked = head.withUnsafeBufferPointer { Library.decode(Asked.self, from: $0) }.requested
        let parts = try tree ?? Self.view(storage(nil, []))
        if tree == nil { parts.mark(differs: differs) }
        self.storage = storage(Built(tree: parts, release: asked), tree?.differences ?? differs)
    }

    private struct Asked: Decodable { let requested: String? }

    // The start of the encoding of a predicate without a format, up to its source, as an object of its own, and nil for one with a format. The quotes inside of a string are escaped, so the first of these is the member.
    private static func headWithoutFormat(_ encoding: String) -> [UInt8]? {
        let head = encoding.utf8.prefix(4096)
        let member = Array(",\"source\":".utf8)
        var rest = head[...]
        while let comma = rest.firstIndex(of: UInt8(ascii: ",")) {
            if head[comma...].starts(with: member) {
                let source = head[comma...].dropFirst(member.count)
                return source.starts(with: "null,".utf8) ? Array(head[..<comma]) + Array("}".utf8) : nil
            }
            rest = head[head.index(after: comma)...]
        }
        return nil
    }

    // The view of a predicate, asked for by its id first and then with its encoding.
    private static func view(_ storage: Storage) throws -> Tree {
        func ask(_ compiled: [UInt8]) throws -> Tree {
            let tree = try Tree.answered("view", request(compiled))
            tree.mark(differs: storage.differs)
            return tree
        }
        if !storage.byID.isEmpty {
            do { return try ask(storage.byID) } catch let e as Error where e.code == .compiledNotCached {}
        }
        return try ask(storage.byEncoding)
    }

    private init(_ op: StaticString, format: String, arguments: [Any?], release: String?) throws {
        try self.init(op, try Request(format: format, arguments: arguments, release: release))
    }

    // The start of a request about this predicate.
    private var request: Request {
        var request = Request("{\"compiled\":")
        request.append(storage.byEncoding)
        return request
    }

    // MARK: Making a predicate

    /// `predicateWithFormat:`. Each `%K` takes a string, as a key path, and `%@` and the printf specifiers take any value.
    ///
    /// `release` is the macOS release to behave as, by name, build or version, such as `"14.8.7"`. Without one it is the newest stable release that was recorded.
    public init(format: String, _ arguments: Any?..., release: String? = nil) throws {
        try self.init("compile", format: format, arguments: arguments, release: release)
    }

    /// `predicateWithFormat:argumentArray:`.
    public init(format: String, argumentArray: [Any?], release: String? = nil) throws {
        try self.init("compile", format: format, arguments: argumentArray, release: release)
    }

    /// `predicateWithValue:`, which gives the same answer for every object.
    public init(value: Bool, release: String? = nil) throws {
        try self.init("compile", format: value ? "TRUEPREDICATE" : "FALSEPREDICATE", arguments: [], release: release)
    }

    /// Makes a predicate from its parts, as the constructors of `NSComparisonPredicate` and `NSCompoundPredicate` do.
    ///
    /// ```swift
    /// let adults = try CompiledPredicate(node: .comparison(.init(leftExpression: .keyPath("age"), rightExpression: .constantValue(18), type: .greaterThanOrEqualTo)))
    /// ```
    ///
    /// Something that can't be a predicate, such as an operator that doesn't exist, is refused here and not by the node.
    public init(node: Node, release: String? = nil) throws {
        let tree = node.tree
        var request = Request("{\"view\":")
        request.append(try tree.view())
        request.append(release: release)
        request.append("}")
        try self.init("compile_view", request, tree: tree)
    }

    /// Makes a predicate from what ``canonicalFormat`` gave.
    public init(canonicalFormat format: String, argumentArray: [Any?], release: String? = nil) throws {
        try self.init("compile_canonical", format: format, arguments: argumentArray, release: release)
    }

    /// Loads a predicate from what ``json`` gave, here or in another language's binding. It is safe with text you don't trust.
    public init(json: String) throws {
        // As a string, so that a text that isn't JSON is a wrong encoding rather than a wrong request.
        var request = Request("{\"compiled\":")
        request.append(string: json)
        request.append("}")
        try self.init("decode", request)
    }

    /// The predicate as JSON text, to store or to give to another language's binding. It has the release.
    public var json: String { storage.encoding }

    /// The predicate as another macOS release reads it, or the default one for nil.
    public func withRelease(_ release: String?) throws -> CompiledPredicate {
        var request = request
        request.append(release: release)
        request.append("}")
        return try CompiledPredicate("with_release", request, differs: storage.differs)
    }

    /// `predicateWithSubstitutionVariables:`.
    public func withSubstitutionVariables(_ variables: [String: Any?]) throws -> CompiledPredicate {
        var request = request
        try request.append(filling: variables, readings: readings)
        request.append("}")
        return try CompiledPredicate("with_substitution_variables", request, differs: storage.differs)
    }

    // MARK: Reading it

    /// The full name of the macOS release this behaves as. Where another was asked for, ``warnings`` says so.
    public var release: String { storage.release }

    /// The warnings from making this predicate.
    public var warnings: [Warning] { storage.warnings }

    /// `predicateFormat`, the text that NSPredicate has for this on its release. It can't always be parsed back, which ``canonicalFormat`` can.
    public var predicateFormat: String {
        let answer = formatted
        // a compiled predicate has a text, which is only too long to give where it is over 16 MiB
        guard let format = answer.format else { fatalError("CompiledPredicate.predicateFormat: \(answer.error!.error(answer.warnings))") }
        return format
    }

    /// The warnings about ``predicateFormat``: `text-unconfirmed` where no recording shows that NSPredicate has that text, and `text-differs` where it is known to have another one.
    ///
    /// A part of a predicate has the `text-differs` of the whole one too, and one made from others has theirs.
    public var predicateFormatWarnings: [Warning] {
        let own = (formatted.warnings ?? []).map(\.warning)
        return own + storage.differs.filter { !own.contains($0) }
    }

    private var formatted: Formatted {
        func ask(_ compiled: [UInt8]) -> Formatted { Library.call("predicate_format", Self.request(compiled).bytes) { Library.decode(Formatted.self, from: $0) } }
        var answer = storage.byID.isEmpty ? nil : ask(storage.byID)
        if answer?.missed ?? true { answer = ask(storage.byEncoding) }
        return answer!
    }

    /// A format and its arguments that ``init(canonicalFormat:argumentArray:release:)`` makes the same tree from, for this release.
    ///
    /// It isn't the text of NSPredicate's `predicateFormat`, which ``predicateFormat`` gives. A constant that a literal can't give back, such as a date, is an argument, and so is a key that isn't a word. A `Date` holds less than a stored date can, so where ``json`` came from another language, a fraction of a second may lose its last digits here. A set has only one of 1 and 1.0.
    public var canonicalFormat: (format: String, arguments: [Any?]) {
        (storage.canonical.format, storage.canonical.arguments.map { $0.keypath ?? $0.value?.value })
    }

    /// The warnings about ``canonicalFormat``. There is one where a predicate that was made from nodes has an AND or OR with fewer than two in it, which no format has.
    public var canonicalWarnings: [Warning] { (storage.canonical.warnings ?? []).map(\.warning) }

    /// What the predicate is made of. One from a format has the shape that NSPredicate's parser gives it on its release, and one from a node has that node.
    public var node: Node { Node(tree: tree) }

    var tree: Tree {
        storage.tree.get {
            do { return try Self.view(storage) } catch { fatalError("moof: a predicate's parts can't be read: \(error)") }
        }
    }

    var readings: Readings { storage.readings.get { Readings(tree) } }

    var kind: String { storage.kind }

    /// Whether the two have the same tree, whatever their releases and formats.
    public func hasSameTree(as other: CompiledPredicate) -> Bool { storage.treeKey == other.storage.treeKey }

    /// `isEqual:`, by which 1 and 1.0 are the same.
    public func isEqual(to other: CompiledPredicate) -> Bool {
        // a real past 2^53 is equal to several integers that aren't equal to each other
        storage.appleKey == other.storage.appleKey && zip(storage.appleNumbers, other.storage.appleNumbers).allSatisfy { $0 == nil || $1 == nil || $0 == $1 }
    }

    // MARK: Evaluating it

    /// `evaluateWithObject:substitutionVariables:`. It throws where NSPredicate would raise an exception.
    ///
    /// `now` is what `now()` returns in the predicate, by default the time of the call. `random` is the seed of `random()` and `randomn:`, with which they give the same numbers each time, and by default they are new each time. The warnings of an evaluation come from ``evaluateDetailed(with:substitutionVariables:now:random:)``.
    public func evaluate(with object: Any?, substitutionVariables: [String: Any?] = [:], now: Date? = nil, random: UInt64? = nil) throws -> Bool {
        try result(object, substitutionVariables, now, random)
    }

    /// The answer for Apple's classes on Linux and Windows, where the values can have objects in them that the library can't read.
    ///
    /// The constants are variables of this predicate, and none of substitutionVariables has the name of one.
    func appleResult(with object: Any?, substitutionVariables: [String: Any?], constants: ObjectConstants? = nil) throws -> Bool { try result(object, substitutionVariables, nil, nil, taking: .objects, constants) }

    private func result(_ object: Any?, _ variables: [String: Any?], _ now: Date?, _ random: UInt64?, taking: Request.Taking = .nothing, _ constants: ObjectConstants? = nil) throws -> Bool {
        try evaluate(object, variables, now, random, taking: taking, constants) { answer in
            // Most answers are a result, which needs no JSON decoder.
            if answer.starts(with: "{\"result\":true,".utf8) { return .some(true) }
            if answer.starts(with: "{\"result\":false,".utf8) { return .some(false) }
            let evaluated = Library.decode(Evaluated.self, from: answer)
            if evaluated.missed { return nil }
            guard let error = evaluated.error else { fatalError("moof: the library's answer has no result") }
            throw error.error(evaluated.warnings)
        }
    }

    /// `evaluateWithObject:substitutionVariables:`, with the warnings, and with a predicate's error returned rather than thrown. It throws only a ``ValueError``.
    public func evaluateDetailed(with object: Any?, substitutionVariables: [String: Any?] = [:], now: Date? = nil, random: UInt64? = nil) throws -> Evaluation {
        try evaluate(object, substitutionVariables, now, random) { answer in
            let evaluated = Library.decode(Evaluated.self, from: answer)
            return evaluated.missed ? nil : evaluated.evaluation
        }
    }

    // evaluate sends the predicate's id, and its encoding where read gives nil since the library has forgotten it.
    private func evaluate<T>(_ object: Any?, _ variables: [String: Any?], _ now: Date?, _ random: UInt64?, taking: Request.Taking = .nothing, _ constants: ObjectConstants? = nil, read: (UnsafeBufferPointer<UInt8>) throws -> T?) throws -> T {
        var rest = Request("", taking: taking)
        // what the library keeps has to be there until it has answered
        defer { withExtendedLifetime(rest) {} }
        if let constants { try rest.append(object: object, variables: variables, constants: constants) } else {
            let again = storage.readings.getAgain { Readings(tree) }
            if again != nil || storage.built?.tree.hasGiven == true || !rest.append(short: object, variables: variables) { try rest.append(object: object, variables: variables, readings: again ?? readings) }
        }
        try rest.append(now: now)
        rest.append(random: random)
        let request = rest
        let read = { (answer: UnsafeBufferPointer<UInt8>) in
            do { return try read(answer) } catch let e as Error { throw request.reason(for: e) }
        }
        if !storage.byID.isEmpty, let answer = try Library.call("evaluate", Self.request(storage.byID, rest).bytes, read: read) { return answer }
        guard let answer = try Library.call("evaluate", Self.request(storage.byEncoding, rest, remember: !storage.byID.isEmpty).bytes, read: read) else {
            fatalError("moof: the library doesn't know a predicate it was sent")
        }
        return answer
    }

    private static func request(_ compiled: [UInt8], _ rest: Request = Request(""), remember: Bool = false) -> Request {
        var request = Request("{\"compiled\":")
        request.append(compiled)
        request.append(rest.bytes)
        request.append(remember ? ",\"remember\":true}" : "}")
        return request
    }

    /// Evaluates for each object as ``evaluateDetailed(with:substitutionVariables:now:random:)`` does, in fewer calls of the library. If the predicate can't be evaluated for an object, that error is in the evaluation of that object. An object with a value that can't be read, or an `NSOrderedSet` in one where it can't be answered, throws for the whole call.
    public func evaluateMany(_ objects: some Sequence, substitutionVariables: [String: Any?] = [:], now: Date? = nil, random: UInt64? = nil) throws -> [Evaluation] {
        var rest = Request("]")
        try rest.append(variables: substitutionVariables, readings: readings)
        try rest.append(now: now ?? Date())
        var evaluations: [Evaluation] = []
        var index = 0
        try Self.inChunks(of: objects) { chunk, object in
            do { try chunk.append(object: object, readings: readings) } catch let e as ValueError { throw e.of("object \(index)") }
            index += 1
        } send: { chunk in
            var members = Request(",\"objects\":[")
            members.append(chunk)
            members.append(rest.bytes)
            members.append(random: random, before: evaluations.count)
            var evaluated = storage.byID.isEmpty ? nil : Self.batch("evaluate_many", Self.request(storage.byID, members))
            // The predicate is read once for the chunk, so a forgotten id fails all of it.
            if evaluated?.missed ?? true { evaluated = Self.batch("evaluate_many", Self.request(storage.byEncoding, members, remember: !storage.byID.isEmpty)) }
            evaluations += try Self.results(evaluated!).map { $0!.evaluation }
        }
        return evaluations
    }

    /// Evaluates each predicate for one object as ``evaluateDetailed(with:substitutionVariables:now:random:)`` does, in fewer calls of the library. If a predicate can't be evaluated, that error is in its own evaluation. A value that can't be read, or an `NSOrderedSet` in one where it can't be answered, throws for the whole call.
    public static func evaluateAll(_ predicates: [CompiledPredicate], with object: Any?, substitutionVariables: [String: Any?] = [:], now: Date? = nil, random: UInt64? = nil) throws -> [Evaluation] {
        var rest = Request("")
        // the object is there once for all of them
        if !rest.append(short: object, variables: substitutionVariables, upTo: 500 + 200 * predicates.count) { try rest.append(object: object, variables: substitutionVariables, readings: Readings(predicates.map(\.readings))) }
        try rest.append(now: now ?? Date())

        func send(_ encodings: some Sequence<[UInt8]>, remember: Bool) throws -> [Evaluated?] {
            var results: [Evaluated?] = []
            try inChunks(of: encodings) { chunk, encoding in chunk.append(encoding) } send: { chunk in
                var tail = rest
                tail.append(random: random, before: results.count)
                results += try Self.results(batch("evaluate_all", request(Array("[".utf8) + chunk + Array("]".utf8), tail, remember: remember)))
            }
            return results
        }
        var results = try send(predicates.lazy.map { $0.storage.byID.isEmpty ? $0.storage.byEncoding : $0.storage.byID }, remember: false).map { $0! }
        let missed = results.indices.filter { results[$0].missed }
        if !missed.isEmpty {
            // The random numbers of a predicate depend on its place, so with a seed the others keep theirs as nulls.
            let again: [[UInt8]]
            if random == nil {
                again = missed.map { predicates[$0].storage.byEncoding }
            } else {
                let asked = Set(missed)
                again = predicates.indices.map { asked.contains($0) ? predicates[$0].storage.byEncoding : Array("null".utf8) }
            }
            for (i, result) in zip(missed, try send(again, remember: true).compactMap { $0 }) { results[i] = result }
        }
        return results.map(\.evaluation)
    }

    private static func batch(_ op: StaticString, _ request: Request) -> Evaluated {
        Library.call(op, request.bytes) { Library.decode(Evaluated.self, from: $0) }
    }

    private static func results(_ evaluated: Evaluated) throws -> [Evaluated?] {
        if let error = evaluated.error { throw error.error(evaluated.warnings) }
        return evaluated.results ?? []
    }

    /*
    inChunks writes items with a comma between them and sends them in chunks that end at 1 MiB or 4,096 items, so that a long batch doesn't take memory for all of it at once.

    A batch without items is sent too, for the library to check what its items would share.
    */
    private static func inChunks<S: Sequence>(of items: S, write: (inout Request, S.Element) throws -> Void, send: ([UInt8]) throws -> Void) throws {
        var chunk = Request("")
        var count = 0
        var sent = false
        for item in items {
            if count > 0 { chunk.append(",") }
            try write(&chunk, item)
            count += 1
            if count == 4096 || chunk.bytes.count >= 1 << 20 {
                try send(chunk.bytes)
                (chunk, count, sent) = (Request(""), 0, true)
            }
        }
        if count > 0 || !sent { try send(chunk.bytes) }
    }
}

extension CompiledPredicate: Hashable {
    public static func == (a: CompiledPredicate, b: CompiledPredicate) -> Bool {
        switch (a.storage.built, b.storage.built) {
        case (nil, nil): a.storage.key == b.storage.key
        case (let x?, let y?): x.release == y.release && x.tree == y.tree
        default: false
        }
    }

    public func hash(into hasher: inout Hasher) {
        if let built = storage.built { hasher.combine(built.tree) } else { hasher.combine(storage.key) }
    }
}

extension CompiledPredicate: CustomStringConvertible {
    /// The ``predicateFormat``, as on a Mac. A predicate whose text is too long to give says so.
    public var description: String {
        let answer = formatted
        return answer.format ?? "\(answer.error!.error(answer.warnings))"
    }
}

/// A predicate is coded as one string, its ``json``.
extension CompiledPredicate: Codable {
    public init(from decoder: any Decoder) throws { try self.init(json: try decoder.singleValueContainer().decode(String.self)) }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encode(json)
    }
}
