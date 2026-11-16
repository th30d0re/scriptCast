import Foundation

struct Envelope<Body: Codable & Sendable>: Codable, Sendable {
    let messageType: String
    let id: Int?
    let seq: Int?
    let body: Body

    init(messageType: String, id: Int? = nil, seq: Int? = nil, body: Body) {
        self.messageType = messageType
        self.id = id
        self.seq = seq
        self.body = body
    }

    enum CodingKeys: String, CodingKey {
        case messageType = "type"
        case id
        case seq
        case body
    }
}

struct EmptyBody: Codable, Sendable {}

struct HelloBody: Codable, Sendable {
    let `protocol`: Int
    let appVersion: String
    let device: String

    enum CodingKeys: String, CodingKey {
        case `protocol`
        case appVersion = "app_version"
        case device
    }
}

struct WelcomeBody: Codable, Sendable {
    let `protocol`: Int
    let serverVersion: String
    let capabilities: [String]
    let sessionID: String
    let audioToken: String

    enum CodingKeys: String, CodingKey {
        case `protocol`
        case serverVersion = "server_version"
        case capabilities
        case sessionID = "session_id"
        case audioToken = "audio_token"
    }
}

struct ResumeBody: Codable, Sendable {
    let sessionID: String
    let lastSeq: Int

    enum CodingKeys: String, CodingKey {
        case sessionID = "session_id"
        case lastSeq = "last_seq"
    }
}

struct ReplaySnapshot: Codable, Sendable {
    let jobs: [JobSummary]
    let episodes: [EpisodeSummary]
}

struct ReplayGapBody: Codable, Sendable {
    let snapshot: ReplaySnapshot
}

struct ListEpisodesBody: Codable, Sendable {}

struct VerificationCounts: Codable, Sendable, Hashable {
    let passed: Int
    let failed: Int
    let notVerified: Int
    let missingAudio: Int

    enum CodingKeys: String, CodingKey {
        case passed
        case failed
        case notVerified = "not_verified"
        case missingAudio = "missing_audio"
    }
}

struct EpisodeSummary: Codable, Identifiable, Sendable, Hashable {
    let episodeID: String
    let title: String
    let turnCount: Int
    let totalMS: Int
    let renderedAt: String
    let verification: VerificationCounts
    let audioStaleTurns: Int

    var id: String { episodeID }

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
        case title
        case turnCount = "turn_count"
        case totalMS = "total_ms"
        case renderedAt = "rendered_at"
        case verification
        case audioStaleTurns = "audio_stale_turns"
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        episodeID = try container.decode(String.self, forKey: .episodeID)
        title = try container.decode(String.self, forKey: .title)
        turnCount = try container.decode(Int.self, forKey: .turnCount)
        totalMS = try container.decode(Int.self, forKey: .totalMS)
        renderedAt = try container.decode(String.self, forKey: .renderedAt)
        verification = try container.decode(VerificationCounts.self, forKey: .verification)
        audioStaleTurns = try container.decodeIfPresent(Int.self, forKey: .audioStaleTurns) ?? 0
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(episodeID, forKey: .episodeID)
        try container.encode(title, forKey: .title)
        try container.encode(turnCount, forKey: .turnCount)
        try container.encode(totalMS, forKey: .totalMS)
        try container.encode(renderedAt, forKey: .renderedAt)
        try container.encode(verification, forKey: .verification)
        if audioStaleTurns != 0 {
            try container.encode(audioStaleTurns, forKey: .audioStaleTurns)
        }
    }
}

struct EpisodesBody: Codable, Sendable {
    let episodes: [EpisodeSummary]
}

struct OpenEpisodeBody: Codable, Sendable {
    let episodeID: String

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
    }
}

struct Speaker: Codable, Identifiable, Sendable, Hashable {
    let id: String
    let name: String
}

struct EpisodeBody: Codable, Sendable {
    let episodeID: String
    let title: String
    let turnCount: Int
    let totalMS: Int
    let speakers: [Speaker]

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
        case title
        case turnCount = "turn_count"
        case totalMS = "total_ms"
        case speakers
    }
}

struct TurnsBody: Codable, Sendable {
    let episodeID: String
    let offset: Int
    let limit: Int

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
        case offset
        case limit
    }
}

enum TurnVerification: String, Codable, Sendable, CaseIterable {
    case passed
    case failed
    case notVerified = "not_verified"
    case missingAudio = "missing_audio"

    var label: String {
        switch self {
        case .passed: "Passed"
        case .failed: "Failed"
        case .notVerified: "Not verified"
        case .missingAudio: "Missing audio"
        }
    }
}

struct Turn: Codable, Identifiable, Sendable, Hashable {
    let index: Int
    let id: String
    let speaker: String
    let startMS: Int
    let endMS: Int
    let text: String
    let verification: TurnVerification
    let audioStale: Bool

    var durationMS: Int { max(0, endMS - startMS) }

    enum CodingKeys: String, CodingKey {
        case index
        case id
        case speaker
        case startMS = "start_ms"
        case endMS = "end_ms"
        case text
        case verification
        case audioStale = "audio_stale"
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        index = try container.decode(Int.self, forKey: .index)
        id = try container.decode(String.self, forKey: .id)
        speaker = try container.decode(String.self, forKey: .speaker)
        startMS = try container.decode(Int.self, forKey: .startMS)
        endMS = try container.decode(Int.self, forKey: .endMS)
        text = try container.decode(String.self, forKey: .text)
        verification = try container.decode(TurnVerification.self, forKey: .verification)
        audioStale = try container.decodeIfPresent(Bool.self, forKey: .audioStale) ?? false
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(index, forKey: .index)
        try container.encode(id, forKey: .id)
        try container.encode(speaker, forKey: .speaker)
        try container.encode(startMS, forKey: .startMS)
        try container.encode(endMS, forKey: .endMS)
        try container.encode(text, forKey: .text)
        try container.encode(verification, forKey: .verification)
        if audioStale {
            try container.encode(audioStale, forKey: .audioStale)
        }
    }
}

struct TurnPageBody: Codable, Sendable {
    let episodeID: String
    let offset: Int
    let turns: [Turn]

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
        case offset
        case turns
    }
}

struct GetTurnTextBody: Codable, Sendable {
    let episodeID: String
    let index: Int

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
        case index
    }
}

struct TurnTextBody: Codable, Sendable {
    let episodeID: String
    let index: Int
    let body: String
    let scriptSHA256: String
    let audioStale: Bool

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
        case index
        case body
        case scriptSHA256 = "script_sha256"
        case audioStale = "audio_stale"
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        episodeID = try container.decode(String.self, forKey: .episodeID)
        index = try container.decode(Int.self, forKey: .index)
        body = try container.decode(String.self, forKey: .body)
        scriptSHA256 = try container.decode(String.self, forKey: .scriptSHA256)
        audioStale = try container.decodeIfPresent(Bool.self, forKey: .audioStale) ?? false
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(episodeID, forKey: .episodeID)
        try container.encode(index, forKey: .index)
        try container.encode(body, forKey: .body)
        try container.encode(scriptSHA256, forKey: .scriptSHA256)
        if audioStale {
            try container.encode(audioStale, forKey: .audioStale)
        }
    }
}

struct EditTurnBody: Codable, Sendable {
    let episodeID: String
    let index: Int
    let newBody: String
    let scriptSHA256: String

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
        case index
        case newBody = "new_body"
        case scriptSHA256 = "script_sha256"
    }
}

struct EditResultBody: Codable, Sendable {
    let episodeID: String
    let index: Int
    let scriptSHA256: String

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
        case index
        case scriptSHA256 = "script_sha256"
    }
}

struct IncompatibleBody: Codable, Sendable {
    let min: Int
    let max: Int
}

struct ErrorBody: Codable, Sendable {
    let code: String
    let message: String
}

struct PlanJobBody: Codable, Sendable {
    let episodeID: String
    let preset: String
    let turns: [Int]

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
        case preset
        case turns
    }
}

struct JobPlanBody: Codable, Sendable {
    let planID: String
    let expiresInS: Int
    let commandLine: String
    let synthesizes: Bool
    let overwrites: [String]
    let checkpointFiles: Int
    let checkpointBytes: Int

    enum CodingKeys: String, CodingKey {
        case planID = "plan_id"
        case expiresInS = "expires_in_s"
        case commandLine = "command_line"
        case synthesizes
        case overwrites
        case checkpointFiles = "checkpoint_files"
        case checkpointBytes = "checkpoint_bytes"
    }
}

struct StartJobBody: Codable, Sendable {
    let planID: String

    enum CodingKeys: String, CodingKey { case planID = "plan_id" }
}

struct JobStartedBody: Codable, Sendable {
    let jobID: String
    let episodeID: String
    let preset: String

    enum CodingKeys: String, CodingKey {
        case jobID = "job_id"
        case episodeID = "episode_id"
        case preset
    }
}

struct JobLineBody: Codable, Sendable, Identifiable {
    let jobID: String
    let stream: String
    let text: String
    var id: UUID = UUID()

    enum CodingKeys: String, CodingKey {
        case jobID = "job_id"
        case stream
        case text
    }
}

struct JobProgressEvent: Codable, Sendable {
    let type: String
    let turn: Int?
}

struct JobProgressBody: Codable, Sendable {
    let jobID: String
    let event: JobProgressEvent

    enum CodingKeys: String, CodingKey {
        case jobID = "job_id"
        case event
    }
}

struct JobExitedBody: Codable, Sendable {
    let jobID: String
    let code: Int?
    let canceled: Bool

    enum CodingKeys: String, CodingKey {
        case jobID = "job_id"
        case code
        case canceled
    }
}

struct CancelJobBody: Codable, Sendable {
    let jobID: String

    enum CodingKeys: String, CodingKey { case jobID = "job_id" }
}

struct ListJobsBody: Codable, Sendable {}

struct JobSummary: Codable, Sendable, Identifiable {
    let jobID: String
    let episodeID: String
    let preset: String
    let state: String
    var id: String { jobID }

    enum CodingKeys: String, CodingKey {
        case jobID = "job_id"
        case episodeID = "episode_id"
        case preset
        case state
    }
}

struct JobsBody: Codable, Sendable {
    let jobs: [JobSummary]
}

struct EpisodeChangedBody: Codable, Sendable {
    let episodeID: String

    enum CodingKeys: String, CodingKey { case episodeID = "episode_id" }
}

struct ListCheckpointsBody: Codable, Sendable {
    let episodeID: String

    enum CodingKeys: String, CodingKey { case episodeID = "episode_id" }
}

struct Checkpoint: Codable, Sendable, Identifiable, Hashable {
    let checkpointID: String
    let version: Int
    let createdAt: String
    let preset: String
    let turns: [Int]
    let files: [String]
    let bytes: Int
    var id: String { checkpointID }

    enum CodingKeys: String, CodingKey {
        case checkpointID = "checkpoint_id"
        case version
        case createdAt = "created_at"
        case preset
        case turns
        case files
        case bytes
    }
}

struct CheckpointsBody: Codable, Sendable {
    let checkpoints: [Checkpoint]
}

struct PlanRestoreBody: Codable, Sendable {
    let episodeID: String
    let checkpointID: String

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
        case checkpointID = "checkpoint_id"
    }
}

struct RestorePlanBody: Codable, Sendable {
    let planID: String

    enum CodingKeys: String, CodingKey { case planID = "plan_id" }
}

struct RestoreCheckpointBody: Codable, Sendable {
    let planID: String

    enum CodingKeys: String, CodingKey { case planID = "plan_id" }
}

struct MessageHeader: Decodable, Sendable {
    let messageType: String
    let id: Int?
    let seq: Int?

    enum CodingKeys: String, CodingKey {
        case messageType = "type"
        case id
        case seq
    }
}
