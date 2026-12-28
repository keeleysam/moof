import Foundation
import Testing

private final class Results: @unchecked Sendable { var wrong: [String] = [] }

/// Runs a test on a thread with this much stack, which gives what is wrong.
func onThread(stackSize: Int, _ body: @escaping @Sendable () throws -> [String]) async throws {
    let results = Results()
    let thread = Thread {
        do { results.wrong = try body() } catch { results.wrong = ["\(error)"] }
    }
    thread.stackSize = stackSize
    thread.start()
    while !thread.isFinished { try await Task.sleep(nanoseconds: 10_000_000) }
    #expect(results.wrong == [])
}
