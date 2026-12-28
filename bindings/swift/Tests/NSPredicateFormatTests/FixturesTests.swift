import Foundation
import Testing
import moof_c

@testable import _NSPredicateFormatCore

private func fixtureFiles() throws -> [URL] {
    let root = (0..<5).reduce(URL(fileURLWithPath: #filePath)) { url, _ in url.deletingLastPathComponent() }
    return try FileManager.default.contentsOfDirectory(at: root.appendingPathComponent("spec/foundation/nspredicate/fixtures"), includingPropertiesForKeys: nil).filter { $0.pathExtension == "ndjson" }
}

// Every line of spec/foundation/nspredicate/fixtures/*.ndjson through the C functions of the library that the package links: the request goes in as it is, and the response has to be the same text.
@Test func fixtures() throws {
    struct Fixture: Decodable {
        let id: String
        let call: String
        let request: String
        let response: String
    }
    struct Named: Decodable {
        let op: String
        let request: String
    }

    func text(_ answer: UnsafeMutablePointer<UInt8>?, _ length: Int) -> String {
        defer { moof_free(answer, length) }
        return String(decoding: UnsafeBufferPointer(start: answer, count: length), as: UTF8.self)
    }

    let decoder = JSONDecoder()
    var count = 0
    var calls: Set<String> = []
    for file in try fixtureFiles() {
        for line in try Data(contentsOf: file).split(separator: UInt8(ascii: "\n")) {
            let fixture = try decoder.decode(Fixture.self, from: Data(line))
            let request = Array(fixture.request.utf8)
            var length = 0
            let response: String
            switch fixture.call {
            case "parse": response = text(moof_parse_json(request, request.count, &length), length)
            case "evaluate": response = text(moof_evaluate_json(request, request.count, &length), length)
            case "releases": response = text(moof_releases_json(&length), length)
            default:
                // the request of a "call" line names the op, and holds its request as text
                let named = try decoder.decode(Named.self, from: Data(request))
                let (op, inner) = (Array(named.op.utf8), Array(named.request.utf8))
                response = text(moof_call_json(op, op.count, inner, inner.count, &length), length)
            }
            if response != fixture.response { Issue.record("\(fixture.id): \(response)") }
            count += 1
            calls.insert(fixture.call)
        }
    }
    #expect(count > 23_000)
    #expect(calls == ["parse", "evaluate", "call", "releases"])
}

// Only what a predicate reads of an object and of the variables is written, and every recorded evaluation has to have the answer, the error and the warnings that it has with all of it.
@Test func whatIsNotReadChangesNothing() throws {
    struct Fixture: Decodable { let id, call, request, response: String }
    struct Asked: Decodable {
        struct Argument: Decodable {
            let keypath: String?
            let value: Answered?
        }
        let format: String
        let arguments: [Argument]?
        let object: Answered?
        let variables: [String: Answered]?
        let release: String?
        let now: String?
        let random: String?
    }
    struct Note: Decodable, Hashable { let code, message: String }
    struct Said: Decodable {
        let result: Bool?
        let error: Note?
        let warnings: [Note]
    }

    let decoder = JSONDecoder()
    // much that nothing reads, and that a predicate couldn't take
    let unread: [String: Any] = ["not read": UInt64.max, "nor this": Date.distantPast.addingTimeInterval(-1e12)]
    var (asked, answered, withMore) = (0, 0, 0)
    for file in try fixtureFiles() {
        for line in try Data(contentsOf: file).split(separator: UInt8(ascii: "\n")) {
            guard let fixture = try? decoder.decode(Fixture.self, from: Data(line)), fixture.call == "evaluate", !fixture.request.contains("\"opaque\""), let request = try? decoder.decode(Asked.self, from: Data(fixture.request.utf8)) else { continue }
            if request.object?.value == nil && request.variables?.isEmpty ?? true { continue }
            let expected = try decoder.decode(Said.self, from: Data(fixture.response.utf8))
            asked += 1
            let arguments = (request.arguments ?? []).map { $0.keypath ?? $0.value?.value }
            // one that doesn't parse reads nothing
            guard let p = try? CompiledPredicate(format: request.format, argumentArray: arguments, release: request.release) else { continue }
            answered += 1
            let whole = request.object?.value
            var object = whole
            let reading = p.readings.object
            if var members = object as? [String: Any?], reading.use == .none || reading.use == .keys {
                members.merge(unread.mapValues { $0 }) { $1 }
                object = members
                withMore += 1
            }
            let variables = (request.variables ?? [:]).mapValues(\.value).merging(unread.mapValues { $0 }) { $1 }
            // as it is recorded, with more, and as it is recorded again: the first one writes all of a small object, and the others only what is read
            let now = request.now.flatMap(dateOf), random = request.random.flatMap { UInt64($0) }, own = (request.variables ?? [:]).mapValues(\.value)
            var evaluations: [CompiledPredicate.Evaluation] = []
            do {
                for (object, variables) in [(whole, own), (object, variables), (whole, own)] { evaluations.append(try p.evaluateDetailed(with: object, substitutionVariables: variables, now: now, random: random)) }
                // with a seed each item of a batch has other numbers than the recorded evaluation
                if random == nil {
                    evaluations += try p.evaluateMany([whole, object, whole], substitutionVariables: variables, now: now)
                    for (object, variables) in [(whole, own), (object, variables)] { evaluations += try CompiledPredicate.evaluateAll([p, p], with: object, substitutionVariables: variables, now: now) }
                }
            } catch {
                Issue.record("\(fixture.id): \(error) of \(request.format)")
                continue
            }
            for evaluation in evaluations {
                let warnings = Set((p.warnings + evaluation.warnings).map { Note(code: $0.code.rawValue, message: $0.message) })
                if evaluation.result != expected.result || evaluation.error?.message != expected.error?.message || warnings != Set(expected.warnings) { Issue.record("\(evaluation.result as Any) \(evaluation.error?.message ?? "") \(warnings), not \(fixture.response): \(fixture.id): \(request.format) of \(fixture.request)") }
            }
        }
    }
    #expect(answered > 20_000 && withMore > 500, "\(asked), \(answered), \(withMore)")
}
