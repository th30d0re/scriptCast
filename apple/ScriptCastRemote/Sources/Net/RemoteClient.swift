import Foundation
import Network

enum RemoteEvent: Sendable {
    case jobLine(JobLineBody)
    case jobProgress(JobProgressBody)
    case jobExited(JobExitedBody)
    case episodeChanged(EpisodeChangedBody)
    case error(ErrorBody)
}

actor RemoteClient {
    enum ConnectionState: Sendable, Equatable {
        case disconnected
        case connecting
        case connected
        case failed(String)
    }

    enum ClientError: LocalizedError {
        case invalidEndpoint
        case notConnected
        case unexpectedReply(String)
        case incompatible(Int, Int)
        case server(String, String)

        var errorDescription: String? {
            switch self {
            case .invalidEndpoint: "The endpoint is not a valid WebSocket URL."
            case .notConnected: "Not connected to scriptCast Remote."
            case .unexpectedReply(let type): "Unexpected server reply: \(type)."
            case .incompatible(let min, let max): "Server supports protocol \(min)…\(max), not protocol 1."
            case .server(let code, let message): "\(message) (\(code))"
            }
        }
    }

    static let defaultEndpoint = "wss://host.ts.net/v1/ws"

    nonisolated let states: AsyncStream<ConnectionState>
    nonisolated let events: AsyncStream<RemoteEvent>
    private let stateContinuation: AsyncStream<ConnectionState>.Continuation
    private let eventContinuation: AsyncStream<RemoteEvent>.Continuation
    private var connection: NWConnection?
    private var pending: [Int: CheckedContinuation<Data, Error>] = [:]
    private var readyContinuation: CheckedContinuation<Void, Error>?
    private var currentState: ConnectionState = .disconnected
    private var nextID = 1
    private var endpoint: URL?
    private(set) var audioToken: String?

    init() {
        let pair = AsyncStream<ConnectionState>.makeStream(bufferingPolicy: .bufferingNewest(1))
        states = pair.stream
        stateContinuation = pair.continuation
        let eventPair = AsyncStream<RemoteEvent>.makeStream(bufferingPolicy: .bufferingNewest(500))
        events = eventPair.stream
        eventContinuation = eventPair.continuation
        stateContinuation.yield(.disconnected)
    }

    deinit {
        stateContinuation.finish()
        eventContinuation.finish()
    }

    func connect(endpoint endpointString: String, appVersion: String, device: String) async throws -> WelcomeBody {
        disconnect()
        guard let url = URL(string: endpointString),
              ["ws", "wss"].contains(url.scheme?.lowercased() ?? ""),
              url.host != nil else {
            throw ClientError.invalidEndpoint
        }

        endpoint = url
        publish(.connecting)

        let webSocket = NWProtocolWebSocket.Options()
        webSocket.autoReplyPing = true
        let parameters = url.scheme?.lowercased() == "wss"
            ? NWParameters(tls: NWProtocolTLS.Options())
            : NWParameters(tls: nil)
        parameters.defaultProtocolStack.applicationProtocols.insert(webSocket, at: 0)

        let connection = NWConnection(to: .url(url), using: parameters)
        self.connection = connection
        connection.stateUpdateHandler = { [weak self, weak connection] state in
            guard let connection else { return }
            Task { await self?.handleConnectionState(state, from: connection) }
        }
        connection.start(queue: DispatchQueue(label: "app.scriptcast.remote.websocket"))
        receiveNext(on: connection)

        try await waitUntilReady()
        let welcome: Envelope<WelcomeBody> = try await request(
            type: "hello",
            body: HelloBody(protocol: 1, appVersion: appVersion, device: device),
            expecting: "welcome"
        )
        guard welcome.body.protocol == 1 else {
            throw ClientError.incompatible(welcome.body.protocol, welcome.body.protocol)
        }
        audioToken = welcome.body.audioToken
        return welcome.body
    }

    func disconnect() {
        let oldConnection = connection
        connection = nil
        oldConnection?.cancel()
        publish(.disconnected)
        connection = nil
        audioToken = nil
        failPending(with: ClientError.notConnected)
        stateContinuation.yield(.disconnected)
    }

    func listEpisodes() async throws -> [EpisodeSummary] {
        let response: Envelope<EpisodesBody> = try await request(
            type: "list_episodes",
            body: ListEpisodesBody(),
            expecting: "episodes"
        )
        return response.body.episodes
    }

    func openEpisode(_ episodeID: String) async throws -> EpisodeBody {
        let response: Envelope<EpisodeBody> = try await request(
            type: "open_episode",
            body: OpenEpisodeBody(episodeID: episodeID),
            expecting: "episode"
        )
        return response.body
    }

    func turns(episodeID: String, offset: Int = 0, limit: Int = 500) async throws -> TurnPageBody {
        let response: Envelope<TurnPageBody> = try await request(
            type: "turns",
            body: TurnsBody(episodeID: episodeID, offset: offset, limit: limit),
            expecting: "turn_page"
        )
        return response.body
    }

    func getTurnText(episodeID: String, index: Int) async throws -> TurnTextBody {
        let response: Envelope<TurnTextBody> = try await request(
            type: "get_turn_text",
            body: GetTurnTextBody(episodeID: episodeID, index: index),
            expecting: "turn_text"
        )
        return response.body
    }

    func editTurn(
        episodeID: String,
        index: Int,
        newBody: String,
        scriptSHA256: String
    ) async throws -> EditResultBody {
        let response: Envelope<EditResultBody> = try await request(
            type: "edit_turn",
            body: EditTurnBody(
                episodeID: episodeID,
                index: index,
                newBody: newBody,
                scriptSHA256: scriptSHA256
            ),
            expecting: "edit_result"
        )
        return response.body
    }

    func planJob(episodeID: String, preset: String, turns: [Int] = []) async throws -> JobPlanBody {
        let response: Envelope<JobPlanBody> = try await request(
            type: "plan_job",
            body: PlanJobBody(episodeID: episodeID, preset: preset, turns: turns),
            expecting: "job_plan"
        )
        return response.body
    }

    func startJob(planID: String) async throws -> JobStartedBody {
        let response: Envelope<JobStartedBody> = try await request(
            type: "start_job",
            body: StartJobBody(planID: planID),
            expecting: "job_started"
        )
        return response.body
    }

    func cancelJob(jobID: String) async throws {
        try await sendOnly(type: "cancel_job", body: CancelJobBody(jobID: jobID))
    }

    func listJobs() async throws -> [JobSummary] {
        let response: Envelope<JobsBody> = try await request(
            type: "list_jobs",
            body: ListJobsBody(),
            expecting: "jobs"
        )
        return response.body.jobs
    }

    func listCheckpoints(episodeID: String) async throws -> [Checkpoint] {
        let response: Envelope<CheckpointsBody> = try await request(
            type: "list_checkpoints",
            body: ListCheckpointsBody(episodeID: episodeID),
            expecting: "checkpoints"
        )
        return response.body.checkpoints
    }

    func planRestore(episodeID: String, checkpointID: String) async throws -> RestorePlanBody {
        let response: Envelope<RestorePlanBody> = try await request(
            type: "plan_restore",
            body: PlanRestoreBody(episodeID: episodeID, checkpointID: checkpointID),
            expecting: "restore_plan"
        )
        return response.body
    }

    func restoreCheckpoint(planID: String) async throws {
        try await sendOnly(type: "restore_checkpoint", body: RestoreCheckpointBody(planID: planID))
    }

    func audioURL(episodeID: String, turnIndex: Int) -> URL? {
        guard let endpoint, let audioToken else { return nil }
        var components = URLComponents(url: endpoint, resolvingAgainstBaseURL: false)
        components?.scheme = "https"
        let suffix = "/v1/ws"
        let basePath = components?.path.hasSuffix(suffix) == true
            ? String((components?.path ?? "").dropLast(suffix.count))
            : ""
        components?.path = "\(basePath)/v1/episodes/\(episodeID)/turns/\(turnIndex)/audio"
        components?.queryItems = [URLQueryItem(name: "t", value: audioToken)]
        return components?.url
    }

    private func request<RequestBody: Codable & Sendable, ResponseBody: Codable & Sendable>(
        type: String,
        body: RequestBody,
        expecting expectedType: String
    ) async throws -> Envelope<ResponseBody> {
        guard let connection else { throw ClientError.notConnected }
        let id = nextID
        nextID += 1
        let request = Envelope(messageType: type, id: id, body: body)
        let encoded = try JSONEncoder().encode(request)

        let metadata = NWProtocolWebSocket.Metadata(opcode: .text)
        let context = NWConnection.ContentContext(identifier: "message-\(id)", metadata: [metadata])
        let data = try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Data, Error>) in
            pending[id] = continuation
            connection.send(content: encoded, contentContext: context, isComplete: true, completion: .contentProcessed { [weak self] error in
                if let error {
                    Task { await self?.failRequest(id: id, error: error) }
                }
            })
        }

        let header = try JSONDecoder().decode(MessageHeader.self, from: data)
        if header.messageType == "incompatible" {
            let response = try JSONDecoder().decode(Envelope<IncompatibleBody>.self, from: data)
            throw ClientError.incompatible(response.body.min, response.body.max)
        }
        if header.messageType == "error" {
            let response = try JSONDecoder().decode(Envelope<ErrorBody>.self, from: data)
            throw ClientError.server(response.body.code, response.body.message)
        }
        guard header.messageType == expectedType else {
            throw ClientError.unexpectedReply(header.messageType)
        }
        return try JSONDecoder().decode(Envelope<ResponseBody>.self, from: data)
    }

    private func sendOnly<Body: Codable & Sendable>(type: String, body: Body) async throws {
        guard let connection else { throw ClientError.notConnected }
        let id = nextID
        nextID += 1
        let encoded = try JSONEncoder().encode(Envelope(messageType: type, id: id, body: body))
        let metadata = NWProtocolWebSocket.Metadata(opcode: .text)
        let context = NWConnection.ContentContext(identifier: "message-\(id)", metadata: [metadata])
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
            connection.send(content: encoded, contentContext: context, isComplete: true, completion: .contentProcessed { error in
                if let error { continuation.resume(throwing: error) }
                else { continuation.resume() }
            })
        }
    }

    private func waitUntilReady() async throws {
        switch currentState {
        case .connected:
            return
        case .failed(let message):
            throw ClientError.server("connection", message)
        case .connecting, .disconnected:
            try await withCheckedThrowingContinuation { continuation in
                readyContinuation = continuation
            }
        }
        throw ClientError.notConnected
    }

    private func receiveNext(on connection: NWConnection) {
        connection.receiveMessage { [weak self, weak connection] data, _, _, error in
            guard let connection else { return }
            Task {
                if let error {
                    await self?.handleReceiveError(error)
                    return
                }
                if let data, !data.isEmpty {
                    await self?.handleIncoming(data)
                }
                await self?.receiveNext(on: connection)
            }
        }
    }

    private func handleIncoming(_ data: Data) {
        guard let header = try? JSONDecoder().decode(MessageHeader.self, from: data) else { return }
        if let id = header.id, let continuation = pending.removeValue(forKey: id) {
            continuation.resume(returning: data)
            return
        }
        let decoder = JSONDecoder()
        switch header.messageType {
        case "job_line":
            if let value = try? decoder.decode(Envelope<JobLineBody>.self, from: data) {
                eventContinuation.yield(.jobLine(value.body))
            }
        case "job_progress":
            if let value = try? decoder.decode(Envelope<JobProgressBody>.self, from: data) {
                eventContinuation.yield(.jobProgress(value.body))
            }
        case "job_exited":
            if let value = try? decoder.decode(Envelope<JobExitedBody>.self, from: data) {
                eventContinuation.yield(.jobExited(value.body))
            }
        case "episode_changed":
            if let value = try? decoder.decode(Envelope<EpisodeChangedBody>.self, from: data) {
                eventContinuation.yield(.episodeChanged(value.body))
            }
        case "error":
            if let value = try? decoder.decode(Envelope<ErrorBody>.self, from: data) {
                eventContinuation.yield(.error(value.body))
            }
        default:
            break
        }
    }

    private func handleConnectionState(_ state: NWConnection.State, from source: NWConnection) {
        guard source === connection else { return }
        switch state {
        case .setup, .preparing:
            publish(.connecting)
        case .ready:
            publish(.connected)
        case .failed(let error):
            publish(.failed(error.localizedDescription))
            failPending(with: error)
        case .cancelled:
            publish(.disconnected)
            failPending(with: ClientError.notConnected)
        case .waiting(let error):
            publish(.failed(error.localizedDescription))
        @unknown default:
            publish(.failed("Unknown connection state"))
        }
    }

    private func handleReceiveError(_ error: NWError) {
        publish(.failed(error.localizedDescription))
        failPending(with: error)
    }

    private func publish(_ state: ConnectionState) {
        currentState = state
        stateContinuation.yield(state)
        switch state {
        case .connected:
            readyContinuation?.resume()
            readyContinuation = nil
        case .failed(let message):
            readyContinuation?.resume(throwing: ClientError.server("connection", message))
            readyContinuation = nil
        case .disconnected:
            readyContinuation?.resume(throwing: ClientError.notConnected)
            readyContinuation = nil
        case .connecting:
            break
        }
    }

    private func failRequest(id: Int, error: Error) {
        pending.removeValue(forKey: id)?.resume(throwing: error)
    }

    private func failPending(with error: Error) {
        let continuations = pending.values
        pending.removeAll()
        continuations.forEach { $0.resume(throwing: error) }
    }
}
