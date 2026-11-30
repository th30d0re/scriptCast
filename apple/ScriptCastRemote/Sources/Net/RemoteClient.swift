import Foundation
import Network

enum RemoteEvent: Sendable {
    case jobLine(JobLineBody)
    case jobProgress(JobProgressBody)
    case jobExited(JobExitedBody)
    case episodeChanged(EpisodeChangedBody)
    case replayGap(ReplayGapBody)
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
            case .invalidEndpoint: "Mac unreachable"
            case .notConnected: "Not connected to scriptCast."
            case .unexpectedReply(let type): "Unexpected server reply: \(type)."
            case .incompatible(let min, let max): "Server supports protocol \(min)…\(max), not protocol 1."
            case .server(let code, let message): code == "connection" ? message : "\(message) (\(code))"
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
    private var appVersion = ""
    private var device = ""
    private var sessionID: String?
    private var lastSeq = 0
    private var heldEvents: [(seq: Int, data: Data)] = []
    private var resumeInFlight = false
    private var jumpToNextSeq = false
    private var reconnectTask: Task<Void, Never>?
    private var pingTask: Task<Void, Never>?
    private var intentionallyDisconnected = false
    private var socketReady = false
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
        intentionallyDisconnected = true
        tearDownConnection(state: nil)
        guard let url = URL(string: endpointString),
              ["ws", "wss"].contains(url.scheme?.lowercased() ?? ""),
              url.host != nil else {
            throw ClientError.invalidEndpoint
        }

        endpoint = url
        self.appVersion = appVersion
        self.device = device
        sessionID = nil
        lastSeq = 0
        heldEvents.removeAll()
        resumeInFlight = false
        jumpToNextSeq = false
        intentionallyDisconnected = false
        return try await establishConnection(isReconnect: false)
    }

    private func establishConnection(isReconnect: Bool) async throws -> WelcomeBody {
        guard let url = endpoint else { throw ClientError.invalidEndpoint }
        // Stay in `.connecting` while the attempt is in progress. Publishing
        // `.failed` here makes `waitUntilReady` throw before the socket exists,
        // so a reconnect could never succeed. The drop itself already published
        // "Reconnecting" / "Mac unreachable" / "Not your tailnet login".
        publish(.connecting)
        socketReady = false
        if isReconnect { resumeInFlight = true }

        let webSocket = NWProtocolWebSocket.Options()
        webSocket.autoReplyPing = true
        if let key = Self.lanKey(in: url) {
            webSocket.setAdditionalHeaders([(name: "X-ScriptCast-Key", value: key)])
        }
        let parameters = url.scheme?.lowercased() == "wss"
            ? NWParameters(tls: NWProtocolTLS.Options())
            : NWParameters(tls: nil)
        parameters.defaultProtocolStack.applicationProtocols.insert(webSocket, at: 0)

        let newConnection = NWConnection(to: .url(url), using: parameters)
        connection = newConnection
        newConnection.stateUpdateHandler = { [weak self, weak newConnection] state in
            guard let newConnection else { return }
            Task { await self?.handleConnectionState(state, from: newConnection) }
        }
        newConnection.start(queue: DispatchQueue(label: "app.scriptcast.remote.websocket"))
        receiveNext(on: newConnection)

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
        if isReconnect, let previousSession = sessionID {
            do {
                try await sendOnly(
                    type: "resume",
                    body: ResumeBody(sessionID: previousSession, lastSeq: lastSeq)
                )
            } catch {
                resumeInFlight = false
                heldEvents.removeAll()
                throw error
            }
        }
        sessionID = welcome.body.sessionID
        resumeInFlight = false
        drainHeldEvents()
        startPingLoop(for: newConnection)
        publish(.connected)
        return welcome.body
    }

    func disconnect() {
        intentionallyDisconnected = true
        reconnectTask?.cancel()
        reconnectTask = nil
        tearDownConnection(state: .disconnected)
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
        return Self.httpURL(
            from: endpoint,
            path: "/v1/episodes/\(episodeID)/turns/\(turnIndex)/audio",
            query: [URLQueryItem(name: "t", value: audioToken)]
        )
    }

    /// The local-network key (`k`) carried in a `ws://…/v1/ws?k=` endpoint.
    /// Tailscale endpoints have none.
    nonisolated static func lanKey(in endpoint: URL) -> String? {
        URLComponents(url: endpoint, resolvingAgainstBaseURL: false)?
            .queryItems?.first(where: { $0.name == "k" })?.value
    }

    /// An HTTP route on the same server as the WebSocket endpoint:
    /// `wss` maps to `https`, `ws` to `http`, the port is kept, and a
    /// local-network key rides along as `k`.
    nonisolated static func httpURL(from endpoint: URL, path: String, query: [URLQueryItem] = []) -> URL? {
        var components = URLComponents(url: endpoint, resolvingAgainstBaseURL: false)
        switch endpoint.scheme?.lowercased() {
        case "wss": components?.scheme = "https"
        case "ws": components?.scheme = "http"
        default: return nil
        }
        let suffix = "/v1/ws"
        let current = components?.path ?? ""
        let base = current.hasSuffix(suffix) ? String(current.dropLast(suffix.count)) : ""
        components?.path = base + path
        var items = query
        if let key = lanKey(in: endpoint) {
            items.append(URLQueryItem(name: "k", value: key))
        }
        components?.queryItems = items.isEmpty ? nil : items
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
        if socketReady { return }
        switch currentState {
        case .connected:
            return
        case .failed(let message):
            throw ClientError.server("connection", message)
        case .connecting, .disconnected:
            try await withCheckedThrowingContinuation { continuation in
                if socketReady {
                    continuation.resume()
                } else if case .failed(let message) = currentState {
                    continuation.resume(throwing: ClientError.server("connection", message))
                } else {
                    readyContinuation = continuation
                }
            }
        }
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
        if header.messageType == "replay_gap" {
            heldEvents.removeAll()
            jumpToNextSeq = true
            resumeInFlight = false
        }
        if ["job_line", "job_progress", "job_exited", "episode_changed"].contains(header.messageType),
           let seq = header.seq {
            holdOrDeliver(seq: seq, data: data, header: header)
            return
        }
        deliver(data, header: header)
    }

    /// Events can arrive out of order across a resume: a live line newer than
    /// `lastSeq` may land before the replay of the hole. Hold those until the
    /// missing sequence numbers show up, and after `replay_gap` take the next
    /// sequence as the new baseline instead of applying a partial replay.
    private func holdOrDeliver(seq: Int, data: Data, header: MessageHeader) {
        if jumpToNextSeq {
            jumpToNextSeq = false
            lastSeq = seq
            deliver(data, header: header)
            drainHeldEvents()
            return
        }
        if seq <= lastSeq { return }
        // A new session has no cursor yet. The first live event may not be seq 1.
        if lastSeq == 0 && !resumeInFlight {
            lastSeq = seq
            deliver(data, header: header)
            drainHeldEvents()
            return
        }
        if resumeInFlight || seq > lastSeq + 1 {
            heldEvents.append((seq, data))
            if !resumeInFlight { drainHeldEvents() }
            return
        }
        lastSeq = seq
        deliver(data, header: header)
        drainHeldEvents()
    }

    private func drainHeldEvents() {
        guard !resumeInFlight else { return }
        var progressed = true
        while progressed {
            progressed = false
            heldEvents.sort { $0.seq < $1.seq }
            heldEvents.removeAll { $0.seq <= lastSeq }
            guard let next = heldEvents.first else { return }
            if jumpToNextSeq || next.seq == lastSeq + 1 {
                jumpToNextSeq = false
                heldEvents.removeFirst()
                lastSeq = next.seq
                guard let header = try? JSONDecoder().decode(MessageHeader.self, from: next.data) else { continue }
                deliver(next.data, header: header)
                progressed = true
            }
        }
    }

    private func deliver(_ data: Data, header: MessageHeader) {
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
        case "replay_gap":
            if let value = try? decoder.decode(Envelope<ReplayGapBody>.self, from: data) {
                eventContinuation.yield(.replayGap(value.body))
            }
        case "error":
            if let value = try? decoder.decode(Envelope<ErrorBody>.self, from: data) {
                eventContinuation.yield(.error(value.body))
            }
        default:
            break
        }
    }

    private func handleConnectionState(_ state: NWConnection.State, from source: NWConnection) async {
        guard source === connection else { return }
        switch state {
        case .setup, .preparing:
            break
        case .ready:
            socketReady = true
            readyContinuation?.resume()
            readyContinuation = nil
        case .failed(let error):
            await connectionDropped(error, source: source)
        case .cancelled:
            if !intentionallyDisconnected { await connectionDropped(ClientError.notConnected, source: source) }
        case .waiting(let error):
            await connectionDropped(error, source: source)
        @unknown default:
            await connectionDropped(ClientError.notConnected, source: source)
        }
    }

    private func handleReceiveError(_ error: NWError) async {
        guard let connection else { return }
        await connectionDropped(error, source: connection)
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

    private func connectionDropped(_ error: Error, source: NWConnection) async {
        guard source === connection, !intentionallyDisconnected else { return }
        let message = await connectionMessage(for: error)
        tearDownConnection(state: .failed(message))
        scheduleReconnect()
    }

    private func connectionMessage(for error: Error) async -> String {
        if isUnresolved(error) { return "Mac unreachable" }
        switch await healthProbe() {
        case .unresolved:
            return "Mac unreachable"
        case .status(403):
            return "Not your tailnet login"
        case .status, .other:
            break
        }
        if String(describing: error).contains("403") { return "Not your tailnet login" }
        return "Reconnecting"
    }

    private enum HealthProbe {
        case status(Int)
        case unresolved
        case other
    }

    private func isUnresolved(_ error: Error) -> Bool {
        if let networkError = error as? NWError, case .dns = networkError { return true }
        if let urlError = error as? URLError {
            switch urlError.code {
            case .cannotFindHost, .dnsLookupFailed:
                return true
            default:
                break
            }
        }
        return false
    }

    /// Network.framework does not surface the HTTP status of a failed WebSocket
    /// upgrade, so a rejected login looks like any other drop. Probe the health
    /// route on the same host: Tailscale Serve adds the identity header, and the
    /// daemon answers 403 before the route when the login is not the owner's.
    private func healthProbe() async -> HealthProbe {
        guard let endpoint else { return .other }
        guard let url = Self.httpURL(from: endpoint, path: "/v1/health") else { return .other }
        var request = URLRequest(url: url)
        request.timeoutInterval = 4
        do {
            let (_, response) = try await URLSession.shared.data(for: request)
            guard let status = (response as? HTTPURLResponse)?.statusCode else { return .other }
            return .status(status)
        } catch {
            return isUnresolved(error) ? .unresolved : .other
        }
    }

    private func scheduleReconnect() {
        guard reconnectTask == nil, !intentionallyDisconnected else { return }
        reconnectTask = Task { [weak self] in
            await self?.runReconnectLoop()
        }
    }

    private func runReconnectLoop() async {
        var delay: UInt64 = 1
        while !Task.isCancelled {
            let jitter = Double.random(in: 0.8...1.2)
            try? await Task.sleep(for: .seconds(Double(delay) * jitter))
            guard !Task.isCancelled else { return }
            do {
                _ = try await establishConnection(isReconnect: true)
                reconnectTask = nil
                return
            } catch let error as ClientError {
                if case .incompatible = error {
                    publish(.failed(error.localizedDescription))
                    reconnectTask = nil
                    return
                }
                if case .server("connection", let message) = error {
                    publish(.failed(message))
                } else if case .invalidEndpoint = error {
                    publish(.failed("Mac unreachable"))
                    reconnectTask = nil
                    return
                } else {
                    publish(.failed(await connectionMessage(for: error)))
                }
            } catch {
                publish(.failed(await connectionMessage(for: error)))
            }
            delay = min(delay * 2, 30)
        }
    }

    private func startPingLoop(for source: NWConnection) {
        pingTask?.cancel()
        pingTask = Task { [weak self, weak source] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(15))
                guard !Task.isCancelled, let self, let source else { return }
                await self.sendPing(on: source)
            }
        }
    }

    private func sendPing(on source: NWConnection) {
        guard source === connection else { return }
        let metadata = NWProtocolWebSocket.Metadata(opcode: .ping)
        let context = NWConnection.ContentContext(identifier: "keepalive-ping", metadata: [metadata])
        source.send(content: nil, contentContext: context, isComplete: true, completion: .contentProcessed { [weak self, weak source] error in
            guard let error, let source else { return }
            Task { await self?.connectionDropped(error, source: source) }
        })
    }

    private func tearDownConnection(state: ConnectionState?) {
        pingTask?.cancel()
        pingTask = nil
        socketReady = false
        resumeInFlight = false
        heldEvents.removeAll()
        readyContinuation?.resume(throwing: ClientError.notConnected)
        readyContinuation = nil
        let oldConnection = connection
        connection = nil
        oldConnection?.stateUpdateHandler = nil
        oldConnection?.cancel()
        audioToken = nil
        failPending(with: ClientError.notConnected)
        if let state { publish(state) }
    }
}
