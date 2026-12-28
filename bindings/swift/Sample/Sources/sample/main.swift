import Foundation
import NSPredicateFormat

let macs: [[String: Any]] = [
    ["name": "studio-1", "os": ["major": 27], "apps": ["Xcode", "Safari"], "memory": 64],
    ["name": "laptop-7", "os": ["major": 26], "apps": ["Safari"], "memory": 16],
    ["name": "Studio-2", "os": ["major": 15], "apps": ["Xcode"], "memory": 32],
]

func names(_ macs: [[String: Any]], where predicate: NSPredicate) -> [String] { macs.filter(predicate.evaluate(with:)).compactMap { $0["name"] as? String } }

// from a format
let studios = NSPredicate(format: "name BEGINSWITH[c] %@ AND memory >= %d", "studio", 32)
print("studios:", names(macs, where: studios))

// from parts
let recent = NSComparisonPredicate(leftExpression: NSExpression(forKeyPath: "os.major"), rightExpression: NSExpression(forConstantValue: 26), modifier: .direct, type: .greaterThanOrEqualTo, options: [])
let xcode = NSComparisonPredicate(leftExpression: NSExpression(forKeyPath: "apps"), rightExpression: NSExpression(forConstantValue: "xcode"), modifier: .any, type: .equalTo, options: .caseInsensitive)
print("recent with Xcode:", names(macs, where: NSCompoundPredicate(andPredicateWithSubpredicates: [recent, xcode])))
print("not recent:", names(macs, where: NSCompoundPredicate(notPredicateWithSubpredicate: recent)))

// with a closure in it
let short = NSPredicate { mac, _ in ((mac as? [String: Any])?["apps"] as? [String])?.count == 1 }
print("studios with one app:", names(macs, where: NSCompoundPredicate(andPredicateWithSubpredicates: [studios, short])))

// taken apart
func parts(_ predicate: NSPredicate) -> [String] {
    if let compound = predicate as? NSCompoundPredicate { return compound.subpredicates.compactMap { $0 as? NSPredicate }.flatMap(parts) }
    guard let comparison = predicate as? NSComparisonPredicate else { return [] }
    let left: NSExpression = comparison.leftExpression
    return left.expressionType == .keyPath ? [left.keyPath] : []
}
print("reads:", parts(studios) + parts(xcode))

// with variables
let template: NSPredicate = NSPredicate(format: "memory > $least")
if let filled = template.withSubstitutionVariables(["least": 20]) as? NSComparisonPredicate { print("more than \(filled.rightExpression.constantValue ?? "?"):", names(macs, where: filled)) }

// an expression by itself
let half = NSExpression(format: "%K / 2.0", "memory")
print("half:", macs.compactMap { half.expressionValue(with: $0, context: nil) as? Double })
print("equal:", NSPredicate(format: "os.major >= 26") == recent)
print("compound:", isCompound(studios), String(describing: NSCompoundPredicate.self))
