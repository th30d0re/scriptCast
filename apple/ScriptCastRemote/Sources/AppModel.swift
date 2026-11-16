import Foundation
import UIKit

enum JobPreset: String, CaseIterable, Identifiable {
    case turnIndex = "turn-index"
    case verify
    case repair
    case precisionInsert = "precision-insert"

    var id: String { rawValue }
}

@MainActor
final class AppModel: ObservableObject {
    @Published var connectionState: RemoteClient.ConnectionState = .disconnected
    @Published var tailnetLogin: String?
    private var connectionAttempt = UUID()
    @Published var episodes: [EpisodeSummary] = []
    @Published var selectedEpisodeID: String?
    @Published var episode: EpisodeBody?
    @Published var turns: [Turn] = []
    @Published var errorMessage: String?
    @Published var isLoading = false
    @Published var showsSettings = false
    @Published var showsPairing = false
    @Published var showsTurns = false
    @Published var showsSelectedTurn = false
    @Published var showsJobs = false
    @Published var selectedPreset: JobPreset = .turnIndex
    @Published var jobPlan: JobPlanBody?
    @Published var activeJob: JobSummary?
    @Published var jobLines: [JobLineBody] = []
    @Published var jobProgress: JobProgressBody?
    @Published var jobExit: JobExitedBody?
    @Published var checkpoints: [Checkpoint] = []
    @Published var restorePlan: RestorePlanBody?
    @Published var restoreCheckpoint: Checkpoint?
    @Published var isJobActionInFlight = false
    @Published var editingTurn: TurnTextBody?
    @Published var editDraft = ""
    @Published var editedTurnBodies: [Int: String] = [:]
    @Published var editedTurnIndices: Set<Int> = []
    @Published var isTurnEditInFlight = false
    @Published var loadedTurnTexts: [Int: String] = [:]
    @Published var loadingTurnIndices: Set<Int> = []
    @Published var turnTextBusyIndices: Set<Int> = []
    @Published var staleTurnIndices: Set<Int> = []

    let client = RemoteClient()
    let player = TurnPlayer()
    private var stateTask: Task<Void, Never>?
    private var eventTask: Task<Void, Never>?
    private var turnTextTasks: [Int: Task<Void, Never>] = [:]

    init() {
        stateTask = Task { [weak self, states = client.states] in
            for await state in states {
                guard let self else { return }
                self.connectionState = state
                if case .failed(let message) = state {
                    self.errorMessage = message
                } else if case .connected = state,
                          let message = self.errorMessage,
                          message == "Reconnecting"
                            || message == "Mac unreachable"
                            || message == "Not your tailnet login"
                            || message.hasPrefix("Server supports protocol") {
                    self.errorMessage = nil
                }
            }
        }
        eventTask = Task { [weak self, events = client.events] in
            for await event in events {
                guard let self else { return }
                await self.handle(event)
            }
        }
    }

    deinit {
        stateTask?.cancel()
        eventTask?.cancel()
    }

    func connect(endpoint: String) async {
        let attempt = UUID()
        connectionAttempt = attempt
        tailnetLogin = nil
        isLoading = true
        errorMessage = nil
        do {
            let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "1.0"
            _ = try await client.connect(endpoint: endpoint, appVersion: version, device: UIDevice.current.name)
            await loadTailnetLogin(endpoint: endpoint, attempt: attempt)
            episodes = try await client.listEpisodes()
        } catch {
            errorMessage = error.localizedDescription
        }
        isLoading = false
    }

    private func loadTailnetLogin(endpoint: String, attempt: UUID) async {
        guard let host = URLComponents(string: endpoint)?.host else { return }
        var components = URLComponents()
        components.scheme = "https"
        components.host = host
        components.path = "/v1/health"
        guard let url = components.url else { return }
        struct Health: Decodable {
            let ok: Bool
            let login: String?
        }
        var request = URLRequest(url: url)
        request.httpMethod = "GET"
        request.timeoutInterval = 10
        request.cachePolicy = .reloadIgnoringLocalCacheData
        do {
            let (data, response) = try await URLSession.shared.data(for: request)
            guard let response = response as? HTTPURLResponse,
                  (200..<300).contains(response.statusCode) else { return }
            let health = try JSONDecoder().decode(Health.self, from: data)
            guard health.ok, connectionAttempt == attempt,
                  let login = health.login?.trimmingCharacters(in: .whitespacesAndNewlines),
                  !login.isEmpty else { return }
            tailnetLogin = login
        } catch {
            // Identity is optional; leave it nil without retrying.
        }
    }

    func selectEpisode(_ summary: EpisodeSummary) async {
        if selectedEpisodeID != summary.episodeID {
            editingTurn = nil
            editDraft = ""
            editedTurnBodies = [:]
            editedTurnIndices = []
            loadedTurnTexts = [:]
            loadingTurnIndices = []
            turnTextBusyIndices = []
            staleTurnIndices = []
            turnTextTasks.values.forEach { $0.cancel() }
            turnTextTasks.removeAll()
        }
        selectedEpisodeID = summary.episodeID
        await loadEpisode(summary.episodeID)
    }

    func isTurnTextBusy(_ index: Int) -> Bool {
        turnTextBusyIndices.contains(index)
    }

    func isAudioStale(for turn: Turn) -> Bool {
        turn.audioStale || staleTurnIndices.contains(turn.index)
    }

    func planStaleTurnRerender(_ turn: Turn) async {
        guard let episodeID = selectedEpisodeID else { return }
        isJobActionInFlight = true
        errorMessage = nil
        do {
            jobPlan = try await client.planJob(
                episodeID: episodeID,
                preset: JobPreset.precisionInsert.rawValue,
                turns: [turn.index]
            )
            showsJobs = true
        } catch {
            errorMessage = error.localizedDescription
        }
        isJobActionInFlight = false
    }

    func reloadCurrentEpisode() async {
        guard let episodeID = selectedEpisodeID else { return }
        await loadEpisode(episodeID)
    }

    func text(for turn: Turn) -> String {
        if let edited = editedTurnBodies[turn.index] {
            return edited
        }
        if let loaded = loadedTurnTexts[turn.index] {
            return loaded
        }
        return turn.text
    }

    func loadTurnTextIfNeeded(for turn: Turn) async {
        if editedTurnBodies[turn.index] != nil || loadedTurnTexts[turn.index] != nil {
            return
        }
        if let existing = turnTextTasks[turn.index] {
            await existing.value
            return
        }
        guard let episodeID = selectedEpisodeID else { return }

        let task = Task { @MainActor in
            defer {
                loadingTurnIndices.remove(turn.index)
                turnTextTasks.removeValue(forKey: turn.index)
            }
            while !Task.isCancelled {
                loadingTurnIndices.insert(turn.index)
                do {
                    let loaded = try await client.getTurnText(episodeID: episodeID, index: turn.index)
                    loadedTurnTexts[turn.index] = loaded.body
                    turnTextBusyIndices.remove(turn.index)
                    if loaded.audioStale {
                        staleTurnIndices.insert(turn.index)
                    } else {
                        staleTurnIndices.remove(turn.index)
                    }
                    return
                } catch {
                    loadingTurnIndices.remove(turn.index)
                    if Self.isBusyError(error) {
                        turnTextBusyIndices.insert(turn.index)
                        try? await Task.sleep(nanoseconds: 5_000_000_000)
                        continue
                    }
                    turnTextBusyIndices.remove(turn.index)
                    // Keep turn.text as fallback if loading fails
                    return
                }
            }
        }
        turnTextTasks[turn.index] = task
        await task.value
    }

    private static func isBusyError(_ error: Error) -> Bool {
        if let client = error as? RemoteClient.ClientError,
           case .server(let code, _) = client,
           code == "busy" {
            return true
        }
        return false
    }

    func beginEditing(_ turn: Turn) async {
        guard let episodeID = selectedEpisodeID else { return }
        isTurnEditInFlight = true
        errorMessage = nil
        do {
            let loaded = try await client.getTurnText(episodeID: episodeID, index: turn.index)
            editingTurn = loaded
            loadedTurnTexts[turn.index] = loaded.body
            if loaded.audioStale {
                staleTurnIndices.insert(turn.index)
            } else {
                staleTurnIndices.remove(turn.index)
            }
            editDraft = editedTurnBodies[turn.index] ?? loaded.body
        } catch {
            errorMessage = error.localizedDescription
        }
        isTurnEditInFlight = false
    }

    func cancelEditing() {
        editingTurn = nil
        editDraft = ""
    }

    func saveEditedTurn() async {
        guard let loaded = editingTurn else { return }
        isTurnEditInFlight = true
        errorMessage = nil
        do {
            _ = try await client.editTurn(
                episodeID: loaded.episodeID,
                index: loaded.index,
                newBody: editDraft,
                scriptSHA256: loaded.scriptSHA256
            )
            editedTurnBodies[loaded.index] = editDraft
            loadedTurnTexts[loaded.index] = editDraft
            editedTurnIndices.insert(loaded.index)
            editingTurn = nil
            editDraft = ""
        } catch {
            errorMessage = error.localizedDescription
        }
        isTurnEditInFlight = false
    }

    func planEditedTurns() async {
        guard let episodeID = selectedEpisodeID, !editedTurnIndices.isEmpty else { return }
        isJobActionInFlight = true
        errorMessage = nil
        do {
            jobPlan = try await client.planJob(
                episodeID: episodeID,
                preset: JobPreset.precisionInsert.rawValue,
                turns: editedTurnIndices.sorted()
            )
            showsJobs = true
        } catch {
            errorMessage = error.localizedDescription
        }
        isJobActionInFlight = false
    }

    func planSelectedJob() async {
        guard let episodeID = selectedEpisodeID else { return }
        isJobActionInFlight = true
        errorMessage = nil
        do {
            let plan = try await client.planJob(episodeID: episodeID, preset: selectedPreset.rawValue)
            if plan.synthesizes || !plan.overwrites.isEmpty {
                jobPlan = plan
            } else {
                await startJob(plan)
            }
        } catch {
            errorMessage = error.localizedDescription
        }
        isJobActionInFlight = false
    }

    func confirmJob() async {
        guard let jobPlan else { return }
        isJobActionInFlight = true
        await startJob(jobPlan)
        isJobActionInFlight = false
    }

    func cancelJob() async {
        guard let jobID = activeJob?.jobID else { return }
        do {
            try await client.cancelJob(jobID: jobID)
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func refreshJobs() async {
        do {
            let jobs = try await client.listJobs()
            if let episodeID = selectedEpisodeID,
               let job = jobs.first(where: { $0.episodeID == episodeID && $0.state == "running" }) {
                activeJob = job
            }
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func loadCheckpoints() async {
        guard let episodeID = selectedEpisodeID else { return }
        do {
            checkpoints = try await client.listCheckpoints(episodeID: episodeID)
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func planRestore(_ checkpoint: Checkpoint) async {
        guard let episodeID = selectedEpisodeID else { return }
        isJobActionInFlight = true
        errorMessage = nil
        do {
            restorePlan = try await client.planRestore(
                episodeID: episodeID,
                checkpointID: checkpoint.checkpointID
            )
            restoreCheckpoint = checkpoint
        } catch {
            errorMessage = error.localizedDescription
        }
        isJobActionInFlight = false
    }

    func confirmRestore() async {
        guard let restorePlan else { return }
        isJobActionInFlight = true
        do {
            try await client.restoreCheckpoint(planID: restorePlan.planID)
            self.restorePlan = nil
            restoreCheckpoint = nil
        } catch {
            errorMessage = error.localizedDescription
        }
        isJobActionInFlight = false
    }

    private func loadEpisode(_ episodeID: String) async {
        isLoading = true
        errorMessage = nil
        do {
            async let episodeRequest = client.openEpisode(episodeID)
            async let turnsRequest = client.turns(episodeID: episodeID)
            let (loadedEpisode, page) = try await (episodeRequest, turnsRequest)
            episode = loadedEpisode
            turns = page.turns
            staleTurnIndices = Set(page.turns.filter(\.audioStale).map(\.index))
            player.configure(turns: page.turns, episodeID: episodeID) { [client] episodeID, index in
                await client.audioURL(episodeID: episodeID, turnIndex: index)
            }
            if let first = page.turns.first {
                Task { await self.loadTurnTextIfNeeded(for: first) }
            }
        } catch {
            errorMessage = error.localizedDescription
        }
        isLoading = false
    }

    private func startJob(_ plan: JobPlanBody) async {
        do {
            let started = try await client.startJob(planID: plan.planID)
            activeJob = JobSummary(
                jobID: started.jobID,
                episodeID: started.episodeID,
                preset: started.preset,
                state: "running"
            )
            jobPlan = nil
            jobLines = []
            jobProgress = nil
            jobExit = nil
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private func handle(_ event: RemoteEvent) async {
        switch event {
        case .jobLine(let line):
            guard line.jobID == activeJob?.jobID else { return }
            jobLines.append(line)
        case .jobProgress(let progress):
            guard progress.jobID == activeJob?.jobID else { return }
            jobProgress = progress
        case .jobExited(let exited):
            guard exited.jobID == activeJob?.jobID else { return }
            jobExit = exited
            if let job = activeJob {
                activeJob = JobSummary(
                    jobID: job.jobID,
                    episodeID: job.episodeID,
                    preset: job.preset,
                    state: exited.canceled ? "canceled" : "exited"
                )
            }
        case .episodeChanged(let changed):
            if changed.episodeID == selectedEpisodeID {
                await loadEpisode(changed.episodeID)
                await loadCheckpoints()
            }
        case .replayGap(let gap):
            episodes = gap.snapshot.episodes
            jobLines = []
            jobProgress = nil
            jobExit = nil
            let episodeID = selectedEpisodeID
            activeJob = gap.snapshot.jobs.first {
                $0.state == "running" && (episodeID == nil || $0.episodeID == episodeID)
            }
            if let episodeID {
                await loadEpisode(episodeID)
            }
        case .error(let error):
            errorMessage = "\(error.message) (\(error.code))"
        }
    }
}
