/*
Apple's predicate classes for Linux and Windows. On a Mac Foundation has all of this itself, and this library leaves it alone.

Elsewhere Foundation has an NSPredicate for closures and constants, an NSCompoundPredicate, and an NSComparisonPredicate and an NSExpression that can't be made. What it declares of formats is unavailable, and Swift then takes the members here instead. NSCompoundPredicate, NSComparisonPredicate and NSExpression are classes of our own, and Exports.swift is what makes the names mean these.
*/
#if !canImport(Darwin)
import Foundation

/*
What Foundation's NSPredicate declares as unavailable here comes from a protocol instead of an extension of the class, for two reasons.

An initializer of the class would always make an NSPredicate, and one of a protocol can give an NSComparisonPredicate or an NSCompoundPredicate, as Apple's does.

A method in an extension of the class has the same name as Foundation's own, and the compiler then takes one for the other when a program's subclass of these classes calls super. Swift 6.4.3 for Windows, which has the compiler's own checks on, stops with "vtable entry must refer to a class member".
*/
public protocol _NSPredicateMembers {}

extension NSPredicate: _NSPredicateMembers {}

extension _NSPredicateMembers {
    /// Makes a predicate from a format, as on Apple's platforms. It behaves as the newest macOS release that this library has recorded.
    ///
    /// A format that doesn't parse, and an evaluation that can't give an answer, end the process with a message, as Apple's exception does. ``CompiledPredicate`` throws an error instead, and can behave as another release.
    public init(format predicateFormat: String, _ args: Any?...) {
        self = made(predicateFormat, args)
    }

    /// Makes a predicate from a format and an array of its arguments, as on Apple's platforms.
    public init(format predicateFormat: String, argumentArray arguments: [Any]?) {
        self = made(predicateFormat, arguments ?? [])
    }
}

extension _NSPredicateMembers where Self: NSPredicate {
    /// Gives a predicate with these values for its variables, as on Apple's platforms. Variables that aren't among them can still be given when evaluating. A predicate with a closure stays as it is.
    ///
    /// One of a class of your own stays in the predicate that this gives, which hands it the values when it evaluates. So this ends the process if you ask for one of your own class back.
    public func withSubstitutionVariables(_ variables: [String: Any]) -> Self {
        let predicate = substituted(self, variables)
        guard let made = predicate as? Self else { fatalError("withSubstitutionVariables of a \(type(of: self)) can't make another one, since that is a class of your own. It works on one that is declared as an NSPredicate.") }
        return made
    }

    /// Does nothing. On a Mac it is for a predicate from an archive, and there are none here.
    public func allowEvaluation() {}
}

private func made<P>(_ format: String, _ arguments: [Any?]) -> P {
    let arguments = usedArguments(format, arguments)
    let predicate: NSPredicate
    do {
        if format.contains(":="), arguments.contains(where: isPlainSet), arguments.allSatisfy({ isPlainSet($0) || !isAnother($0) && !holdsAnotherText($0) && !($0 is NSNull) }), let whole = try? CompiledPredicate(format: format, argumentArray: arguments), whole.readings.reads.assigns {
            // nothing can be put into it later
            predicate = .from(whole)
        } else if let split = splitArguments(format, arguments) {
            predicate = .from(try parsedTree(format, arguments, split) { try CompiledPredicate(format: $0, argumentArray: $1).tree })
        } else {
            predicate = .from(try CompiledPredicate(format: format, argumentArray: arguments))
        }
    } catch { fatalError("NSPredicate(format: \"\(format)\"): \(error)") }
    guard let made = predicate as? P else {
        fatalError("\(P.self)(format: \"\(format)\"): this format makes an \(type(of: predicate)), and that can't be a \(P.self). Only NSPredicate(format:) takes any format, and it doesn't make a class of your own.")
    }
    return made
}

/// The arguments that a format has a placeholder for. NSPredicate doesn't look at the others, which can be anything.
func usedArguments(_ format: String, _ arguments: [Any?]) -> [Any?] {
    // the library ignores the others too, once it can read them
    if arguments.allSatisfy({ $0.map(isScalar) ?? true }) { return arguments }
    return Array(arguments.prefix(placeholders(format).count))
}

/*
splitArguments takes the arguments that the library has nothing for out of a format: an expression, and a value that has to be given back as it was. It gives nil if there are none.

The parser gets a variable in their place and the tree what they are, so they can be anywhere that a value can. A key path is a %K instead and the object is SELF, because NSPredicate puts the keys after them together with them.
*/
func splitArguments(_ format: String, _ arguments: [Any?]) -> (format: String, arguments: [Any?], values: [String: Tree])? {
    func isKeyPath(_ path: String) -> Bool { !path.isEmpty && path.prefix { $0 != "." }.lowercased() != "self" }
    let others = arguments.map { argument -> NSExpression? in
        if let expression = argument as? NSExpression { return expression }
        guard let argument, isScalar(argument) == false else { return nil }
        let constant = NSExpression(forConstantValue: argument)
        return constant.tree.given == nil ? nil : constant
    }
    if others.allSatisfy({ $0 == nil }) { return nil }
    var name = "argument_"
    while format.contains(name) { name += "_" }

    var text = "", kept: [Any?] = [], values: [String: Tree] = [:]
    var written = format.startIndex, next = 0
    for place in placeholders(format) {
        defer { next += 1 }
        guard next < arguments.count else { break }
        guard !place.isKey, let expression = others[next] else {
            kept.append(arguments[next])
            continue
        }
        text += format[written..<place.range.lowerBound]
        switch expression.tree.kind {
        case .evaluatedObject: text += "SELF"
        case .keyPath where isKeyPath(expression.keyPath):
            text += "%K"
            kept.append(expression.keyPath)
        default:
            text += "$\(name)\(next)"
            values["\(name)\(next)"] = expression.tree
        }
        written = place.range.upperBound
        // %@AND is an argument and then a word
        if written < format.endIndex, format[written].isLetter || format[written].isNumber || format[written] == "_" { text += " " }
    }
    return (text + format[written...], kept, values)
}

/*
parsedTree is the tree of a format that some arguments were taken out of, as parse reads it.

NSPredicate works a minus and a CAST of a number out as it parses, which can't be done with a variable in the number's place. So where only numbers were taken out, the format is parsed with them in it too, and where that gives another tree, that part of it is the one.
*/
func parsedTree(_ format: String, _ arguments: [Any?], _ split: (format: String, arguments: [Any?], values: [String: Tree]), parse: (String, [Any?]) throws -> Tree) throws -> Tree {
    let given = try parse(split.format, split.arguments).replacing(split.values).castingObjects
    let numbers = split.values.values.compactMap { $0.given?.value }.filter { isFloat($0) || $0 is Decimal || $0 is NSDecimalNumber }
    // an expression can't be parsed as an argument, and another kind of value has nothing to be worked out
    guard !numbers.isEmpty, numbers.count == split.values.count, !arguments.contains(where: { $0 is NSExpression }), let plain = try? parse(format, arguments) else { return given }
    return workedOut(given, plain, numbers)
}

extension Tree {
    // This with what an object says of itself in the place of its CAST to a string, which NSPredicate asks it as it parses. What Foundation says of its own objects isn't the same everywhere.
    fileprivate var castingObjects: Tree {
        fold(early: { $0.hasObjects ? nil : $0 }) { tree, nodes in
            guard tree.isOwn("castObject:toType:", 2), let given = nodes[0].given, given.isObject, nodes[1].kind == .constantValue, nodes[1].constant(0).value as? String == "NSString" else { return tree.with(nodes) }
            let object = given.value
            if items(of: object) != nil || object is NSSet || object is NSDictionary || isOfFoundation(object) && !(object is URL || object is NSURL || object is UUID || object is NSUUID) { return tree.with(nodes) }
            return Tree(.constantValue, [.constant(.init(stringLiteral: describing(object)))])
        }
    }
}

// The tree of the parser, with the parts of the other one where they are the same, since those have the numbers as they were given. It recurses only as far as a format nests, which the parser limits.
private func workedOut(_ given: Tree, _ plain: Tree, _ numbers: [Any]) -> Tree {
    if given == plain { return given }
    if given.kind == plain.kind, given.nodes.count == plain.nodes.count, !plain.nodes.isEmpty { return plain.with(zip(given.nodes, plain.nodes).map { workedOut($0, $1, numbers) }) }
    guard plain.kind == .constantValue else { return plain }
    // NSPredicate makes a Double of a decimal number with a minus, and keeps it in a CAST
    let cast = given.kind == .function && given.text(0) == "castObject:toType:"
    for number in numbers {
        let value = (number as AnyObject as! NSNumber).doubleValue
        let text = isFloat(number) ? String(format: "%.7g", value) : "\(number)"
        switch plain.constant(0).value {
        case let real as Double where abs(real) == abs(value) && (isFloat(number) || cast):
            if isFloat(number) { return Tree(.constantValue, plain.fields, given: Given(Float(real))) }
            if real == value { return Tree(.constantValue, plain.fields, given: Given(number)) }
        // the library writes a number into a string with 16 digits, which isn't always all of them
        case let string as String where Double(string).map({ abs(abs($0) - abs(value)) <= abs(value) * 1e-15 }) == true:
            return Tree(.constantValue, [.constant(.init(stringLiteral: (Double(string)! < 0) == (value < 0) ? text : "-" + text))])
        default: break
        }
    }
    return plain
}

// A value of the kinds that most arguments are, which the library has as they are.
private func isScalar(_ value: Any) -> Bool { value is String || (value is Int || value is Double || value is Bool) && !holdsAnotherText(value) }

// The places in a format that take an argument, as the library's own lexer finds them.
func placeholders(_ format: String) -> [(range: Range<String.Index>, isKey: Bool)] {
    let text = format.unicodeScalars
    var found: [(Range<String.Index>, Bool)] = []
    var i = text.startIndex
    var quote: Unicode.Scalar?
    while i < text.endIndex {
        let start = i, scalar = text[i]
        i = text.index(after: i)
        if let open = quote {
            if scalar == "\\", i < text.endIndex { i = text.index(after: i) } else if scalar == open { quote = nil }
            continue
        }
        if scalar == "'" || scalar == "\"" { quote = scalar }
        guard scalar == "%" else { continue }
        while i < text.endIndex, text[i].properties.isWhitespace || text[i] == "#" { i = text.index(after: i) }
        let word = text[i...].prefix { $0.isASCII && ($0.properties.isAlphabetic || $0 == "_" || ("0"..."9").contains($0)) }
        guard let letter = word.first(where: { !"hlqL".unicodeScalars.contains($0) }) ?? text[i...].first else { break }
        i = word.isEmpty ? text.index(after: i) : word.endIndex
        if letter != "%" { found.append((start..<i, letter == "K")) }
    }
    return found
}

extension NSPredicate {
    static func from(_ predicate: CompiledPredicate) -> NSPredicate {
        switch predicate.kind {
        case "comparison": NSComparisonPredicate(Backing(predicate))
        case "compound": NSCompoundPredicate(Backing(predicate))
        default: ValuePredicate(predicate.tree.boolean(0))
        }
    }

    static func from(_ tree: Tree) -> NSPredicate {
        if let predicate = tree.given?.value as? NSPredicate { return predicate }
        return switch tree.kind {
        case .comparison: NSComparisonPredicate(Backing(tree))
        case .compound: NSCompoundPredicate(Backing(tree))
        default: ValuePredicate(tree.boolean(0))
        }
    }

    /// What it is made of. One that evaluates itself, because it has a closure or is of a class of your own, is in its node.
    var tree: Tree {
        switch self {
        case let comparison as NSComparisonPredicate:
            return type(of: self) == NSComparisonPredicate.self ? comparison.backing.tree : comparison.shown.of(self)
        case let compound as NSCompoundPredicate:
            return type(of: self) == NSCompoundPredicate.self ? compound.backing.tree : compound.shown.of(self)
        default:
            // Foundation doesn't say which kind one is, but two constants are equal
            if type(of: self) == NSPredicate.self || type(of: self) == ValuePredicate.self, let value = [true, false].first(where: { isEqual(NSPredicate(value: $0)) }) { return Tree(.constant, [.boolean(value)]) }
            return Tree(.constant, [.boolean(false)], given: Given(self, problem: evaluatesItself))
        }
    }
}

// A TRUEPREDICATE or FALSEPREDICATE that the library makes. The description of Foundation's own is its address.
private final class ValuePredicate: NSPredicate, @unchecked Sendable {
    private let text: String

    init(_ value: Bool) {
        text = value ? "TRUEPREDICATE" : "FALSEPREDICATE"
        super.init(value: value)
    }

    required init?(coder: NSCoder) { nil }

    override var description: String { text }
    override var predicateFormat: String { text }
}

private let evaluatesItself = "a predicate with a closure, or of a class of your own, can't be in an expression"

extension Tree {
    // The same as the node of a predicate that evaluates itself.
    fileprivate func of(_ predicate: NSPredicate) -> Tree {
        Tree(kind, fields, given: Given(predicate, problem: evaluatesItself, hasTree: true))
    }

    fileprivate func compiled() throws -> CompiledPredicate {
        do { return try CompiledPredicate(node: CompiledPredicate.Node(tree: self)) } catch let e as CompiledPredicate.Error where [.viewInvalid, .viewNotModelled].contains(e.code) {
            let joined = joined
            if joined === self { throw e }
            return try CompiledPredicate(node: CompiledPredicate.Node(tree: joined))
        }
    }

    /// The tree with the keys of $v.k after those of a key path that is there for $v. NSPredicate has them apart, and the library takes only one path.
    var joined: Tree {
        fold(early: { _ in nil }) { tree, nodes in
            let tree = tree.with(nodes)
            guard tree.kind == .function, ["valueForKeyPath:", "valueForKey:"].contains(tree.text(0)), let operand = tree.childIfAny(1), tree.children(2).count == 1, let keys = tree.children(2).first, keys.kind == .unnamed, keys.number(1) == 10 else { return tree }
            switch operand.kind {
            case .keyPath: return Tree(.keyPath, [.text(operand.text(0) + "." + keys.text(2))])
            case .evaluatedObject: return Tree(.keyPath, [.text(keys.text(2))])
            default: return tree
            }
        }
    }

    // Whether the library gets all of this at once. It takes a predicate of up to 256 levels, but that needs about 512 KB of stack, which is all that a thread of Swift's concurrent code has. So a compound that is built of many levels goes there in parts.
    fileprivate var isWhole: Bool { problem == nil && (kind != .compound || height <= 64) }
}

/// What an NSComparisonPredicate or an NSCompoundPredicate goes by: its parts, or what was made from a format. Either is made from the other when it is needed.
final class Backing {
    private let parts: Tree?
    // with the constants that the library gets as objects, which are variables in it
    private let compiled: Kept<(predicate: CompiledPredicate, constants: ObjectConstants?)>
    // for a compound that the library can't take whole
    private let steps = Kept<Steps>()

    init(_ predicate: CompiledPredicate) { (parts, compiled) = (nil, Kept((predicate, nil))) }
    init(_ tree: Tree) { (parts, compiled) = (tree, Kept()) }

    var tree: Tree { parts ?? made.predicate.tree }

    private var made: (predicate: CompiledPredicate, constants: ObjectConstants?) {
        do {
            return try compiled.get {
                let (tree, constants) = parts!.withoutObjects
                let predicate = try tree.compiled()
                return (predicate, ObjectConstants(constants, in: constants.isEmpty ? tree : predicate.tree))
            }
        } catch where parts!.reads.assigns {
            fatalError("NSPredicate \(description): a predicate with a := can't be put together from parts, so write all of it as one format. It can't have an object, an NSNull, an NSOrderedSet, a Decimal, a Float or an NSExpression as an argument or from withSubstitutionVariables. Pass an object, a Decimal or a Float as a variable to evaluate(with:substitutionVariables:) instead")
        } catch { fatalError("NSPredicate \(description): \(said(by: error, [:]))") }
    }

    func evaluate(_ object: Any?, _ variables: [String: Any]?) -> Bool {
        if let parts, !parts.isWhole {
            if parts.kind == .compound { return steps.get { Steps(parts) }.evaluate(object, variables) }
            fatalError("NSPredicate \(description): \(parts.problem!)")
        }
        if let variables, variables.values.contains(where: { $0 is NSExpression }) {
            let (tree, others) = tree.replacingExpressions(variables)
            return Backing(tree).evaluate(object, others)
        }
        let (predicate, constants) = made
        do { return try predicate.appleResult(with: object, substitutionVariables: variables ?? [:], constants: constants) } catch {
            fatalError("NSPredicate \(constants == nil ? predicate.description : description): \(said(by: error, constants?.values ?? [:]))")
        }
    }

    /// The same with these values, if the library can put them all in.
    func substituted(_ variables: [String: Any]) -> CompiledPredicate? {
        if let parts, !parts.isWhole || parts.hasGiven { return nil }
        // what it doesn't read can be anything
        let names = made.predicate.readings.reads.variables, variables = variables.filter { names.contains($0.key) }
        let assigns = made.predicate.readings.reads.assigns
        if variables.values.contains(where: { $0 is NSExpression || isAnother($0) && !(assigns && isPlainSet($0)) || holdsAnotherText($0) || (try? CompiledPredicate.Constant($0, taking: .objects)) == nil }) { return nil }
        do { return try made.predicate.withSubstitutionVariables(variables) } catch is CompiledPredicate.ValueError { return nil } catch { fatalError("NSPredicate \(made.predicate): \(said(by: error, [:]))") }
    }

    var description: String { (parts ?? tree).text ?? tree.description }
}

/*
Steps is a compound that the library can't take whole, since something in it evaluates itself or it has too many levels. It is evaluated here, part by part, in the order that NSPredicate has: only as far as the answer needs.

It doesn't recurse, so it can have any number of levels.
*/
private final class Steps {
    private enum Step {
        case part(Backing)
        case predicate(NSPredicate)
        case compound(NSCompoundPredicate.LogicalType, [Int])
    }

    private var steps: [Step] = []

    init(_ compound: Tree) {
        func add(_ step: Step) -> Int {
            steps.append(step)
            return steps.count - 1
        }
        _ = compound.fold(early: { tree in
            if let predicate = tree.given?.value as? NSPredicate, tree !== compound { return add(.predicate(predicate)) }
            return tree.isWhole || tree.kind != .compound ? add(.part(Backing(tree))) : nil
        }) { tree, parts in
            let type = NSCompoundPredicate.LogicalType(rawValue: tree.number(0))!
            // NSPredicate reads the first of a NOT
            return add(.compound(type, type == .not ? Array(parts.prefix(1)) : parts))
        }
    }

    func evaluate(_ object: Any?, _ variables: [String: Any]?) -> Bool {
        var around: [(type: NSCompoundPredicate.LogicalType, parts: [Int], next: Int)] = []
        var step = steps.count - 1
        next: while true {
            var answer: Bool
            switch steps[step] {
            case .part(let part): answer = part.evaluate(object, variables)
            case .predicate(let predicate): answer = predicate.evaluate(with: object, substitutionVariables: variables)
            case .compound(let type, let parts):
                if let first = parts.first {
                    around.append((type, parts, 1))
                    step = first
                    continue
                }
                answer = type == .and
            }
            while let (type, parts, next) = around.last {
                if type == .not { answer.toggle() }
                if next < parts.count, answer == (type == .and) {
                    around[around.count - 1].next += 1
                    step = parts[next]
                    continue next
                }
                around.removeLast()
            }
            return answer
        }
    }
}

// MARK: Variables

/// What an error says, with the constants that are variables to the library as they are.
func said(by error: any Error, _ constants: [String: Any]) -> String {
    // a user of Apple's classes has never seen a view
    var text = "\(error)".replacingOccurrences(of: "this isn't the view of a predicate: ", with: "").replacingOccurrences(of: ": a view with it can't be compiled here", with: " is something that this library can't evaluate")
    // the longest name first, since $object_1 is the start of $object_10
    for (name, value) in constants.sorted(by: { $0.key.count > $1.key.count }) { text = text.replacingOccurrences(of: "$" + name, with: valueText(value)) }
    if (error as? CompiledPredicate.Error)?.code == .valueNotReadable, !text.contains("a value of type URL "), !text.contains("a value of type UUID ") { text += "; a type of your own can adopt PredicateObject" }
    return text
}

/// Whether a value is given back as it was, since the library reads it as another type. A variable that is an NSNull isn't one, because a Mac makes that nil too.
func isAnother(_ value: Any?) -> Bool {
    value is NSSet || value is NSOrderedSet || value is any SetAlgebra || value is Decimal || value is NSDecimalNumber || value is any PredicateObject
}

/// Whether a value is a set that the library has as it is, with none of the values in it that Apple's classes keep.
private func isPlainSet(_ value: Any?) -> Bool {
    (value is NSSet || value is any SetAlgebra) && !holdsAnotherText(value) && (try? CompiledPredicate.Constant(value)) != nil && (try? CompiledPredicate.Constant(value, taking: .objects)) != nil
}

extension Tree {
    /// The tree with the variables that are expressions put in, and the others. An expression can have variables in it that are others of these.
    func replacingExpressions(_ variables: [String: Any?]) -> (Tree, others: [String: Any]) {
        var expressions: [String: Tree] = [:], others: [String: Any] = [:]
        for (name, value) in variables { if let expression = value as? NSExpression { expressions[name] = expression.tree } else { others[name] = value } }
        var tree = self
        for _ in 0...expressions.count {
            if tree.reads.variables.isDisjoint(with: expressions.keys) { return (tree, others) }
            tree = tree.replacing(expressions)
        }
        fatalError("NSPredicate: the value of a variable is an expression that has the variable itself in it: \(expressions.keys.sorted().map { "$" + $0 }.joined(separator: ", "))")
    }

    // The tree with these values in it, where the predicates that evaluate themselves are kept, to be given the values then.
    fileprivate func substituting(_ variables: [String: Any]) -> Tree {
        fold(early: { tree in
            if tree.kind == .constant {
                guard let predicate = tree.given?.value as? NSPredicate else { return tree }
                let made = substituted(predicate, variables)
                return made === predicate ? tree : made.tree
            }
            if tree.kind == .compound && !tree.isWhole { return nil }
            let made = tree.substitutingPart(variables)
            return (tree.given?.value as? NSPredicate).map { BoundComparison($0, variables, made).tree } ?? made
        }) { tree, parts in
            let made = Tree(.compound, [.number(tree.number(0)), .trees(parts)])
            return (tree.given?.value as? NSPredicate).map { BoundCompound($0, variables, made).tree } ?? made
        }
    }

    // The library puts in what it has, and the rest is put in here.
    private func substitutingPart(_ variables: [String: Any]) -> Tree {
        let names = reads.variables, keepsGiven = problem != nil || hasGiven
        var (values, others): ([String: Tree], [String: Any]) = ([:], [:])
        for (name, value) in variables where names.contains(name) {
            let expression = value as? NSExpression ?? NSExpression(forConstantValue: value is NSNull ? nil : value)
            if value is NSExpression || keepsGiven || expression.tree.given != nil { values[name] = expression.tree } else { others[name] = value }
        }
        let plain = Tree(kind, fields)
        if others.isEmpty { return plain.replacing(values) }
        do { return try plain.compiled().withSubstitutionVariables(others).tree.replacing(values) } catch { fatalError("NSPredicate \(plain.text ?? plain.description): \(said(by: error, [:]))") }
    }
}

private func substituted(_ predicate: NSPredicate, _ variables: [String: Any]) -> NSPredicate {
    if type(of: predicate) == NSComparisonPredicate.self, let made = (predicate as! NSComparisonPredicate).backing.substituted(variables) { return .from(made) }
    if type(of: predicate) == NSCompoundPredicate.self, let made = (predicate as! NSCompoundPredicate).backing.substituted(variables) { return .from(made) }
    // one from a file without the import
    if type(of: predicate) == Foundation.NSCompoundPredicate.self {
        let compound = predicate as! Foundation.NSCompoundPredicate
        return Foundation.NSCompoundPredicate(type: compound.compoundPredicateType, subpredicates: compound.subpredicates.map { substituted($0, variables) })
    }
    let tree = predicate.tree
    return tree.kind == .constant ? predicate : .from(tree.substituting(variables))
}

// A predicate of a class of your own with values for its variables: its own evaluation with them, and its parts with them in.
private final class BoundComparison: NSComparisonPredicate {
    private var original: NSPredicate?
    private let variables: [String: Any]

    init(_ original: NSPredicate, _ variables: [String: Any], _ tree: Tree) {
        (self.original, self.variables) = (original, variables)
        super.init(Backing(tree))
    }

    deinit {
        Release.later {
            defer { original = nil }
            return [original!]
        }
    }

    override func evaluate(with object: Any?, substitutionVariables bindings: [String: Any]?) -> Bool { original!.evaluate(with: object, substitutionVariables: (bindings ?? [:]).merging(variables) { $1 }) }
}

private final class BoundCompound: NSCompoundPredicate {
    private var original: NSPredicate?
    private let variables: [String: Any]

    init(_ original: NSPredicate, _ variables: [String: Any], _ tree: Tree) {
        (self.original, self.variables) = (original, variables)
        super.init(Backing(tree))
    }

    deinit {
        Release.later {
            defer { original = nil }
            return [original!]
        }
    }

    override func evaluate(with object: Any?, substitutionVariables bindings: [String: Any]?) -> Bool { original!.evaluate(with: object, substitutionVariables: (bindings ?? [:]).merging(variables) { $1 }) }
}

// MARK: Text

extension Tree {
    /// The text that a Mac has for this predicate or expression, on the release that the drop-in behaves as, or nil if the library has none. What the library has nothing for is there as Swift prints it.
    var text: String? {
        // what stands in the tree for what the library can't print, and what takes its place in the text
        var printed = Printed()
        let null = Tree(.constantValue, [.constant(nil)])
        // a comparison stands for a predicate that writes itself, so that it is where a predicate is
        func comparison(_ text: String) -> Tree { Tree(.comparison, [.tree(printed.mark(text, then: " == nil")), .tree(null), .number(0), .number(4), .number(0)]) }
        let readable = fold(early: { tree -> Tree? in
            guard let given = tree.given else { return nil }
            // one of a class of your own is written as it writes itself, and a compound in parentheses within another
            if let own = given.value as? NSPredicate, tree.kind == .comparison { return comparison(own.description) }
            if let own = given.value as? NSPredicate, tree.kind == .compound { return Tree(.compound, [.number(1), .trees([comparison(own.description)])]) }
            // an NSNull is nil to the library and <null> to a Mac, and the library has some types as others
            guard given.problem != nil || given.isObject || given.value is NSNull || holdsAnotherText(given.value) else { return nil }
            switch tree.kind {
            case .constantValue: return printed.mark(valueText(given.value))
            case .constant: return comparison(type(of: given.value) == NSPredicate.self ? "BLOCKPREDICATE" : "\(given.value)")
            default: return nil
            }
        }) { tree, nodes in
            tree.given == nil ? tree.with(nodes) : Tree(tree.kind, tree.fields).with(nodes)
        }

        var text = ""
        // what is left to write, the next one last
        enum Piece {
            case text(String)
            case tree(Tree)
        }
        var left = [Piece.tree(readable)]
        while let piece = left.popLast() {
            guard case .tree(let tree) = piece else {
                if case .text(let piece) = piece { text += piece }
                continue
            }
            // a compound of many levels takes more stack than a thread may have, so it is written part by part, as NSPredicate writes one
            if tree.kind != .compound || tree.height <= 64 {
                guard let format = (try? tree.appleText())?.format else { return nil }
                text += format
                continue
            }
            let (type, parts) = (Int(tree.number(0)), tree.children(1))
            func within(_ part: Tree) -> [Piece] { part.kind == .compound ? [.text("("), .tree(part), .text(")")] : [.tree(part)] }
            var pieces: [Piece]
            if parts.isEmpty {
                pieces = [.text(type == 1 ? "TRUEPREDICATE" : "FALSEPREDICATE")]
            } else if parts.count == 1 {
                pieces = type == 0 ? [.text("NOT ")] + within(parts[0]) : [.tree(parts[0])]
            } else {
                pieces = []
                for (i, part) in parts.enumerated() {
                    if i > 0 { pieces.append(.text([" NOT ", " AND ", " OR "][type])) }
                    pieces += within(part)
                }
            }
            left += pieces.reversed()
        }
        return printed.filled(into: text)
    }
}

// The strings that stand in a tree for texts that the library can't write.
private struct Printed {
    private let prefix = "given \(UUID()) "
    // each with what the library writes after its string, which its text takes the place of too
    private var texts: [(text: String, then: String)] = []

    mutating func mark(_ text: String, then: String = "") -> Tree {
        Tree(.constantValue, [.constant(.init(stringLiteral: marker(text, then: then)))])
    }

    mutating func marker(_ text: String, then: String = "") -> String {
        texts.append((text, then))
        return "\(prefix)\(texts.count - 1)."
    }

    // In one pass, since there can be as many of them as there are values in a predicate. The library writes a marker as a string.
    func filled(into text: String) -> String {
        if texts.isEmpty { return text }
        let pieces = text.components(separatedBy: "\"" + prefix)
        var out = pieces[0]
        for piece in pieces.dropFirst() {
            let number = piece.prefix { $0 != "." }
            let value = texts[Int(number)!]
            out += value.text
            // the dot, the closing quote and what comes with them
            out += piece.dropFirst(number.count + 2 + value.then.count)
        }
        return out
    }
}

// MARK: Values

/// The text of a value as it is in the text of Apple's predicates. What the library can read it writes, and only the rest is written here.
func valueText(_ value: Any?) -> String {
    guard let value else { return "nil" }
    if let text = ownText(value) { return text }
    var printed = Printed()
    func readable(_ value: Any?) -> Any? {
        guard let value else { return nil }
        if let optional = value as? any AnyOptional { return readable(optional.wrapped) }
        let text = ownText(value)
        if text == nil {
            if let items = items(of: value) { return items.map(readable) }
            if let set = value as? NSSet { return NSSet(array: set.map { readable($0) ?? NSNull() }) }
            if let members = value as? [String: Any?] { return members.mapValues(readable) }
            // the library has only strings as keys
            if let members = value as? NSDictionary { return printed.marker("{" + members.map { "\(valueText($0.key)) = \(valueText($0.value))" }.joined(separator: ", ") + "}") }
            if (try? CompiledPredicate.Constant(value, taking: .objects)) != nil { return value }
        }
        return printed.marker(text ?? describing(value))
    }
    let made = readable(value)
    guard let constant = try? CompiledPredicate.Constant(made), let text = (try? Tree(.constantValue, [.constant(constant)]).appleText())?.format else { return written(value, asApple: true) }
    return printed.filled(into: text)
}

private func items(of value: Any) -> [Any?]? {
    if value is String || value is Data { return nil }
    return value as? [Any?] ?? (value as? NSArray)?.map { $0 }
}

// The text of a value that the library would write otherwise than a Mac does, and nil for any other.
private func ownText(_ value: Any) -> String? {
    if value is String { return nil }
    if value is NSNull { return "<null>" }
    // a Mac writes a Float with seven digits, and the library has only the Double that is nearest to it
    if isFloat(value) { return String(format: "%.7g", (value as AnyObject as! NSNumber).doubleValue) }
    if value is Decimal || value is NSDecimalNumber { return "\(value)" }
    if let set = value as? NSOrderedSet {
        let lines = set.map { "    " + described($0) }.joined(separator: ",\n")
        return lines.isEmpty ? "{(\n)}" : "{(\n\(lines)\n)}"
    }
    return nil
}

// The text of a value as an item of a list.
private func listed(_ value: Any) -> String { ownText(value) ?? String(valueText([value]).dropFirst().dropLast()) }

// An item of an NSOrderedSet, which is written as in Foundation's description of one: a string is in quotes unless it is all ASCII letters and digits.
private func described(_ value: Any) -> String {
    guard let string = value as? String else {
        if isFloat(value) || value is Decimal || value is NSDecimalNumber || value is NSNull { return ownText(value)! }
        if let number = value as AnyObject as? NSNumber { return String(cString: number.objCType) == "d" ? String(format: "%.16g", number.doubleValue) : "\(number.int64Value)" }
        if let url = value as? URL { return url.absoluteString }
        return listed(value)
    }
    if !string.isEmpty && string.utf8.allSatisfy({ ($0 >= 0x30 && $0 <= 0x39) || ($0 | 0x20 >= 0x61 && $0 | 0x20 <= 0x7a) }) { return string }
    let escapes: [UInt16: String] = [7: "\\a", 8: "\\b", 9: "\\t", 10: "\\n", 11: "\\v", 12: "\\f", 0x22: "\\\"", 0x5c: "\\\\"]
    let inside = string.utf16.map { unit in escapes[unit] ?? (unit < 0x80 ? String(UnicodeScalar(UInt8(unit))) : String(format: "\\U%04x", Int(unit))) }
    return "\"" + inside.joined() + "\""
}

func isFloat(_ value: Any) -> Bool {
    if value is String { return false }
    return type(of: value) == Float.self || (value as AnyObject as? NSNumber).map { String(cString: $0.objCType) == "f" } == true
}

/// Whether a value has something in it that the library would write otherwise than a Mac does: a Float, a decimal number or an ordered set.
func holdsAnotherText(_ value: Any?) -> Bool {
    guard let value, !(value is String) else { return false }
    if let optional = value as? any AnyOptional { return holdsAnotherText(optional.wrapped) }
    if isFloat(value) || value is Decimal || value is NSDecimalNumber || value is NSOrderedSet { return true }
    if let set = value as? NSSet { return set.contains(where: { holdsAnotherText($0) }) }
    if let items = items(of: value) { return items.contains(where: holdsAnotherText) }
    return (value as? [String: Any?])?.values.contains(where: holdsAnotherText) == true
}

// MARK: Apple's classes

/// Apple's class for a comparison, on Linux and Windows.
open class NSComparisonPredicate: NSPredicate {
    let backing: Backing
    // the two sides as they were given, or none for one from a format
    private var parts: [NSExpression]

    public init(leftExpression lhs: NSExpression, rightExpression rhs: NSExpression, modifier: Modifier, type: Operator, options: Options = []) {
        if type == .customSelector { fatalError("NSComparisonPredicate: customSelector isn't an operator that this can be made with. On a Mac it needs a selector, which there are none of here.") }
        // Apple drops the options of a BETWEEN
        backing = Backing(Tree(.comparison, [.tree(lhs.tree), .tree(rhs.tree), .number(modifier.rawValue), .number(type.rawValue), .number(type == .between ? 0 : options.rawValue)]))
        parts = [lhs, rhs]
        super.init(block: { _, _ in false })
    }

    init(_ backing: Backing) {
        (self.backing, parts) = (backing, [])
        super.init(block: { _, _ in false })
    }

    deinit {
        if parts.isEmpty { return }
        Release.later {
            defer { parts = [] }
            return parts
        }
    }

    // What it is made of, with the sides that a class of your own gives. NSPredicate asks for those, and has the rest from when it was made.
    fileprivate var shown: Tree {
        let tree = backing.tree
        return type(of: self) == NSComparisonPredicate.self ? tree : tree.with([leftExpression.tree, rightExpression.tree])
    }

    open var leftExpression: NSExpression { parts.first ?? NSExpression(backing.tree.child(0)) }
    open var rightExpression: NSExpression { parts.last ?? NSExpression(backing.tree.child(1)) }
    open var comparisonPredicateModifier: Modifier { Modifier(rawValue: backing.tree.number(2))! }
    open var predicateOperatorType: Operator { Operator(rawValue: backing.tree.number(3))! }
    open var options: Options { Options(rawValue: backing.tree.number(4)) }

    open override func evaluate(with object: Any?, substitutionVariables bindings: [String: Any]?) -> Bool {
        if type(of: self) == NSComparisonPredicate.self { return backing.evaluate(object, bindings) }
        let shown = shown
        return (shown === backing.tree ? backing : Backing(shown)).evaluate(object, bindings)
    }

    open override func copy(with zone: NSZone? = nil) -> Any { self }

    open override func isEqual(_ object: Any?) -> Bool {
        guard let other = object as? NSComparisonPredicate else { return false }
        return other === self || shown.asApple == other.shown.asApple
    }

    open override var hash: Int { Int(truncatingIfNeeded: shown.asApple.hash) }

    open override var description: String { predicateFormat }

    /// The text that a Mac has, on the release that this behaves as. `NSPredicate(format:)` can't always read it back, as on a Mac.
    open override var predicateFormat: String { shown.text ?? shown.description }
}

/// Apple's class for an AND, an OR or a NOT, on Linux and Windows. It is a subclass of Foundation's, so that a cast in a file without the import of this library finds it too.
open class NSCompoundPredicate: Foundation.NSCompoundPredicate {
    private var held: Backing?
    // the subpredicates as they were given, or nil for one from a format
    private var parts: [NSPredicate]?

    var backing: Backing { held! }

    public override init(type: LogicalType, subpredicates: [NSPredicate]) {
        if type == .not && subpredicates.isEmpty { fatalError("NSCompoundPredicate: a NOT needs a subpredicate") }
        (held, parts) = (Backing(Tree(.compound, [.number(type.rawValue), .trees(subpredicates.map(\.tree))])), subpredicates)
        // Foundation's own properties aren't used, and it refuses a NOT without any
        super.init(type: .and, subpredicates: [])
    }

    init(_ backing: Backing) {
        (held, parts) = (backing, nil)
        super.init(type: .and, subpredicates: [])
    }

    deinit {
        Release.later {
            defer { (held, parts) = (nil, nil) }
            return [backing] + (parts ?? [])
        }
    }

    // What it is made of, with the type and the subpredicates that a class of your own gives, which NSPredicate asks for.
    fileprivate var shown: Tree {
        let tree = backing.tree
        if Swift.type(of: self) == NSCompoundPredicate.self { return tree }
        let (type, subpredicates) = (compoundPredicateType, subpredicates)
        if type.rawValue == tree.number(0), let parts, parts.count == subpredicates.count, zip(parts, subpredicates).allSatisfy({ $0 === $1 }) { return tree }
        return Tree(.compound, [.number(type.rawValue), .trees(subpredicates.map(\.tree))])
    }

    open override var compoundPredicateType: LogicalType {
        get { LogicalType(rawValue: backing.tree.number(0))! }
        set { fatalError("NSCompoundPredicate: compoundPredicateType can't be changed, as on a Mac") }
    }

    open override var subpredicates: [NSPredicate] {
        get { parts ?? backing.tree.children(1).map(NSPredicate.from) }
        set { fatalError("NSCompoundPredicate: subpredicates can't be changed, as on a Mac") }
    }

    open override func evaluate(with object: Any?, substitutionVariables bindings: [String: Any]?) -> Bool {
        if type(of: self) == NSCompoundPredicate.self { return backing.evaluate(object, bindings) }
        let shown = shown
        return (shown === backing.tree ? backing : Backing(shown)).evaluate(object, bindings)
    }

    open override func copy(with zone: NSZone? = nil) -> Any { self }

    open override func isEqual(_ object: Any?) -> Bool {
        guard let other = object as? NSCompoundPredicate else { return false }
        return other === self || shown.asApple == other.shown.asApple
    }

    open override var hash: Int { Int(truncatingIfNeeded: shown.asApple.hash) }

    open override var description: String { predicateFormat }

    /// The text that a Mac has, on the release that this behaves as. `NSPredicate(format:)` can't always read it back, as on a Mac.
    open override var predicateFormat: String { shown.text ?? shown.description }
}
#endif
