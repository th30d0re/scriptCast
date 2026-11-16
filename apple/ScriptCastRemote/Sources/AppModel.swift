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
    @Published var episodes: [EpisodeSummary] = []
    @Published var selectedEpisodeID: String?
    @Published var episode: EpisodeBody?
    @Published var turns: [Turn] = []
    @Published var errorMessage: String?
    @Published var isLoading = false
    @Published var showsSettings = false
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

    let client = RemoteClient()
    let player = TurnPlayer()
    private var stateTask: Task<Void, Never>?
    private var eventTask: Task<Void, Never>?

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
        isLoading = true
        errorMessage = nil
        do {
            let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "1.0"
            _ = try await client.connect(endpoint: endpoint, appVersion: version, device: UIDevice.current.name)
            episodes = try await client.listEpisodes()
        } catch {
            errorMessage = error.localizedDescription
        }
        isLoading = false
    }

    func selectEpisode(_ summary: EpisodeSummary) async {
        if selectedEpisodeID != summary.episodeID {
            editingTurn = nil
            editDraft = ""
            editedTurnBodies = [:]
            editedTurnIndices = []
        }
        selectedEpisodeID = summary.episodeID
        await loadEpisode(summary.episodeID)
    }

    func beginEditing(_ turn: Turn) async {
        guard let episodeID = selectedEpisodeID else { return }
        isTurnEditInFlight = true
        errorMessage = nil
        do {
            let loaded = try await client.getTurnText(episodeID: episodeID, index: turn.index)
            editingTurn = loaded
            editDraft = loaded.body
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
            player.configure(turns: page.turns, episodeID: episodeID) { [client] episodeID, index in
                await client.audioURL(episodeID: episodeID, turnIndex: index)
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
