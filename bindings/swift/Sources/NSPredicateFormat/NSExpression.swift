#if !canImport(Darwin)
import Foundation

/// Apple's class for one side of a comparison, or a part of one, on Linux and Windows.
///
/// Reading a property that ends in an exception for this type of expression on a Mac ends the process here. The others give what they give on a Mac, such as the `function` of a key path, except that the ``operand`` of Apple's own functions is a constant. ``CompiledPredicate/Expression`` is the same as an enum.
public class NSExpression: NSObject, NSCopying {
    let tree: Tree
    // The expressions and predicates it was made with, in the order of its fields. It is empty for one from a format, whose parts are made from the tree.
    private var parts: [NSObject]
    // what the library is asked, first as it is and then joined
    private let asked = Kept<Asked>(), joined = Kept<Asked>()

    private struct Asked: Sendable {
        let tree: Tree
        let constants: ObjectConstants?
        let readings = Kept<Readings>()
    }

    init(_ tree: Tree, parts: [NSObject] = []) {
        (self.tree, self.parts) = (tree, parts)
        super.init()
    }

    deinit {
        if parts.isEmpty { return }
        Release.later {
            defer { parts = [] }
            return parts
        }
    }

    // MARK: Making one

    /// Makes an expression from a format, as on Apple's platforms.
    public convenience init(format expressionFormat: String, _ args: Any?...) {
        self.init(format: expressionFormat, arguments: args)
    }

    /// Makes an expression from a format and an array of its arguments, as on Apple's platforms.
    public convenience init(format expressionFormat: String, argumentArray arguments: [Any]) {
        self.init(format: expressionFormat, arguments: arguments)
    }

    private convenience init(format: String, arguments: [Any?]) {
        let arguments = usedArguments(format, arguments)
        do {
            func parse(_ format: String, _ arguments: [Any?]) throws -> Tree { try CompiledPredicate.Expression(format: format, argumentArray: arguments).tree }
            self.init(try splitArguments(format, arguments).map { try parsedTree(format, arguments, $0, parse: parse) } ?? parse(format, arguments))
        } catch { fatalError("NSExpression(format: \"\(format)\"): \(error)") }
    }

    public convenience init(forConstantValue obj: Any?) {
        do {
            let constant = try CompiledPredicate.Constant(obj, taking: .objects)
            self.init(Tree(.constantValue, [.constant(constant)], given: obj is NSNull || isAnother(obj) || holdsAnotherText(obj) ? Given(obj!) : nil))
        } catch {
            // An object that the library can't read can still be compared, but it has nothing for an integer that is too large and the like.
            let problem = Request.problem(obj)
            self.init(Tree(.constantValue, [.constant(nil)], given: Given(obj!, problem: problem, isObject: problem == nil)))
        }
    }

    public class func expressionForEvaluatedObject() -> NSExpression { NSExpression(Tree(.evaluatedObject, [])) }

    public convenience init(forVariable string: String) { self.init(Tree(.variable, [.text(string)])) }

    public convenience init(forKeyPath keyPath: String) { self.init(Tree(.keyPath, [.text(keyPath)])) }

    public convenience init(forFunction name: String, arguments parameters: [Any]) {
        let arguments = parameters.map(NSExpression.expression)
        self.init(Tree(function: name, of: nil, arguments.map(\.tree)), parts: arguments)
    }

    public convenience init(forFunction target: NSExpression, selectorName name: String, arguments parameters: [Any]?) {
        let arguments = (parameters ?? []).map(NSExpression.expression)
        self.init(Tree(function: name, of: target.tree, arguments.map(\.tree)), parts: [target] + arguments)
    }

    private static func expression(_ argument: Any) -> NSExpression {
        guard let expression = argument as? NSExpression else { fatalError("NSExpression: an argument of a function has to be an NSExpression, and this is a \(type(of: argument))") }
        return expression
    }

    public convenience init(forAggregate subexpressions: [NSExpression]) { self.init(Tree(.aggregate, [.trees(subexpressions.map(\.tree))]), parts: subexpressions) }

    public convenience init(forUnionSet left: NSExpression, with right: NSExpression) { self.init(Tree(.unionSet, [.tree(left.tree), .tree(right.tree)]), parts: [left, right]) }

    public convenience init(forIntersectSet left: NSExpression, with right: NSExpression) { self.init(Tree(.intersectSet, [.tree(left.tree), .tree(right.tree)]), parts: [left, right]) }

    public convenience init(forMinusSet left: NSExpression, with right: NSExpression) { self.init(Tree(.minusSet, [.tree(left.tree), .tree(right.tree)]), parts: [left, right]) }

    public convenience init(forSubquery expression: NSExpression, usingIteratorVariable variable: String, predicate: NSPredicate) {
        self.init(Tree(.subquery, [.tree(expression.tree), .text(variable), .tree(predicate.tree)]), parts: [expression, predicate])
    }

    public convenience init(forConditional predicate: NSPredicate, trueExpression: NSExpression, falseExpression: NSExpression) {
        self.init(Tree(.conditional, [.tree(predicate.tree), .tree(trueExpression.tree), .tree(falseExpression.tree)]), parts: [predicate, trueExpression, falseExpression])
    }

    public class func expressionForAnyKey() -> NSExpression { NSExpression(Tree(.anyKey, [])) }

    // MARK: Reading it

    public var expressionType: ExpressionType { ExpressionType(rawValue: tree.kind == .unnamed ? tree.number(1) : UInt(tree.kind.rawValue))! }

    /// The value as the Foundation object that it is on a Mac, so `as? Int`, `as? Double` and `as? NSNumber` all work on a number. For a list in a format, such as the right side of `a IN {1, 2}`, it is an array of the expressions in it.
    public var constantValue: Any? {
        if tree.kind == .aggregate { return collection }
        if tree.kind == .unnamed { return tree.text(2) }
        guard tree.kind == .constantValue else { missing("constantValue") }
        return tree.given?.value ?? tree.constant(0).foundation { _ in fatalError("NSExpression: a constant has an object that isn't one") }
    }

    public var keyPath: String {
        if tree.kind == .unnamed, tree.text(0) == "NSKeyPathSpecifierExpression" { return tree.text(2) }
        return text(of: [.keyPath: 0], "keyPath")
    }

    public var variable: String { text(of: [.variable: 0, .subquery: 1], "variable") }
    /// The name of the function. A key path is one that is called on the object, by the name of `valueForKey:` or `valueForKeyPath:`.
    public var function: String {
        if tree.kind == .keyPath { return tree.text(0).contains(".") ? "valueForKeyPath:" : "valueForKey:" }
        return text(of: [.function: 0], "function")
    }

    /// What a function is called on. For one of Apple's own functions it is a constant, whose value is a private class on a Mac and nil here.
    public var operand: NSExpression {
        if tree.kind == .keyPath { return .expressionForEvaluatedObject() }
        guard tree.kind == .function else { missing("operand") }
        return tree.childIfAny(1).map { parts.first as? NSExpression ?? NSExpression($0) } ?? NSExpression(forConstantValue: nil)
    }

    public var arguments: [NSExpression]? {
        if tree.kind == .keyPath { return [NSExpression(Tree(.unnamed, [.text("NSKeyPathSpecifierExpression"), .number(10), .text(tree.text(0))]))] }
        guard tree.kind == .function else { missing("arguments") }
        return parts.isEmpty ? tree.children(2).map { NSExpression($0) } : parts.suffix(tree.children(2).count).map { $0 as! NSExpression }
    }

    /// The expressions of an aggregate as an array, or the expression that a subquery filters.
    public var collection: Any {
        switch tree.kind {
        case .aggregate: return parts.isEmpty ? tree.children(0).map { NSExpression($0) } : parts.map { $0 as! NSExpression }
        case .subquery: return expression(0)
        default: missing("collection")
        }
    }

    public var predicate: NSPredicate {
        switch tree.kind {
        case .subquery: parts.isEmpty ? .from(tree.child(2)) : parts[1] as! NSPredicate
        case .conditional: parts.isEmpty ? .from(tree.child(0)) : parts[0] as! NSPredicate
        default: missing("predicate")
        }
    }

    public var left: NSExpression { side(0, "left") }
    public var right: NSExpression { side(1, "right") }

    public var `true`: NSExpression {
        guard tree.kind == .conditional else { missing("true") }
        return expression(1)
    }

    public var `false`: NSExpression {
        guard tree.kind == .conditional else { missing("false") }
        return expression(2)
    }

    private func side(_ i: Int, _ name: String) -> NSExpression {
        guard [.unionSet, .intersectSet, .minusSet].contains(tree.kind) else { missing(name) }
        return expression(i)
    }

    private func expression(_ i: Int) -> NSExpression { parts.isEmpty ? NSExpression(tree.child(i)) : parts[i] as! NSExpression }

    private func text(of kinds: [Kind: Int], _ name: String) -> String {
        guard let i = kinds[tree.kind] else { missing(name) }
        return tree.text(i)
    }

    private func missing(_ name: String) -> Never { fatalError("NSExpression: one of the type \(expressionType) has no \(name)") }

    // MARK: Evaluating it

    /// The value for an object, with the values of the variables in context. It is the Foundation object that it is on a Mac.
    public func expressionValue(with object: Any?, context: NSMutableDictionary?) -> Any? {
        if tree.kind == .evaluatedObject { return object }
        if tree.kind == .constantValue { return constantValue }
        if let problem = tree.problem { fatalError("NSExpression \(self): \(problem)") }
        var variables: [String: Any?] = [:]
        for (name, value) in context ?? [:] {
            guard let name = name as? String else { fatalError("NSExpression: the names in a context have to be strings") }
            variables[name] = value
        }
        if variables.values.contains(where: { $0 is NSExpression }) {
            let (tree, others) = tree.replacingExpressions(variables)
            return NSExpression(tree).expressionValue(with: object, context: NSMutableDictionary(dictionary: others))
        }
        let asked = asked.get {
            let (tree, constants) = tree.withoutObjects
            return Asked(tree: tree, constants: ObjectConstants(constants, in: tree))
        }
        do {
            func value(_ asked: Asked) throws -> (value: CompiledPredicate.Constant, isNSNull: Bool, object: (Int) -> Any, read: [[String: Any?]]) { try CompiledPredicate.Expression(tree: asked.tree).appleValue(with: object, context: variables, constants: asked.constants, readings: asked.readings) }
            let answer: (value: CompiledPredicate.Constant, isNSNull: Bool, object: (Int) -> Any, read: [[String: Any?]])
            do { answer = try value(asked) } catch let e as CompiledPredicate.Error where [.viewInvalid, .viewNotModelled].contains(e.code) {
                let joined = joined.get {
                    let tree = asked.tree.joined
                    return tree === asked.tree ? asked : Asked(tree: tree, constants: ObjectConstants(asked.constants?.values ?? [:], in: tree))
                }
                if joined.tree === asked.tree { throw e }
                answer = try value(joined)
            }
            if tree.kind == .variable, isAnother(variables[tree.text(0)]!) { return variables[tree.text(0)]! }
            if answer.isNSNull { return NSNull() }
            if case .null = answer.value.tokens[0] {
                guard let isNSNull = tree.isNSNull(object) else { fatalError("NSExpression \(self): the value is nil or an NSNull, which this library can't tell apart in a TERNARY with an NSNull in it") }
                if isNSNull { return NSNull() }
            }
            return given(of: object, answer.read) ?? answer.value.foundation(answer.object)
        } catch { fatalError("NSExpression \(self): \(said(by: error, asked.constants?.values ?? [:]))") }
    }

    // What is at a key path itself, which the library has as a value of its own: a list that can be changed, a set, a decimal number. read is what the objects on the way gave as their keys, from the first to the last.
    private func given(of object: Any?, _ read: [[String: Any?]]) -> Any? {
        guard tree.kind == .keyPath else { return nil }
        var (path, value, read) = (tree.text(0)[...], object, read[...])
        while let of = value {
            // it has itself under any key
            if of is NSNull { return of }
            let values = of is any PredicateObject ? read.popFirst() : nil
            func member(_ key: Substring) -> Any? {
                let key = String(key)
                if type(of: of) is AnyClass, let dictionary = of as? NSDictionary { return dictionary.object(forKey: key) }
                if let dictionary = of as? [String: Any] { return dictionary[key] }
                return values?[key] ?? nil
            }
            // a dictionary can have all of the path as one key
            if let there = member(path) {
                if isFloat(there) { return NSNumber(value: (there as AnyObject as! NSNumber).floatValue) }
                return isAnother(there) || type(of: there) is AnyClass ? there : nil
            }
            guard let dot = path.firstIndex(of: ".") else { return nil }
            value = member(path[..<dot])
            path = path[path.index(after: dot)...]
        }
        return nil
    }

    /// Does nothing. On a Mac it is for an expression from an archive, and there are none here.
    public func allowEvaluation() {}

    public func copy(with zone: NSZone? = nil) -> Any { self }

    public override func copy() -> Any { self }

    public override func isEqual(_ object: Any?) -> Bool {
        guard let other = object as? NSExpression else { return false }
        return other === self || tree.asApple == other.tree.asApple
    }

    public override var hash: Int { Int(truncatingIfNeeded: tree.asApple.hash) }

    /// The text that a Mac has, on the release that this library behaves as. One that has none shows its parts.
    public override var description: String {
        if tree.kind == .constantValue, tree.given != nil { return valueText(constantValue) }
        return tree.text ?? tree.description
    }
}

extension CompiledPredicate.Constant {
    // The value with Foundation's classes in it. Those are what a Mac gives, and unlike an Int in an Any, an NSNumber can be cast to any type of number that holds it.
    fileprivate func foundation(_ object: @escaping (Int) -> Any) -> Any? {
        value(
            array: { NSArray(array: $0.map { $0 ?? NSNull() }) },
            set: { NSSet(array: $0.map { $0 ?? NSNull() }) },
            dictionary: { NSDictionary(dictionary: $0.mapValues { $0 ?? NSNull() }) },
            scalar: { value in
                switch value {
                case let v as Bool: NSNumber(value: v)
                case let v as Int: NSNumber(value: v)
                case let v as Double: NSNumber(value: v)
                case let v as String: NSString(string: v)
                case let v as Date: NSDate(timeIntervalSinceReferenceDate: v.timeIntervalSinceReferenceDate)
                case let v as Data: NSData(data: v)
                default: value
                }
            },
            object: object
        )
    }
}
#endif
