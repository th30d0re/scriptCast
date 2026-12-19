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
            case "resume": _ = try decode(ResumeBody.self, data)
            case "replay_gap": _ = try decode(ReplayGapBody.self, data)
            case "list_episodes": _ = try decode(ListEpisodesBody.self, data)
            case "episodes": _ = try decode(EpisodesBody.self, data)
            case "open_episode": _ = try decode(OpenEpisodeBody.self, data)
            case "episode": _ = try decode(EpisodeBody.self, data)
            case "turns": _ = try decode(TurnsBody.self, data)
            case "turn_page": _ = try decode(TurnPageBody.self, data)
            case "get_turn_text": _ = try decode(GetTurnTextBody.self, data)
            case "turn_text": _ = try decode(TurnTextBody.self, data)
            case "edit_turn": _ = try decode(EditTurnBody.self, data)
            case "edit_result": _ = try decode(EditResultBody.self, data)
            case "plan_job": _ = try decode(PlanJobBody.self, data)
            case "job_plan": _ = try decode(JobPlanBody.self, data)
            case "start_job": _ = try decode(StartJobBody.self, data)
            case "job_started": _ = try decode(JobStartedBody.self, data)
            case "job_line": _ = try decode(JobLineBody.self, data)
            case "job_progress": _ = try decode(JobProgressBody.self, data)
            case "job_exited": _ = try decode(JobExitedBody.self, data)
            case "cancel_job": _ = try decode(CancelJobBody.self, data)
            case "list_jobs": _ = try decode(ListJobsBody.self, data)
            case "jobs": _ = try decode(JobsBody.self, data)
            case "episode_changed": _ = try decode(EpisodeChangedBody.self, data)
            case "list_checkpoints": _ = try decode(ListCheckpointsBody.self, data)
            case "checkpoints": _ = try decode(CheckpointsBody.self, data)
            case "plan_restore": _ = try decode(PlanRestoreBody.self, data)
            case "restore_plan": _ = try decode(RestorePlanBody.self, data)
            case "restore_checkpoint": _ = try decode(RestoreCheckpointBody.self, data)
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
