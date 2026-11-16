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

    var id: String { episodeID }

    enum CodingKeys: String, CodingKey {
        case episodeID = "episode_id"
        case title
        case turnCount = "turn_count"
        case totalMS = "total_ms"
        case renderedAt = "rendered_at"
        case verification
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

    var durationMS: Int { max(0, endMS - startMS) }

    enum CodingKeys: String, CodingKey {
        case index
        case id
        case speaker
        case startMS = "start_ms"
        case endMS = "end_ms"
        case text
        case verification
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

struct IncompatibleBody: Codable, Sendable {
    let min: Int
    let max: Int
}

struct ErrorBody: Codable, Sendable {
    let code: String
    let message: String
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
