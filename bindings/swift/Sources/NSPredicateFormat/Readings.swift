/*
Reading is what a predicate reads of one value: which of its keys, what it reads of each of those in turn, and whether it needs the whole value. The library gets no more than that, so an evaluation costs what it reads and not what the object has, and what isn't read can be anything.

A list has the reading of its items. Once made nothing changes it, so threads can share it.
*/
final class Reading: @unchecked Sendable {
    enum Use: Int, Comparable {
        /// nothing, other than how many things are in it where that is counted
        case none
        /// only the keys that are named, or with none of them whether it is there at all
        case keys
        /// all of it, to compare or to give back. An object of the program's own is compared and given back as the object that it is, so its keys aren't a part of this.
        case value
        /// all of it with every key of every object in it, where only the evaluation finds out which key is read
        case everything

        static func < (a: Use, b: Use) -> Bool { a.rawValue < b.rawValue }
    }

    final class Member: Sendable {
        let name: String
        /// The name as it is written before a value.
        let text: [UInt8]
        /// Whether a Swift string that is equal to the name has the same characters. "é" can be written in two ways that are equal in Swift and different keys to NSPredicate, and U+212A is equal to K.
        let isPlain: Bool
        /// Whether this is the rest of a path, such as b.c in a.b.c, which only a dictionary can have as one key.
        let isPath: Bool
        let reading: Reading

        init(_ name: String, _ reading: Reading, isPath: Bool) {
            var text = Request("")
            text.append(string: name)
            text.append(":")
            (self.name, self.text, self.reading, self.isPath) = (name, text.bytes, reading, isPath)
            isPlain = name.utf8.allSatisfy { $0 < 0x80 && !"K;`".utf8.contains($0) }
        }
    }

    private(set) var use: Use
    /// What something asks how many things are in it, which says nothing of what those are.
    enum Count: Int {
        case none
        /// this value
        case itself
        /// an item of it, or an item of one of those, such as the first list in ``(lists)[0].@count``. The items have the same reading, so which of them it is isn't known here.
        case items
    }

    private(set) var counts = Count.none
    /// Whether something counts or adds what is in this. In what the items of a set have under a key, equal ones count once, so it matters what they are.
    private(set) var isGathered = false
    /// Whether an item is asked for by what it is, as s[3] does of a set.
    private(set) var isSearched = false
    /*
    From how many lists on an NSOrderedSet here, or in what is here, ends in a message. The library has an array for one, which mostly has another answer than on a Mac: it is equal to an array, and what its items have under a key has equal ones twice and has a nil for a key that isn't there. So this is what everything that reads a value leaves, except for the few that say an array has the same answer (isRight).

    The lists are those that a value is in, on the way from the object or the variable to it. A SUBQUERY goes through one, and team.steps does if team is a list.
    */
    private(set) var refusesOrderedSets: Int
    /// In how many lists a value here is that has a subscript which only the evaluation finds out. That can be any key of a dictionary, so all of one is read, and it is a place in a list. An object of the program's own has no subscripts.
    private(set) var picks: Set<Int> = []
    /// The same for a subscript that is no string. In a dictionary with keys of other kinds that can be one of them, and the library has no such keys.
    private(set) var numbers: Set<Int> = []
    /// Whether a set is made of the items of this, or of this and others, as UNION does with two lists. So it is written like an item of a set, or two that are different could be one there.
    private(set) var makesSet = false
    /// Whether the value of an expression can be this.
    private(set) var isValue = false
    /// Whether it matters if this is an NSNull or nil, other than in a set.
    private(set) var tellsNull = false
    // what this is a key of
    private weak var parent: Reading?
    private(set) var members: [Member] = []
    private var byName: [String: Reading] = [:]

    private let depth: Int

    init(_ use: Use = .none, depth: Int = 0) { (self.use, self.depth, refusesOrderedSets) = (use, depth, use < .value ? .max : 0) }

    static let nothing = Reading(), whole = Reading(.value), everything = Reading(.everything)

    subscript(name: String) -> Reading? { byName[name] }

    /// The member of that name. A few names are compared faster than one is hashed.
    func member(_ name: String) -> Member? {
        if members.count > 8 && byName[name] == nil { return nil }
        for member in members where member.name == name { return member }
        return nil
    }

    fileprivate var hasEverything: Bool { use == .everything || !picks.isEmpty || members.contains { !$0.isPath && $0.reading.hasEverything } }

    // MARK: Making one

    fileprivate func count(_ counts: Count) {
        if counts.rawValue > self.counts.rawValue { self.counts = counts }
        isGathered = true
    }

    fileprivate func pick(in lists: Int) {
        picks.insert(lists)
        isSearched = true
        read(as: .keys, in: lists, isRight: true)
    }

    fileprivate func number(in lists: Int) { numbers.insert(lists) }

    fileprivate func gather() { isGathered = true }

    fileprivate func search() { isSearched = true }

    fileprivate func makeSet() { makesSet = true }

    fileprivate func giveBack() {
        isValue = true
        // an NSNull has itself under any key
        parent?.giveBack()
    }

    // An NSNull has itself under any key, so it matters for what this is a key of too.
    fileprivate func tellNull() {
        var next: Reading? = self
        while let reading = next, !reading.tellsNull {
            reading.tellsNull = true
            next = reading.parent
        }
    }

    fileprivate func raise(to use: Use) {
        if use >= .value { read(as: use, in: 0) } else { self.use = max(self.use, use) }
    }

    /// The same for a value in so many lists. isRight is whether an ordered set there has a Mac's answer as an array, and ofKeys whether one has it that this is a key of the items of.
    fileprivate func read(as use: Use, in lists: Int, isRight: Bool = false, ofKeys: Bool = false) {
        self.use = max(self.use, use)
        refusesOrderedSets = min(refusesOrderedSets, isRight ? lists + 1 : lists)
        var next = parent
        while let reading = next {
            reading.refusesOrderedSets = min(reading.refusesOrderedSets, ofKeys ? lists + 1 : lists)
            next = reading.parent
        }
    }

    private func add(_ name: String, _ reading: Reading, isPath: Bool = false) -> Reading {
        if let there = byName[name] { return there }
        raise(to: .keys)
        byName[name] = reading
        members.append(Member(name, reading, isPath: isPath))
        return reading
    }

    fileprivate func key(_ name: String) -> Reading {
        if let there = byName[name] { return there }
        // as many levels as the library takes of a value, and none that this would overflow the stack with
        if depth >= 100 {
            raise(to: .everything)
            return self
        }
        let made = Reading(depth: depth + 1)
        made.parent = self
        return add(name, made)
    }

    // What is at the end of a key path and in how many lists, or nil for a number of items. What this is of says whether that is the value itself or an item of it.
    fileprivate func path(_ path: String, isItem: Bool, in lists: Int, counted: (Reading) -> Void) -> (Reading, lists: Int)? {
        // each dictionary on the way is asked for all that is left of the path, which would take too much for a long one
        if path.utf8.count > 1000 {
            raise(to: .everything)
            return (self, lists)
        }
        var reading = self, lists = lists
        var on: [(Reading, rest: Substring)] = []
        var rest = path[...]
        var isItem = isItem, isWorkedOut = false, isJoined = false
        while true {
            let end = rest.firstIndex(of: ".") ?? rest.endIndex
            let key = rest[..<end]
            if key == "@count" {
                counted(reading)
                reading.count(isItem ? .items : .itself)
                reading.read(as: .none, in: lists, isRight: true)
                on.forEach { _ = $0.add(String($1), Reading(.value), isPath: true) }
                return nil
            }
            // the others read the rest of the path from each item, and make one value of all of those
            if key.hasPrefix("@") {
                reading.read(as: .keys, in: lists, isRight: ["@sum", "@avg", "@min", "@max"].contains(key))
                reading.isGathered = true
                lists += 1
                (isItem, isWorkedOut) = (true, true)
                // @unionOfObjects and those like it leave out what is nil
                isJoined = isJoined || key.contains("nionOf")
            } else {
                if end < rest.endIndex { on.append((reading, rest)) }
                reading = reading.key(String(key))
                if isJoined { reading.tellNull() }
                isItem = false
            }
            if end == rest.endIndex { break }
            rest = rest[rest.index(after: end)...]
        }
        for (on, rest) in on where on.add(String(rest), reading, isPath: true) !== reading {
            // valueForKey: reads that as one key too
            on[String(rest)]!.raise(to: .everything)
        }
        if isWorkedOut { reading.read(as: .value, in: lists) }
        return (reading, lists)
    }

    /// This with what those have too.
    func merged(with others: [Reading]) -> Reading {
        var byName: [String: [Member]] = [:], names: [String] = []
        let all = [self] + others
        for member in all.flatMap(\.members) {
            if byName[member.name] == nil { names.append(member.name) }
            byName[member.name, default: []].append(member)
        }
        let made = Reading(all.map(\.use).max()!, depth: depth)
        made.counts = all.map(\.counts).max { $0.rawValue < $1.rawValue }!
        for one in all {
            made.picks.formUnion(one.picks)
            made.numbers.formUnion(one.numbers)
        }
        made.refusesOrderedSets = all.map(\.refusesOrderedSets).min()!
        (made.isGathered, made.isSearched) = (all.contains(where: \.isGathered), all.contains(where: \.isSearched))
        (made.makesSet, made.tellsNull) = (all.contains(where: \.makesSet), all.contains(where: \.tellsNull))
        for name in names {
            let same = byName[name]!
            _ = made.add(name, same.count == 1 ? same[0].reading : same[0].reading.merged(with: same.dropFirst().map(\.reading)), isPath: same[0].isPath)
        }
        return made
    }
}

/// What a predicate reads of the values of an evaluation.
final class Readings: Sendable {
    let reads: Reads
    let object: Reading
    /// The variables are the keys of this.
    let variables: Reading
    /// Whether something is read in full, with every key of every object in it.
    let hasEverything: Bool
    /// Whether it matters somewhere if something is an NSNull or nil. Where everything is read there is nothing that says where.
    let tellsNull: Bool
    /// What is wrong with a constant: an NSOrderedSet in it, or an NSNull to the right of UNION. Only Apple's classes have those.
    let problem: ValueError?
    /// How many expressions were gone through for this, where one that is gone through twice counts twice.
    let steps: Int

    /// The constants are variables in the tree, with these names.
    init(_ tree: Tree, constants: Set<String> = []) {
        reads = tree.reads(constants: constants)
        // the library takes nothing that is higher
        if tree.height > 256 {
            (object, variables, hasEverything, tellsNull, problem, steps) = (Reading(.everything), Reading(), true, true, nil, 0)
            reads.variables.forEach { variables.key($0).raise(to: .everything) }
            return
        }
        let reader = Reader()
        if tree.kind.isPredicate { reader.read(tree, [:]) } else {
            // the ordered set itself is given back, and nothing that was made of it
            let isItself = tree.kind == .keyPath || tree.kind == .variable
            for source in reader.sources(tree, [:]) {
                reader.use(source, .value, isRight: isItself)
                source.reading.giveBack()
            }
            // an NSNull has itself as its @count
            reader.counted.forEach { $0.giveBack() }
        }
        (object, variables) = (reader.object, reader.variables)
        if reads.assigns {
            reader.object.raise(to: .everything)
            for name in reads.variables { reader.variables.key(name).raise(to: .everything) }
        }
        tellsNull = reads.assigns || reader.tellsNull
        hasEverything = object.hasEverything || variables.hasEverything
        problem = reader.problem ?? reader.constants.values.lazy.compactMap { value, reading in
            var request = Request("", taking: .objects)
            // the library has all of a constant, so it would have an array and an ordered set of the same items as one item of a set, even where nothing reads them
            do { try request.append(value: value, reading, request.hasOrderedSetInSet(value) ? .value : reading.use, reading.counts) } catch { return error as? ValueError }
            return nil
        }.first
        steps = reader.steps
    }

    /// What several predicates read of the same values.
    init(_ all: [Readings]) {
        reads = all.reduce(into: Reads()) { $0.formUnion($1.reads) }
        (object, variables) = (Reading().merged(with: all.map(\.object)), Reading().merged(with: all.map(\.variables)))
        (hasEverything, tellsNull) = (all.contains(where: \.hasEverything), all.contains(where: \.tellsNull))
        problem = all.lazy.compactMap(\.problem).first
        steps = 0
    }
}

// Finds where each value in a tree comes from, and puts down there what is read of it.
private final class Reader {
    let object = Reading(), variables = Reading()
    /// The constants that Apple's classes have as they were given, which can be ordered sets.
    private(set) var constants: [ObjectIdentifier: (value: Any, reading: Reading)] = [:]
    private(set) var problem: ValueError?
    /// Whether something in it asks if a value is an NSNull or nil, or can.
    private(set) var tellsNull = false
    /// What has its @count read as something that the value can be, and not in a condition.
    private(set) var counted: [Reading] = []
    private(set) var steps = 0
    // how many predicates this is in
    private var predicates = 0

    private func count(_ reading: Reading) { if predicates == 0 { counted.append(reading) } }

    struct Source: Hashable {
        let reading: Reading
        /// Whether the value is an item of a list that has this reading, and not what has it itself.
        var isItem = false
        /// How many lists it is in that something goes through one item at a time, and not all of them for a key.
        var lists = 0

        var item: Source { Source(reading: reading, isItem: true, lists: lists + 1) }

        static func == (a: Source, b: Source) -> Bool { a.reading === b.reading && a.isItem == b.isItem && a.lists == b.lists }

        func hash(into hasher: inout Hasher) {
            hasher.combine(ObjectIdentifier(reading))
            hasher.combine(isItem)
            hasher.combine(lists)
        }
    }

    // The variables of the subqueries around it are the items of what those go through.
    typealias Bound = [String: [Source]]

    // Says what is read of a value.
    func use(_ source: Source, _ use: Reading.Use, isRight: Bool = false, ofKeys: Bool = false) { source.reading.read(as: use, in: source.lists, isRight: isRight, ofKeys: ofKeys) }

    func read(_ predicate: Tree, _ bound: Bound) {
        predicates += 1
        defer { predicates -= 1 }
        // compounds have any number of levels
        var left = [predicate]
        while let tree = left.popLast() {
            if tree.kind == .compound { left += tree.children(1) }
            if tree.kind != .comparison { continue }
            let sides = [tree.child(0), tree.child(1)]
            // whether something is nil says nothing of what is in it
            let type = CompiledPredicate.Comparison.Operator(rawValue: tree.number(3)), modifier = CompiledPredicate.Comparison.Modifier(rawValue: tree.number(2))
            let isEquality = type == .equalTo || type == .notEqualTo
            let asksForNil = isEquality && sides.contains { $0.kind == .constantValue && $0.given == nil && $0.constant(0).value == nil }
            // what goes through the items one by one doesn't ask what they are in, and one that is nil or there twice makes no difference to whether any is equal
            let isDirect = modifier == .direct, isAnyEqual = modifier == .any && type == .equalTo
            for source in sources(sides[0], bound) { use(source, asksForNil ? .keys : .value, isRight: !isDirect || type == .contains || asksForNil, ofKeys: isAnyEqual || isDirect && type == .contains) }
            for source in sources(sides[1], bound) { use(source, asksForNil ? .keys : .value, isRight: type == .in || asksForNil, ofKeys: isDirect && type == .in) }
        }
    }

    /// Everything that the value of an expression can be, or can have in it. A value that is worked out isn't from anywhere.
    func sources(_ tree: Tree, _ bound: Bound) -> [Source] {
        steps += 1
        func different(_ sources: [Source]) -> [Source] {
            var seen: Set<Source> = []
            return sources.filter { seen.insert($0).inserted }
        }
        func all(_ trees: [Tree]) -> [Source] { different(trees.flatMap { sources($0, bound) }) }
        switch tree.kind {
        case .constantValue:
            guard let given = tree.given, !given.isObject else { return [] }
            let reading = constants[ObjectIdentifier(tree)]?.reading ?? Reading()
            constants[ObjectIdentifier(tree)] = (given.value, reading)
            return [Source(reading: reading)]
        // ANYKEY has no value, since an evaluation that gets to it is an error
        case .unnamed, .comparison, .compound, .constant, .anyKey: return []
        case .evaluatedObject:
            object.raise(to: .keys)
            return [Source(reading: object)]
        case .variable: return bound[tree.text(0)] ?? [Source(reading: variables.key(tree.text(0)))]
        case .keyPath:
            tellsNull = tellsNull || tree.text(0).contains("nionOf")
            return object.path(tree.text(0), isItem: false, in: 0, counted: count).map { [Source(reading: $0, lists: $1)] } ?? []
        case .subquery:
            let items = sources(tree.child(0), bound)
            items.forEach {
                use($0, .none, isRight: true)
                // the array has each that is found
                $0.reading.gather()
            }
            read(tree.child(2), bound.merging([tree.text(1): items.map(\.item)]) { $1 })
            return items
        case .conditional:
            read(tree.child(0), bound)
            return all([tree.child(1), tree.child(2)])
        case .aggregate:
            let items = all(tree.children(0))
            items.forEach { use($0, .value) }
            return items
        case .unionSet, .intersectSet, .minusSet:
            // each side once, since one in the other in another would take twice as long for each
            let right = sources(tree.child(1), bound), items = different(sources(tree.child(0), bound) + right)
            items.forEach {
                use($0, .value, isRight: true)
                $0.reading.makeSet()
            }
            // with a nil on the right the left side stays as it is, and an NSNull is an error
            right.forEach { $0.reading.tellNull() }
            tellsNull = true
            if tree.child(1).isNSNull(nil) != false { problem = ValueError(message: "an NSNull is on the right side of UNION, INTERSECT or MINUS, or can be, for which NSPredicate raises an exception") }
            // the set that it makes has the items of both, and an ordered set is only one of the two
            return items.map(\.item)
        case .function: break
        }

        let name = tree.text(0), operand = tree.childIfAny(1), arguments = tree.children(2)
        switch (name, operand, arguments.count) {
        case ("valueForKeyPath:", let operand?, 1), ("valueForKey:", let operand?, 1):
            guard let path = arguments[0].path else { break }
            tellsNull = tellsNull || path.contains("nionOf")
            return sources(operand, bound).compactMap { name == "valueForKey:" && !path.hasPrefix("@") ? ($0.reading.key(path), $0.lists) : $0.reading.path(path, isItem: $0.isItem, in: $0.lists, counted: count) }.map { Source(reading: $0, lists: $1) }
        case ("objectFrom:withIndex:", nil, 2):
            let items = sources(arguments[0], bound), by = sources(arguments[1], bound)
            by.forEach { use($0, .value) }
            guard arguments[1].isPlace else {
                items.forEach { $0.reading.pick(in: $0.lists) }
                return items.map(\.item)
            }
            if let key = arguments[1].path, arguments[1].kind == .constantValue { return items.map { Source(reading: $0.reading.key(key), lists: $0.lists) } }
            items.forEach { use($0, .none, isRight: true) }
            if arguments[1].kind == .unnamed, arguments[1].text(2) == "SIZE" {
                items.forEach { $0.reading.count($0.isItem ? .items : .itself) }
                return []
            }
            // [FIRST] and [LAST] of a dictionary are one of its values, which depends on all of its keys
            let isEnd = arguments[1].kind == .unnamed
            items.forEach { isEnd ? $0.reading.pick(in: $0.lists) : $0.reading.search() }
            items.forEach { $0.reading.number(in: $0.lists) }
            return items.map(\.item)
        case ("castObject:toType:", nil, 2):
            let given = sources(arguments[0], bound)
            sources(arguments[1], bound).forEach { use($0, .value) }
            for source in given {
                use(source, .value)
                use(Source(reading: source.reading.key("description"), lists: source.lists), .value)
            }
            return given
        case ("noindex:", nil, 1): return sources(arguments[0], bound)
        case ("count:", nil, 1):
            for source in sources(arguments[0], bound) {
                source.reading.count(source.isItem ? .items : .itself)
                use(source, .none, isRight: true)
            }
            return []
        case ("sum:", nil, 1), ("average:", nil, 1), ("stddev:", nil, 1):
            sources(arguments[0], bound).forEach { use($0, .value, isRight: true) }
            return []
        case (_, nil, _):
            let given = all(arguments)
            given.forEach { use($0, .value) }
            return given
        default: break
        }
        // Which key this reads depends on a value, or on what the method does.
        tellsNull = true
        let ofOperand = sources(operand!, bound), others = all(arguments)
        ofOperand.forEach { use($0, .everything) }
        others.forEach { use($0, .value) }
        return different(ofOperand + others)
    }
}
