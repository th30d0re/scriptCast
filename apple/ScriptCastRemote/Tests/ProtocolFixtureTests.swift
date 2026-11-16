import Foundation
import XCTest
@testable import ScriptCastRemote

final class ProtocolFixtureTests: XCTestCase {
    func testEveryProtocolFixtureDecodes() throws {
        let fixtures = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .appendingPathComponent("../../../remote/protocol/fixtures", isDirectory: true)
            .standardizedFileURL
        var isDirectory: ObjCBool = false
        XCTAssertTrue(FileManager.default.fileExists(atPath: fixtures.path, isDirectory: &isDirectory))
        XCTAssertTrue(isDirectory.boolValue, "Fixture path must be a directory: \(fixtures.path)")

        let files = try FileManager.default.contentsOfDirectory(
            at: fixtures,
            includingPropertiesForKeys: nil
        ).filter { $0.pathExtension == "json" }.sorted { $0.lastPathComponent < $1.lastPathComponent }
        XCTAssertFalse(files.isEmpty, "Fixture directory must not be empty")

        for file in files {
            let data = try Data(contentsOf: file)
            let header = try JSONDecoder().decode(MessageHeader.self, from: data)
            switch header.messageType {
            case "hello": _ = try decode(HelloBody.self, data)
            case "welcome": _ = try decode(WelcomeBody.self, data)
            case "list_episodes": _ = try decode(ListEpisodesBody.self, data)
            case "episodes": _ = try decode(EpisodesBody.self, data)
            case "open_episode": _ = try decode(OpenEpisodeBody.self, data)
            case "episode": _ = try decode(EpisodeBody.self, data)
            case "turns": _ = try decode(TurnsBody.self, data)
            case "turn_page": _ = try decode(TurnPageBody.self, data)
            case "incompatible": _ = try decode(IncompatibleBody.self, data)
            case "error": _ = try decode(ErrorBody.self, data)
            default: XCTFail("Unknown fixture message type \(header.messageType) in \(file.lastPathComponent)")
            }
        }
    }

    private func decode<Body: Codable & Sendable>(_ body: Body.Type, _ data: Data) throws -> Envelope<Body> {
        try JSONDecoder().decode(Envelope<Body>.self, from: data)
    }
}
