import Foundation
import moof_c

/// The calls of spec/foundation/wire.md.
package enum Library {
    // An update of the package needs a new build of the library, which isn't in git. tools/build-swift-library.sh has the same number.
    private static let isUpToDate: Void = {
        if MOOF_SWIFT_LIBRARY != 3 { fatalError("moof: the static library is from another version of the package. Run tools/build-swift-library.sh again.") }
    }()

    /// Calls the library and gives its answer to read, which is only there while read runs.
    static func call<T>(_ op: StaticString, _ request: [UInt8], read: (UnsafeBufferPointer<UInt8>) throws -> T) rethrows -> T {
        isUpToDate
        var length = 0
        let answer = request.withUnsafeBufferPointer { moof_call_json(op.utf8Start, op.utf8CodeUnitCount, $0.baseAddress, $0.count, &length) }
        return try take(answer, length, read)
    }

    /// Makes a call whose answer begins with one member, and reads that. An answer that is an error is thrown.
    static func call<T>(_ op: StaticString, _ request: Request, member: String, read: (inout JSONReader) throws -> T) throws -> T {
        try call(op, request.bytes) { answer in
            var json = JSONReader(answer)
            if json.take("{\"\(member)\":") { return try read(&json) }
            let evaluated = decode(Evaluated.self, from: answer)
            guard let error = evaluated.error else { fatalError("moof: the library's answer has no \(member)") }
            throw error.error(evaluated.warnings)
        }
    }

    static func decode<T: Decodable>(_ type: T.Type, from answer: UnsafeBufferPointer<UInt8>) -> T {
        do {
            return try JSONDecoder().decode(type, from: Data(buffer: answer))
        } catch {
            fatalError("moof: the library's answer can't be read: \(error)")
        }
    }

    /// Has the library keep the variables of a request, and gives the number that it keeps them by.
    static func keep(_ request: Request) throws -> Int { try call("keep_variables", request, member: "kept") { try $0.number(Int.self) } }

    static func forget(_ number: Int) {
        var request = Request("{\"kept\":")
        request.append("\(number)}")
        call("forget_variables", request.bytes) { _ in }
    }

    /// The call of the module InstallerJS.
    package static func compareVersions(_ a: String, _ b: String) -> Int {
        var request = Request("{\"a\":")
        request.append(string: a)
        request.append(",\"b\":")
        request.append(string: b)
        request.append("}")
        do { return try call("installerjs_compare_versions", request, member: "result") { try $0.number(Int.self) } } catch { fatalError("moof: versions can't be compared: \(error)") }
    }

    static func releases() -> [CompiledPredicate.Release] {
        var length = 0
        let answer = moof_releases_json(&length)
        return take(answer, length) { decode([Recorded].self, from: $0).map(\.release) }
    }

    private static func take<T>(_ answer: UnsafeMutablePointer<UInt8>?, _ length: Int, _ read: (UnsafeBufferPointer<UInt8>) throws -> T) rethrows -> T {
        guard let answer else { fatalError("moof: a bug in the library stopped the call") }
        defer { moof_free(answer, length) }
        return try read(UnsafeBufferPointer(start: answer, count: length))
    }
}

/// A value that is made when it is first asked for, once for all of the threads that ask.
final class Kept<Value>: @unchecked Sendable {
    private let lock = NSLock()
    private var value: Value?
    private var wasAsked = false

    init(_ value: Value? = nil) { self.value = value }

    /// The value, or nil for the first one that asks where there is none yet, since most things are only used once.
    func getAgain(_ make: () throws -> Value) rethrows -> Value? {
        let isFirst = lock.withLock {
            defer { wasAsked = true }
            return !wasAsked && value == nil
        }
        return isFirst ? nil : try get(make)
    }

    func get(_ make: () throws -> Value) rethrows -> Value {
        lock.lock()
        defer { lock.unlock() }
        if let value { return value }
        let made = try make()
        value = made
        return made
    }
}

/// An answer that is a predicate or an error.
struct Made: Decodable {
    struct Derived: Decodable {
        struct Canonical: Decodable {
            struct Argument: Decodable {
                let keypath: String?
                let value: Answered?
            }

            let format: String
            let arguments: [Argument]
            let warnings: [Note]?
        }

        let canonical: Canonical
        let key: String
        let tree_key: String
        let apple_key: String
        let apple_numbers: [String?]?
        let id: String
        let kind: String
    }

    let compiled: String?
    let derived: Derived?
    let release: String?
    let warnings: [Note]
    let error: Failure?
}

/// An answer to an evaluation, or to a batch of them.
struct Evaluated: Decodable {
    let result: Bool?
    let error: Failure?
    let warnings: [Note]?
    let release: String?
    /// An item that was sent as null has none.
    let results: [Evaluated?]?

    var missed: Bool { error?.code == CompiledPredicate.Error.Code.compiledNotCached.rawValue }

    var evaluation: CompiledPredicate.Evaluation {
        CompiledPredicate.Evaluation(result: result, error: error?.error(warnings), warnings: (warnings ?? []).map(\.warning), release: release)
    }
}

/// An answer to predicate_format.
struct Formatted: Decodable {
    let format: String?
    let error: Failure?
    let warnings: [Note]?

    var missed: Bool { error?.code == CompiledPredicate.Error.Code.compiledNotCached.rawValue }
}

/// The error of an answer, whose warnings are beside it.
struct Failure: Decodable {
    let code: String
    let message: String
    let phase: String
    let position: Int?

    func error(_ warnings: [Note]?) -> CompiledPredicate.Error {
        CompiledPredicate.Error(code: .init(rawValue: code), message: message, phase: .init(rawValue: phase), position: position, warnings: (warnings ?? []).map(\.warning))
    }
}

/// A warning of an answer.
struct Note: Decodable {
    let code: String
    let message: String

    var warning: CompiledPredicate.Warning { CompiledPredicate.Warning(code: .init(rawValue: code), message: message) }
}

/// A release of the list of them.
struct Recorded: Decodable {
    let name, macos, build, channel, sdk, deployment_target, arch: String
    let `default`: Bool

    var release: CompiledPredicate.Release {
        CompiledPredicate.Release(name: name, version: macos, build: build, channel: channel, sdk: sdk, deploymentTarget: deployment_target, architecture: arch, isDefault: `default`)
    }
}
