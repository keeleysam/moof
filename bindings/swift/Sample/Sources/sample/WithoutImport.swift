import Foundation

// This file doesn't import the library, and a cast to a compound predicate has to work all the same.
func isCompound(_ predicate: NSPredicate) -> Bool { predicate is NSCompoundPredicate }
