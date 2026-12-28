// swift-tools-version: 6.2
import PackageDescription

// The static library that the package links isn't in git. tools/build-swift-library.sh builds it from rust/.
let package = Package(
    name: "moof",
    platforms: [.macOS(.v11)],
    products: [
        .library(name: "NSPredicateFormat", targets: ["NSPredicateFormat"]),
        .library(name: "InstallerJS", targets: ["InstallerJS"]),
    ],
    targets: [
        .binaryTarget(name: "moof_c", path: "bindings/swift/moof_c.artifactbundle"),
        // The one to import. It only exports the other one, for a reason that is in it, and the underscore of that one says not to.
        .target(name: "NSPredicateFormat", dependencies: ["_NSPredicateFormatCore"], path: "bindings/swift/Sources/Exports"),
        .target(
            name: "_NSPredicateFormatCore",
            dependencies: ["moof_c"],
            path: "bindings/swift/Sources/NSPredicateFormat",
            // what Rust's standard library needs
            linkerSettings: ["pthread", "dl", "m"].map { .linkedLibrary($0, .when(platforms: [.linux])) }
                + ["ntdll", "userenv", "ws2_32", "dbghelp"].map { .linkedLibrary($0, .when(platforms: [.windows])) }
        ),
        .target(name: "InstallerJS", dependencies: ["_NSPredicateFormatCore"], path: "bindings/swift/Sources/InstallerJS"),
        .testTarget(name: "InstallerJSTests", dependencies: ["InstallerJS"], path: "bindings/swift/Tests/InstallerJSTests"),
        .testTarget(
            name: "NSPredicateFormatTests",
            dependencies: ["NSPredicateFormat", "_NSPredicateFormatCore", "moof_c"],
            path: "bindings/swift/Tests/NSPredicateFormatTests"
        ),
    ]
)
