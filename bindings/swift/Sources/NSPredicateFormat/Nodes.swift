import Foundation

/*
Tree is a node and the nodes in it, which all of the types of CompiledPredicate's nodes are around, and which goes by the table in View.swift.

It never changes, so threads can share it, and one can be in many places. Everything that goes through a tree does it without recursion, or a deep one would overflow the stack.
*/
final class Tree: @unchecked Sendable {
    enum Part {
        case none
        case tree(Tree)
        case trees([Tree])
        case number(UInt)
        case text(String)
        case boolean(Bool)
        case constant(CompiledPredicate.Constant)
    }

    let kind: Kind
    // emptied when the tree is released, and never otherwise
    private var parts: [Part]
    /// The hash of spec/foundation/wire.md. Every node has the hashes of its own nodes in it, so it is worked out here once.
    let hash: UInt64
    /// What Apple's classes were given for this where the library has nothing for it, on Linux and Windows. It is nil for any other node.
    private(set) var given: Given?
    // The text-differs that came with the view that this was read from, and that a predicate which is made with it has too. It is set before the tree is shared, and isn't a part of what the node is.
    private(set) var differs: [CompiledPredicate.Warning] = []
    /// Why the library can't evaluate this, for one with something in it that it has nothing for.
    let problem: String?
    /// Whether this has a constant in it that the library gets as an object to compare.
    let hasObjects: Bool
    /// Whether Apple's classes were given something in this that the library has otherwise.
    let hasGiven: Bool
    /// How high this is, which is never less than the library counts.
    let height: Int

    init(_ kind: Kind, _ parts: [Part], given: Given? = nil) {
        self.kind = kind
        self.parts = parts
        self.given = given
        var (problem, hasObjects, hasGiven, height) = (given?.problem, given?.isObject == true, given != nil, 0)
        var hash = FNV1a()
        hash.add(byte: kind.rawValue)
        // the class of a function isn't compared
        for part in kind == .function ? parts.prefix(3) : parts[...] {
            switch part {
            case .none: hash.add(number: 0)
            case .tree(let tree):
                hash.add(number: tree.hash)
                (problem, hasObjects, hasGiven, height) = (problem ?? tree.problem, hasObjects || tree.hasObjects, hasGiven || tree.hasGiven, max(height, tree.height))
            case .trees(let trees):
                hash.add(number: UInt64(trees.count))
                for tree in trees {
                    hash.add(number: tree.hash)
                    (problem, hasObjects, hasGiven, height) = (problem ?? tree.problem, hasObjects || tree.hasObjects, hasGiven || tree.hasGiven, max(height, tree.height))
                }
            case .number(let number): hash.add(number: UInt64(number))
            case .text(let text):
                hash.add(bytes: text.utf8)
                // each key of a path is a level
                if kind == .keyPath { height = text.utf8.count { $0 == UInt8(ascii: ".") } }
            case .boolean(let boolean): hash.add(byte: boolean ? 1 : 0)
            case .constant(let constant): hash.add(constant)
            }
        }
        if let object = given?.compared { hash.add(number: UInt64(truncatingIfNeeded: object.hash)) }
        self.hash = hash.value
        // NSPredicate reads the first of a NOT, and the library takes only one
        if kind == .compound, case .trees(let trees) = parts[1], trees.count > 1, case .number(0) = parts[0] { problem = problem ?? "a NOT of more than one" }
        (self.problem, self.hasObjects, self.hasGiven) = (problem, hasObjects, hasGiven)
        self.height = height + kind.levels
    }

    /// A function, or a method of the operand. NSPredicate writes a valueForKeyPath: that is made this way as a FUNCTION, and the key path of a format, which has no class here, as one.
    convenience init(function name: String, of operand: Tree?, _ arguments: [Tree]) {
        let isKeyPath = operand != nil && name == "valueForKeyPath:"
        self.init(.function, [.text(name), operand.map(Part.tree) ?? Part.none, .trees(arguments)] + (isKeyPath ? [.text("NSFunctionExpression")] : []))
    }

    // Takes apart whatever only this tree still holds. A release within a release would use more of the stack at every level.
    deinit {
        var left: [Tree] = []
        moveNodes(to: &left)
        while var tree = left.popLast() {
            if isKnownUniquelyReferenced(&tree) { tree.moveNodes(to: &left) }
        }
        if given != nil {
            Release.later {
                defer { given = nil }
                return [given!]
            }
        }
    }

    private func moveNodes(to left: inout [Tree]) {
        for part in parts {
            switch part {
            case .tree(let tree): left.append(tree)
            case .trees(let trees): left += trees
            default: break
            }
        }
        parts = []
    }

    /// The fields of this, for another node of the same kind.
    var fields: [Part] { parts }

    // What a field has. The types in View.swift know what is where.
    func childIfAny(_ i: Int) -> Tree? { if case .tree(let tree) = parts[i] { tree } else { nil } }
    func child(_ i: Int) -> Tree { childIfAny(i)! }
    func children(_ i: Int) -> [Tree] { if case .trees(let trees) = parts[i] { trees } else { fatalError("no nodes") } }
    func number(_ i: Int) -> UInt { if case .number(let number) = parts[i] { number } else { fatalError("no number") } }
    func text(_ i: Int) -> String { if case .text(let text) = parts[i] { text } else { fatalError("no text") } }
    func boolean(_ i: Int) -> Bool { if case .boolean(let boolean) = parts[i] { boolean } else { fatalError("no boolean") } }
    func constant(_ i: Int) -> CompiledPredicate.Constant { if case .constant(let constant) = parts[i] { constant } else { fatalError("no constant") } }

    // Every node in this one, in the order of a view.
    var nodes: [Tree] {
        parts.flatMap { part -> [Tree] in
            switch part {
            case .tree(let tree): [tree]
            case .trees(let trees): trees
            default: []
            }
        }
    }
}

/// What Apple's classes were given for a node, on Linux and Windows: a constant that the library has as another type or not at all, or a predicate that evaluates itself.
final class Given {
    let value: Any
    let problem: String?
    /// Whether it is a constant that the library can't read, or has one in it, and gets as an object to compare.
    let isObject: Bool
    /// What the node is compared by, if that isn't what the library has.
    let compared: NSObject?

    /// hasTree is for a predicate whose node has its parts, which it is compared by then.
    init(_ value: Any, problem: String? = nil, isObject: Bool = false, hasTree: Bool = false) {
        (self.value, self.problem, self.isObject) = (value, problem, isObject)
        // Foundation's NSNull isn't equal to another one on Linux, so this has a text for it
        compared = hasTree ? nil : value is NSNull ? NSString(string: "NSNull") : problem != nil || isObject ? valueToCompare(value) as AnyObject as? NSObject : nil
    }
}

extension Kind {
    // The most that the library counts for one: a compound and a comparison in parentheses, a function's arguments, and a subquery.
    fileprivate var levels: Int {
        switch self {
        case .subquery: 5
        case .function: 4
        case .aggregate, .conditional: 3
        case .compound, .comparison, .unionSet, .intersectSet, .minusSet: 2
        default: 1
        }
    }
}

extension Tree: Hashable {
    /// Whether two nodes are the same (spec/foundation/wire.md, "Equality and hashes of nodes"). A pair is compared once however often it is there, or two that have each of their nodes twice would take forever.
    static func == (a: Tree, b: Tree) -> Bool {
        struct Pair: Hashable { let a, b: ObjectIdentifier }
        var seen: Set<Pair> = []
        var left = [(a, b)]
        while let (a, b) = left.popLast() {
            if a === b { continue }
            guard a.hash == b.hash, a.kind == b.kind else { return false }
            switch (a.given?.compared, b.given?.compared) {
            case (nil, nil): break
            case (let x?, let y?) where x.isEqual(y): continue
            default: return false
            }
            if !seen.insert(Pair(a: ObjectIdentifier(a), b: ObjectIdentifier(b))).inserted { continue }
            for (x, y) in zip(a.parts, b.parts) {
                switch (x, y) {
                case (.none, .none): continue
                case (.tree(let x), .tree(let y)): left.append((x, y))
                case (.trees(let x), .trees(let y)):
                    if x.count != y.count { return false }
                    left += zip(x, y)
                case (.number(let x), .number(let y)): if x != y { return false }
                case (.text(let x), .text(let y)): if !sameText(x, y) { return false }
                case (.boolean(let x), .boolean(let y)): if x != y { return false }
                case (.constant(let x), .constant(let y)): if x != y { return false }
                default: return false
                }
            }
        }
        return true
    }

    func hash(into hasher: inout Hasher) { hasher.combine(hash) }
}

// Views (spec/foundation/wire.md, "Views")
extension Tree {
    // Every node of this, once for one that is in many places.
    var all: [Tree] {
        var seen: Set<ObjectIdentifier> = []
        var found: [Tree] = [], left = [self]
        while let tree = left.popLast() {
            if !seen.insert(ObjectIdentifier(tree)).inserted { continue }
            found.append(tree)
            left += tree.nodes
        }
        return found
    }

    /// Gives every node what was said of the text of what this is a view of, since a view doesn't show which of them it is about.
    func mark(differs warnings: [CompiledPredicate.Warning]) {
        if warnings.isEmpty { return }
        for tree in all { tree.differs += warnings.filter { !tree.differs.contains($0) } }
    }

    /// The constants in this.
    var constants: [Tree] { all.filter { $0.kind == .constantValue } }

    /// This, which is new and has no nodes in it, with these.
    func marked(differs warnings: [CompiledPredicate.Warning]) -> Tree {
        differs = warnings
        return self
    }

    /// The constant of a field, with the text-differs of the node, so that a node that is made with it has them.
    func readConstant(_ i: Int) -> CompiledPredicate.Constant {
        var constant = constant(i)
        constant.differs = differs
        return constant
    }

    /// The text-differs of everything in this.
    var differences: [CompiledPredicate.Warning] {
        var seen: Set<CompiledPredicate.Warning> = []
        return all.flatMap(\.differs).filter { seen.insert($0).inserted }
    }

    /// Makes a call whose answer is a view, and reads that, along with what the answer says of its text.
    static func answered(_ op: StaticString, _ request: Request) throws -> Tree {
        struct Said: Decodable { let text_warnings: [Note]? }
        return try Library.call(op, request, member: "view") { json in
            let tree = try read(&json)
            // the other members of the answer, as an object of their own
            let rest = json.rest
            if rest.first == UInt8(ascii: ",") {
                let said = Array("{".utf8) + rest.dropFirst()
                let warnings = said.withUnsafeBufferPointer { Library.decode(Said.self, from: $0) }.text_warnings
                tree.mark(differs: (warnings ?? []).map(\.warning).filter { $0.code == .textDiffers })
            }
            return tree
        }
    }

    /// NSPredicate's text of the predicate or NSExpression's of the expression, as the release has it. It is made from the view alone, so it is there for one that the library can't compile too.
    func appleText(release: String? = nil) throws -> Formatted {
        var request = Request("{\"view\":")
        request.append(try view())
        request.append(release: release)
        request.append("}")
        let answer = Library.call("predicate_format", request.bytes) { Library.decode(Formatted.self, from: $0) }
        if let error = answer.error { throw error.error(answer.warnings) }
        return answer
    }

    // The library reads no longer a view. A node that is used in many places is written in each, so one can be far longer than what it is made of.
    private static let maximumBytes = 16 << 20

    /// The view that this is the root of, as the library writes it.
    func view() throws -> [UInt8] {
        // the nodes around the present one, each with those of its own nodes, which of them is next, and the indexes of those that are written
        struct Around {
            let tree: Tree
            let nodes: [Tree]
            var next = 0
            var indexes: [Int] = []

            init(_ tree: Tree) { (self.tree, nodes) = (tree, tree.nodes) }
        }
        var out = Request("{\"nodes\":[")
        var count = 0
        var around = [Around(self)]
        while let last = around.last {
            if last.next < last.nodes.count {
                around[around.count - 1].next += 1
                around.append(Around(last.nodes[last.next]))
                continue
            }
            around.removeLast()
            if count > 0 { out.append(",") }
            last.tree.write(last.indexes, to: &out)
            guard out.bytes.count <= Self.maximumBytes else {
                throw CompiledPredicate.Error(code: .compiledTooLarge, message: "this is made of more than \(Self.maximumBytes) bytes of parts, and the library reads no more", phase: .request, position: nil, warnings: [])
            }
            if !around.isEmpty { around[around.count - 1].indexes.append(count) }
            count += 1
        }
        out.append("],\"root\":\(count - 1)}")
        return out.bytes
    }

    private func write(_ indexes: [Int], to out: inout Request) {
        var indexes = indexes[...]
        out.append("{\"\(kind.name)\":{")
        for (i, (field, part)) in zip(kind.fields, parts).enumerated() {
            out.append(i == 0 ? "\"" : ",\"")
            out.append(field.name)
            out.append("\":")
            switch part {
            case .none: out.append("null")
            case .tree: out.append(String(indexes.removeFirst()))
            case .trees(let trees):
                out.append("[" + indexes.prefix(trees.count).map(String.init).joined(separator: ",") + "]")
                indexes.removeFirst(trees.count)
            case .number(let number): out.append(String(number))
            case .text(let text): out.append(string: text)
            case .boolean(let boolean): out.append(boolean ? "true" : "false")
            case .constant(let constant): out.append(constant: constant)
            }
        }
        out.append("}}")
    }

    /// Reads a view, and throws for one that isn't: a node that has itself or a later one in it, one with two parents, or one of the wrong kind.
    static func read(_ json: inout JSONReader) throws -> Tree {
        // the nodes without a parent so far, by their index
        var made: [Tree?] = []

        func node(_ json: inout JSONReader, predicate: Bool) throws -> Tree {
            let index = try json.number(Int.self)
            guard made.indices.contains(index), let tree = made[index], tree.kind.isPredicate == predicate else { throw json.invalid("the index of a node that can't be here, before") }
            made[index] = nil
            return tree
        }
        func nodes(_ json: inout JSONReader, predicate: Bool) throws -> Part {
            try json.expect("[")
            if json.take("]") { return .trees([]) }
            var trees: [Tree] = []
            repeat { trees.append(try node(&json, predicate: predicate)) } while json.take(",")
            try json.expect("]")
            return .trees(trees)
        }

        try json.expect("{\"nodes\":[")
        repeat {
            try json.expect("{")
            let name = try json.string()
            guard let kind = kinds[name] else { throw json.invalid("an unknown kind of node before") }
            try json.expect(":{")
            var parts: [Part] = []
            for (i, field) in kind.fields.enumerated() {
                let name = (i == 0 ? "\"" : ",\"") + field.name + "\":"
                if field.type == .optionalText, !json.take(name) { continue }
                if field.type != .optionalText { try json.expect(name) }
                switch field.type {
                case .optionalExpression where json.take("null"): parts.append(.none)
                case .expression, .optionalExpression: parts.append(.tree(try node(&json, predicate: false)))
                case .predicate: parts.append(.tree(try node(&json, predicate: true)))
                case .expressions: parts.append(try nodes(&json, predicate: false))
                case .predicates: parts.append(try nodes(&json, predicate: true))
                case .number: parts.append(.number(try json.number(UInt.self)))
                case .text, .optionalText: parts.append(.text(try json.string()))
                case .boolean:
                    let isTrue = json.take("true")
                    if !isTrue { try json.expect("false") }
                    parts.append(.boolean(isTrue))
                case .value: parts.append(.constant(try json.constant()))
                }
            }
            try json.expect("}}")
            made.append(Tree(kind, parts))
        } while json.take(",")
        try json.expect("],\"root\":")
        guard try json.number(Int.self) == made.count - 1, let root = made.removeLast(), made.allSatisfy({ $0 == nil }) else { throw json.invalid("nodes that aren't in the root, or a root that isn't last,") }
        try json.expect("}")
        return root
    }

    private static let kinds = Dictionary(uniqueKeysWithValues: Kind.allCases.map { ($0.name, $0) })
}

extension Tree {
    /// Works out something for the tree from what it is for each of its nodes, once for a node that is in many places. Where early has it already, the nodes in there aren't looked at.
    func fold<T>(early: (Tree) -> T?, _ combine: (Tree, [T]) -> T) -> T {
        var made: [ObjectIdentifier: T] = [:]
        var left = [self]
        while let tree = left.last {
            let id = ObjectIdentifier(tree)
            if made[id] != nil {
                left.removeLast()
                continue
            }
            if let value = early(tree) {
                made[id] = value
                left.removeLast()
                continue
            }
            let nodes = tree.nodes
            let missing = nodes.filter { made[ObjectIdentifier($0)] == nil }
            if missing.isEmpty {
                made[id] = combine(tree, nodes.map { made[ObjectIdentifier($0)]! })
                left.removeLast()
            } else {
                left += missing
            }
        }
        return made[ObjectIdentifier(self)]!
    }

    /// The same node with these in it, in the order of nodes.
    func with(_ nodes: [Tree]) -> Tree {
        if zip(nodes, self.nodes).allSatisfy({ $0 === $1 }) { return self }
        var nodes = nodes[...]
        return Tree(kind, parts.map { part in
            switch part {
            case .tree: return .tree(nodes.removeFirst())
            case .trees(let trees):
                defer { nodes.removeFirst(trees.count) }
                return .trees(Array(nodes.prefix(trees.count)))
            default: return part
            }
        })
    }

    /// The tree as NSPredicate's `isEqual:` sees it: a number is only its value, and the collection of a subquery doesn't count.
    var asApple: Tree {
        fold(early: { $0.kind == .constantValue ? Tree(.constantValue, [.constant($0.constant(0).asApple)], given: $0.given) : nil }) { tree, nodes in
            tree.with(tree.kind == .subquery ? [Tree(.evaluatedObject, [])] + nodes.dropFirst() : nodes)
        }
    }

    // the operators that ask whether two values are equal
    private static let equalities = [CompiledPredicate.Comparison.Operator.equalTo, .notEqualTo, .in, .contains].map(\.rawValue)

    private static let withoutOrder = equalities + [CompiledPredicate.Comparison.Operator.like, .matches, .beginsWith, .endsWith].map(\.rawValue)

    // Whether this is a number of items, which isn't one of the values it is read from.
    private var isCount: Bool { (kind == .keyPath ? text(0) : kind == .unnamed ? text(2) : "").split(separator: ".").last == "@count" }

    // Where the values of one side of a comparison can come from.
    private struct Sources: OptionSet {
        let rawValue: Int
        static let object = Sources(rawValue: 1), variables = Sources(rawValue: 2), constants = Sources(rawValue: 4)
    }

    // What the variable of each subquery can stand for, which is what is in its collection. Another variable can have the same name.
    private func sourcesOfSubqueries(_ constants: Set<String>) -> [String: Sources] {
        let subqueries = all.filter { $0.kind == .subquery }.map { (name: $0.text(1), collection: $0.child(0).all) }
        var sources: [String: Sources] = [:]
        for (name, collection) in subqueries {
            sources[name, default: .variables].formUnion(collection.contains { [.evaluatedObject, .keyPath].contains($0.kind) } ? .object : [])
            if collection.contains(where: { $0.kind == .variable && constants.contains($0.text(0)) }) { sources[name]!.insert(.constants) }
        }
        // the collection can have the variable of another one in it
        var isDone = subqueries.count < 2
        while !isDone {
            isDone = true
            for (name, collection) in subqueries {
                let more = collection.reduce(into: sources[name]!) { if $1.kind == .variable { $0.formUnion(sources[$1.text(0)] ?? []) } }
                if more != sources[name] { (sources[name], isDone) = (more, false) }
            }
        }
        return sources
    }

    /// The keys that this names where a function takes a path, or nil if they are only known during the evaluation.
    var path: String? { kind == .constantValue && given == nil ? constant(0).value as? String : kind == .unnamed && number(1) == 10 ? text(2) : nil }

    /// Whether this is a place in a list where it is a subscript, and not a key that is only known during the evaluation.
    var isPlace: Bool { kind == .constantValue || kind == .unnamed && number(1) != 12 || kind == .function && childIfAny(1) == nil && Self.numeric.contains(text(0)) }

    /// Whether this is NSPredicate's own function of that name, with so many arguments. One with an operand is a method of that, whatever its name.
    func isOwn(_ name: String, _ count: Int) -> Bool { kind == .function && text(0) == name && childIfAny(1) == nil && children(2).count == count }

    private static let numeric: Set = [
        "add:to:", "from:subtract:", "multiply:by:", "divide:by:", "modulus:by:", "raise:toPower:", "bitwiseAnd:with:", "bitwiseOr:with:", "bitwiseXor:with:", "leftshift:by:", "rightshift:by:", "onesComplement:", "count:",
    ]

    /// Which of the caller's values this can read.
    var reads: Reads { reads(constants: []) }

    /// The same for one with constants of those names, which are variables in it.
    func reads(constants: Set<String>) -> Reads {
        var ofSubqueries: [String: Sources]?
        func sources(_ side: Tree, _ reads: Reads) -> Sources {
            if side.isCount { return [] }
            let known = ofSubqueries ?? sourcesOfSubqueries(constants)
            ofSubqueries = known
            return reads.variables.reduce(into: reads.wholeObject || !reads.keys.isEmpty ? .object : []) { $0.formUnion(known[$1] ?? (constants.contains($1) ? .constants : .variables)) }
        }
        // Puts down that some values are compared with others.
        func compare(_ left: Sources, _ right: Sources, _ reads: inout Reads) {
            for kind in [Sources.object, .variables, .constants] where left.contains(kind) && right.contains(kind) { reads.compares.insert(Reads.Compared(rawValue: kind.rawValue)) }
            if left.contains(.object) && right.contains(.variables) || left.contains(.variables) && right.contains(.object) { reads.compares.insert(.both) }
            if left.contains(.constants) && !right.isDisjoint(with: [.object, .variables]) || right.contains(.constants) && !left.isDisjoint(with: [.object, .variables]) { reads.compares.insert(.withConstants) }
        }
        return fold(early: { $0.kind == .constantValue ? Reads() : nil }) { tree, nodes in
            var reads = nodes.first ?? Reads()
            // a function may, and @max and @min do
            reads.isOrdered = reads.isOrdered || tree.kind == .function || tree.kind == .keyPath && tree.text(0).contains("@m") || tree.kind == .unnamed || tree.kind == .comparison && !Self.withoutOrder.contains(tree.number(3))
            for (i, other) in nodes.enumerated().dropFirst() {
                var other = other
                // the variable of a subquery is another one in its predicate
                if tree.kind == .subquery, i == 1 { other.variables.remove(tree.text(1)) }
                reads.formUnion(other)
            }
            switch tree.kind {
            case .evaluatedObject: reads.wholeObject = true
            case .variable: reads.variables.insert(tree.text(0))
            case .keyPath:
                // a dictionary is asked for the whole path first, and an operator such as @count takes all of it
                let path = tree.text(0)
                reads.names.formUnion(path.split(separator: ".").map(String.init))
                guard let first = path.split(separator: ".", omittingEmptySubsequences: false).first, !first.isEmpty, !first.hasPrefix("@") else {
                    reads.wholeObject = true
                    break
                }
                reads.keys.formUnion([path, String(first)])
                if path.contains("@distinct") { compare(.object, .object, &reads) }
            case .unnamed where tree.number(1) == 12:
                // all that is here of what is assigned is its text, so every word in it can be a key
                let text = tree.text(2)
                reads.names.formUnion(text.split { !($0.isLetter || $0.isNumber || $0 == "_") }.map(String.init) + ["description"])
                reads.variables.formUnion(text.split(separator: "$", omittingEmptySubsequences: false).dropFirst().map { String($0.prefix { $0.isLetter || $0.isNumber || $0 == "_" }) })
                (reads.assigns, reads.wholeObject, reads.compares) = (true, true, [.object, .variables, .constants, .both, .withConstants])
            case .unnamed: reads.names.formUnion(tree.text(2).split(separator: ".").map(String.init))
            case .function where tree.text(0) == "castObject:toType:": reads.names.insert("description")
            case .function where tree.text(0).hasPrefix("valueForKey"):
                for case let key as String in tree.children(2).filter({ $0.kind == .constantValue }).map({ $0.constant(0).value }) { reads.names.formUnion(key.split(separator: ".").map(String.init)) }
                // a path that is only known later can have it too
                if let operand = tree.childIfAny(1), tree.children(2).contains(where: { $0.path?.contains("@distinct") ?? true }) {
                    let items = sources(operand, nodes[0])
                    compare(items, items, &reads)
                }
            case .function where tree.isOwn("objectFrom:withIndex:", 2):
                // a set is asked for an item that is equal to it
                compare(sources(tree.children(2)[0], nodes[0]), sources(tree.children(2)[1], nodes[1]), &reads)
            case .unionSet, .intersectSet, .minusSet:
                let items = sources(tree.child(0), nodes[0]).union(sources(tree.child(1), nodes[1]))
                compare(items, items, &reads)
            case .comparison where Self.equalities.contains(tree.number(3)):
                compare(sources(tree.child(0), nodes[0]), sources(tree.child(1), nodes[1]), &reads)
            default: break
            }
            return reads
        }
    }

    /// The tree with these in place of the variables of those names, as they are.
    func replacing(_ values: [String: Tree]) -> Tree {
        if values.isEmpty { return self }
        return fold(early: { tree in
            if tree.kind == .variable { return values[tree.text(0)] }
            guard tree.kind == .subquery, values[tree.text(1)] != nil else { return nil }
            // the variable of a subquery is another one in its predicate
            var inside = values
            inside[tree.text(1)] = nil
            return tree.with([tree.child(0).replacing(values), tree.child(2).replacing(inside)])
        }) { $0.with($1) }
    }
}

extension Tree {
    /// The tree with a variable in the place of each constant that the library gets as an object, and their values by the names of those variables. No other variable in it has such a name.
    var withoutObjects: (tree: Tree, values: [String: Any]) {
        if !hasObjects { return (self, [:]) }
        let names = all.compactMap { $0.kind == .variable ? $0.text(0) : $0.kind == .subquery ? $0.text(1) : nil }
        var name = "object_"
        while names.contains(where: { $0.hasPrefix(name) }) { name += "_" }
        var values: [String: Any] = [:]
        let tree = fold(early: { $0.hasObjects ? nil : $0 }) { tree, nodes in
            guard let given = tree.given, given.isObject else { return tree.with(nodes) }
            values["\(name)\(values.count)"] = given.value
            return Tree(.variable, [.text("\(name)\(values.count - 1)")])
        }
        return (tree, values)
    }

    /// Whether an expression with the value nil has an NSNull that the library can't tell from a nil, since it is a constant or the evaluated object itself. Any key of an NSNull is that NSNull. It is nil for a TERNARY where it could be either.
    func isNSNull(_ object: Any?) -> Bool? {
        var tree = self
        while tree.kind == .function {
            let arguments = tree.children(2), operand = tree.childIfAny(1)
            switch (tree.text(0), operand, arguments.count) {
            case ("noindex:", nil, 1): tree = arguments[0]
            // a CAST to nil, which gives what it is given
            case ("castObject:toType:", nil, 2) where arguments[1].kind == .constantValue && arguments[1].constant(0).value == nil: tree = arguments[0]
            case ("valueForKeyPath:", let operand?, 1): tree = operand
            default: return false
            }
        }
        if tree.kind == .conditional {
            // one that is a constant with a value isn't it
            let sides = [tree.child(1), tree.child(2)].filter { $0.kind != .constantValue || $0.given != nil || $0.constant(0).value == nil }.map { $0.isNSNull(object) }
            return sides.allSatisfy { $0 == sides[0] } ? sides.first ?? false : nil
        }
        return tree.kind == .constantValue ? tree.given?.value is NSNull : (tree.kind == .evaluatedObject || tree.kind == .keyPath) && object is NSNull
    }
}

/// Which of the caller's values a predicate can read. What it can't is nothing to it, so a value of any type can be there.
struct Reads {
    var wholeObject = false
    // the keys of the object itself, and not of what is in it
    var keys: Set<String> = []
    var variables: Set<String> = []
    // every key that is read of anything, and description, which a CAST to NSString reads
    var names: Set<String> = []

    /// Which values are asked whether they are equal: those of the object with each other, those of the variables with each other, the constants with each other, those of the object with those of the variables, and any of these two with the constants.
    struct Compared: OptionSet {
        let rawValue: Int
        static let object = Compared(rawValue: 1), variables = Compared(rawValue: 2), constants = Compared(rawValue: 4), both = Compared(rawValue: 8), withConstants = Compared(rawValue: 16)
    }

    var compares: Compared = []
    /// Whether something may ask which of two values comes first.
    var isOrdered = false
    /// Whether there is a `:=` in it. A view has only its text, so what that reads isn't known, nor what is read of its variable.
    var assigns = false

    mutating func formUnion(_ other: Reads) {
        assigns = assigns || other.assigns
        compares.formUnion(other.compares)
        isOrdered = isOrdered || other.isOrdered
        names.formUnion(other.names)
        wholeObject = wholeObject || other.wholeObject
        keys.formUnion(other.keys)
        variables.formUnion(other.variables)
    }
}

/// Releases objects one after the other. One that is released has others to release, and a release within a release would use more of the stack at every level, so those wait here until it is done.
enum Release {
    private final class Waiting { var objects: [AnyObject] = [] }

    /// Takes the objects from a closure, since a variable of the caller would still have them when they are released here.
    static func later(_ take: () -> [AnyObject]) {
        let ours = Thread.current.threadDictionary
        if let waiting = ours["NSPredicateFormat.Release"] as? Waiting {
            waiting.objects += take()
            return
        }
        let waiting = Waiting()
        waiting.objects += take()
        ours["NSPredicateFormat.Release"] = waiting
        while waiting.objects.popLast() != nil {}
        ours["NSPredicateFormat.Release"] = nil
    }
}

extension Tree: CustomStringConvertible {
    /// The kinds and what they hold, such as `comparison(keyPath("a"), constantValue(1), 0, 4, 0)`. A large one is cut off.
    var description: String {
        enum Piece {
            case text(String)
            case tree(Tree)
        }
        func listed(_ pieces: [Piece]) -> [Piece] { pieces.enumerated().flatMap { $0 == 0 ? [$1] : [.text(", "), $1] } }

        var out = ""
        var left: [Piece] = [.tree(self)]
        while let piece = left.popLast() {
            guard case .tree(let tree) = piece else {
                if case .text(let text) = piece { out += text }
                continue
            }
            if out.utf8.count > 10_000 { return out + "..." }
            out += "\(tree.kind)"
            if tree.parts.isEmpty { continue }
            let pieces = tree.parts.map { part -> [Piece] in
                switch part {
                case .none: [.text("nil")]
                case .tree(let tree): [.tree(tree)]
                case .trees(let trees): [.text("[")] + listed(trees.map(Piece.tree)) + [.text("]")]
                case .number(let number): [.text(String(number))]
                case .text(let text): [.text(String(reflecting: text))]
                case .boolean(let boolean): [.text(String(boolean))]
                case .constant(let constant): [.text(tree.given.map { written($0.value, asApple: false) } ?? constant.description)]
                }
            }
            let inside = pieces.enumerated().flatMap { $0 == 0 ? $1 : [.text(", ")] + $1 }
            left += ([.text("(")] + inside + [.text(")")]).reversed()
        }
        return out
    }
}

/// Two are equal if they are of the same kind and everything in them is equal, which is stricter than `isEqual:`. The constants 1, 1.0 and true are three different ones.
extension CompiledPredicate.Node: Hashable, CustomStringConvertible {
    public static func == (a: Self, b: Self) -> Bool { a.tree == b.tree }
    public func hash(into hasher: inout Hasher) { hasher.combine(tree) }
    public var description: String { tree.description }
}

/// Two are equal if they are of the same kind and everything in them is equal, which is stricter than `isEqual:`. The constants 1, 1.0 and true are three different ones.
extension CompiledPredicate.Expression: Hashable, CustomStringConvertible {
    public static func == (a: Self, b: Self) -> Bool { a.tree == b.tree }
    public func hash(into hasher: inout Hasher) { hasher.combine(tree) }
    public var description: String { tree.description }
}

// MARK: Making nodes, with the names of Apple's initializers

extension CompiledPredicate.Comparison {
    /// The options of a BETWEEN are dropped, as Apple's initializer does.
    public init(leftExpression: CompiledPredicate.Expression, rightExpression: CompiledPredicate.Expression, modifier: Modifier = .direct, type: Operator, options: Options = []) {
        tree = Tree(.comparison, [.tree(leftExpression.tree), .tree(rightExpression.tree), .number(modifier.rawValue), .number(type.rawValue), .number(type == .between ? 0 : options.rawValue)])
    }
}

extension CompiledPredicate.Compound {
    public init(type: LogicalType, subpredicates: [CompiledPredicate.Node]) { tree = Tree(.compound, [.number(type.rawValue), .trees(subpredicates.map(\.tree))]) }
    public init(andPredicateWithSubpredicates subpredicates: [CompiledPredicate.Node]) { self.init(type: .and, subpredicates: subpredicates) }
    public init(orPredicateWithSubpredicates subpredicates: [CompiledPredicate.Node]) { self.init(type: .or, subpredicates: subpredicates) }
    public init(notPredicateWithSubpredicate predicate: CompiledPredicate.Node) { self.init(type: .not, subpredicates: [predicate]) }
}

extension CompiledPredicate.Function {
    /// One of NSPredicate's own functions, by its name with colons, such as `add:to:`.
    public init(_ name: String, arguments: [CompiledPredicate.Expression]) { tree = Tree(function: name, of: nil, arguments.map(\.tree)) }

    /// A method of the operand. The one that the library knows is `valueForKeyPath:`, along with those that `FUNCTION` can call.
    public init(_ operand: CompiledPredicate.Expression, selectorName: String, arguments: [CompiledPredicate.Expression]) {
        tree = Tree(function: selectorName, of: operand.tree, arguments.map(\.tree))
    }
}

extension CompiledPredicate.UnionSet {
    public init(_ left: CompiledPredicate.Expression, with right: CompiledPredicate.Expression) { tree = Tree(.unionSet, [.tree(left.tree), .tree(right.tree)]) }
}

extension CompiledPredicate.IntersectSet {
    public init(_ left: CompiledPredicate.Expression, with right: CompiledPredicate.Expression) { tree = Tree(.intersectSet, [.tree(left.tree), .tree(right.tree)]) }
}

extension CompiledPredicate.MinusSet {
    public init(_ left: CompiledPredicate.Expression, with right: CompiledPredicate.Expression) { tree = Tree(.minusSet, [.tree(left.tree), .tree(right.tree)]) }
}

extension CompiledPredicate.Subquery {
    public init(_ collection: CompiledPredicate.Expression, usingIteratorVariable variable: String, predicate: CompiledPredicate.Node) {
        tree = Tree(.subquery, [.tree(collection.tree), .text(variable), .tree(predicate.tree)])
    }
}

extension CompiledPredicate.Aggregate: ExpressibleByArrayLiteral {
    public init(_ expressions: [CompiledPredicate.Expression]) { tree = Tree(.aggregate, [.trees(expressions.map(\.tree))]) }
    public init(arrayLiteral expressions: CompiledPredicate.Expression...) { self.init(expressions) }
}

extension CompiledPredicate.Conditional {
    public init(_ predicate: CompiledPredicate.Node, trueExpression: CompiledPredicate.Expression, falseExpression: CompiledPredicate.Expression) {
        tree = Tree(.conditional, [.tree(predicate.tree), .tree(trueExpression.tree), .tree(falseExpression.tree)])
    }
}

// MARK: Expressions on their own

extension CompiledPredicate.Expression {
    /// `expressionWithFormat:`, with arguments and a release as for a predicate.
    public init(format: String, _ arguments: Any?..., release: String? = nil) throws { try self.init(format: format, argumentArray: arguments, release: release) }

    /// `expressionWithFormat:argumentArray:`.
    public init(format: String, argumentArray: [Any?], release: String? = nil) throws {
        self.init(tree: try Tree.answered("expression", try Request(format: format, arguments: argumentArray, release: release)))
    }

    public var expressionType: ExpressionType {
        if case .unnamed(_, let type, _) = self { return type }
        return ExpressionType(rawValue: UInt(tree.kind.rawValue))
    }

    /// `expressionValueWithObject:context:`, where the context is the values of the variables. It throws where NSExpression would raise an exception.
    ///
    /// The value is an `Int`, a `Double`, a `String` and so on, or nil, and a set is a `Set<AnyHashable>`. An expression has no release of its own, so if you made it for one, give the same one here. `now` is what `now()` returns, and `random` is the seed of random numbers.
    public func expressionValue(with object: Any?, context: [String: Any?] = [:], now: Date? = nil, random: UInt64? = nil, release: String? = nil) throws -> Any? {
        try Library.call("expression_value", request(object, context, now, release, random: random), member: "value") { try $0.constant() }.value
    }

    /// The value for Apple's classes on Linux and Windows, which can have objects in it that the library can't read, and whether it is an NSNull where it is null.
    func appleValue(with object: Any?, context: [String: Any?], constants: ObjectConstants? = nil, readings: Kept<Readings>? = nil) throws -> (value: CompiledPredicate.Constant, isNSNull: Bool, object: (Int) -> Any, read: [[String: Any?]]) {
        let request = try request(object, context, taking: .objectsToGiveBack, constants, readings)
        // what the library keeps has to be there until it has answered
        defer { withExtendedLifetime(request) {} }
        let objects = request.objects ?? request.constants?.objects
        do {
            let answer = try Library.call("expression_value", request, member: "value") { (value: try $0.constant(), isNSNull: $0.take(",\"null\":\"NSNull\""), object: { objects!.object(at: $0) } as (Int) -> Any, read: request.read) }
            // a key path is read again to find out
            if tree.kind != .keyPath, !answer.isNSNull, case .null = answer.value.tokens[0], let null = request.nullOfValue { throw Request.nullOfKey(null.key, null.type) }
            return answer
        } catch let e as CompiledPredicate.Error { throw request.reason(for: e) }
    }

    private func request(_ object: Any?, _ context: [String: Any?], _ now: Date? = nil, _ release: String? = nil, taking: Request.Taking = .nothing, _ constants: ObjectConstants? = nil, _ readings: Kept<Readings>? = nil, random: UInt64? = nil) throws -> Request {
        var request = Request("{\"view\":", taking: taking)
        request.append(try tree.view())
        if let constants { try request.append(object: object, variables: context, constants: constants) } else {
            // one that isn't kept is as good as new each time
            let again = readings?.getAgain { Readings(tree) }
            if again != nil || tree.hasGiven || !request.append(short: object, variables: context) { try request.append(object: object, variables: context, readings: again ?? readings?.get { Readings(tree) } ?? Readings(tree)) }
        }
        try request.append(now: now)
        request.append(random: random)
        request.append(release: release)
        request.append("}")
        return request
    }
}
