import Foundation

extension CompiledPredicate {
    /// An error of a predicate: it can't be made or read, or it can't answer, where NSPredicate would raise an exception.
    public struct Error: Swift.Error, Hashable, Sendable, CustomStringConvertible, LocalizedError {
        /// Where an error happened.
        public struct Phase: RawRepresentable, Hashable, Sendable {
            public let rawValue: String

            public init(rawValue: String) { self.rawValue = rawValue }

            /// The library refuses the request, for a value that nests too deep for example.
            public static let request = Phase(rawValue: "request")
            /// The release asked for isn't one.
            public static let release = Phase(rawValue: "release")
            /// The format doesn't parse, or the release doesn't parse it.
            public static let parse = Phase(rawValue: "parse")
            /// The predicate can't answer for the object.
            public static let evaluate = Phase(rawValue: "evaluate")
            /// A bug in the library stopped the call. Please report it.
            public static let `internal` = Phase(rawValue: "internal")
        }

        public let code: Code
        public let message: String
        public let phase: Phase
        /// Where in the format a syntax error is, counted in Unicode scalars from 0.
        public let position: Int?
        /// The warnings of the call that failed.
        public let warnings: [Warning]

        public var description: String { position.map { "\(message) (at \($0))" } ?? message }
        public var errorDescription: String? { description }
    }

    /// A note about how a predicate was made or evaluated, such as that an answer may not be the chosen release's.
    public struct Warning: Hashable, Sendable, CustomStringConvertible {
        public let code: Error.Code
        public let message: String

        public var description: String { message }
    }

    /// The outcome of an evaluation, with its warnings.
    public struct Evaluation: Hashable, Sendable {
        /// The answer, or nil where there is an error.
        public let result: Bool?
        public let error: Error?
        public let warnings: [Warning]
        /// The macOS release that the predicate behaved as.
        public let release: String?
    }

    /// A macOS release that was recorded, for a predicate to behave as.
    public struct Release: Hashable, Sendable {
        /// The version and the build, such as `27.2.1-26B131`.
        public let name: String
        public let version: String
        public let build: String
        /// `stable`, `rc` or `beta`.
        public let channel: String
        public let sdk: String
        public let deploymentTarget: String
        public let architecture: String
        /// Whether it is the one for a predicate that names none.
        public let isDefault: Bool
    }

    /// The recorded releases, oldest first.
    public static let releases: [Release] = Library.releases()
}
