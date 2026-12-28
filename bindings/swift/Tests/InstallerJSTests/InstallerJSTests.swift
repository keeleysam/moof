import Foundation
import InstallerJS
import Testing

// What the Installer of a Mac says of each pair in spec/installerjs/versions.json.
@Test func versionsAreComparedAsInstallerJSDoes() throws {
    let root = (0..<5).reduce(URL(fileURLWithPath: #filePath)) { url, _ in url.deletingLastPathComponent() }
    let pairs = try #require(JSONSerialization.jsonObject(with: Data(contentsOf: root.appendingPathComponent("spec/installerjs/versions.json"))) as? [[Any]])
    #expect(pairs.count > 1000)
    for pair in pairs {
        let (a, b, order) = try (#require(pair[0] as? String), #require(pair[1] as? String), #require(pair[2] as? Int))
        #expect(compareVersions(a, b) == order, "\(a.debugDescription) \(b.debugDescription)")
    }
}

@Test func versionsCanBeSorted() {
    #expect(["1.10", "1.9", "1.2.10", "1.2.9"].sorted { compareVersions($0, $1) < 0 } == ["1.2.9", "1.2.10", "1.9", "1.10"])
}

@Test func aVersionCanBeAnyString() {
    for version in ["", "\"1\"", "1\\0", "1\n\u{0}", "1.0 😀"] { #expect(compareVersions(version, version) == 0, "\(version.debugDescription)") }
}
