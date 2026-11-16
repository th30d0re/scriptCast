import Foundation
import UIKit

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

    let client = RemoteClient()
    let player = TurnPlayer()
    private var stateTask: Task<Void, Never>?

    init() {
        stateTask = Task { [weak self, states = client.states] in
            for await state in states {
                guard let self else { return }
                self.connectionState = state
            }
        }
    }

    deinit { stateTask?.cancel() }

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
        selectedEpisodeID = summary.episodeID
        isLoading = true
        errorMessage = nil
        do {
            async let episodeRequest = client.openEpisode(summary.episodeID)
            async let turnsRequest = client.turns(episodeID: summary.episodeID)
            let (loadedEpisode, page) = try await (episodeRequest, turnsRequest)
            episode = loadedEpisode
            turns = page.turns
            player.configure(turns: page.turns, episodeID: summary.episodeID) { [client] episodeID, index in
                await client.audioURL(episodeID: episodeID, turnIndex: index)
            }
        } catch {
            errorMessage = error.localizedDescription
        }
        isLoading = false
    }
}
