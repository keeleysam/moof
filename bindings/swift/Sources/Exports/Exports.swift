/*
This is the module that a program imports. Everything in it is in _NSPredicateFormatCore.

Foundation has classes named NSExpression, NSComparisonPredicate and NSCompoundPredicate on Linux and Windows too, of which the first two can't be made. A program imports Foundation as well, so a plain import would leave the compiler with two of each name. An import of one class goes before an import of a whole module, and exporting it from here gives that to the program.
*/
@_exported import _NSPredicateFormatCore
#if !canImport(Darwin)
@_exported import class _NSPredicateFormatCore.NSComparisonPredicate
@_exported import class _NSPredicateFormatCore.NSCompoundPredicate
@_exported import class _NSPredicateFormatCore.NSExpression
#endif
