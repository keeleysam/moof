// swift-tools-version: 6.2
import PackageDescription

// A program written for a Mac, which uses Apple's predicate classes and has only the import added. tools/check-all.sh builds and runs it on every system, and what it prints has to be the same as in expected.txt. It is a package of its own because this is how a program gets the library.
let repository = Context.packageDirectory + "/../../.."

let package = Package(
    name: "sample",
    platforms: [.macOS(.v11)],
    dependencies: [.package(name: "moof", path: repository)],
    targets: [
        .executableTarget(name: "sample", dependencies: [.product(name: "NSPredicateFormat", package: "moof")])
    ]
)
