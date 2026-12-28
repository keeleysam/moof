// A file that forgot to import this library, so its NSCompoundPredicate is Foundation's on Linux and Windows.
import Foundation

func isCompoundWithoutImport(_ p: NSPredicate) -> Bool { (p as? NSCompoundPredicate)?.compoundPredicateType == .and && (p as? NSCompoundPredicate)?.subpredicates.count == 2 }

func bothWithoutImport(_ a: NSPredicate, _ b: NSPredicate) -> NSPredicate { NSCompoundPredicate(andPredicateWithSubpredicates: [a, b]) }
