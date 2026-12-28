internal import _NSPredicateFormatCore

/// `system.compareVersions` of Installer JS, the JavaScript in a distribution package of macOS: -1 if `a` is the older version, 0 if they are the same and 1 if `a` is the newer one.
///
/// It doesn't always agree with `compare(_:options:)` and `.numeric`: to this one `1.0` and `1` are the same.
public func compareVersions(_ a: String, _ b: String) -> Int { Library.compareVersions(a, b) }
