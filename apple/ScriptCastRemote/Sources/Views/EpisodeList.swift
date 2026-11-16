import SwiftUI

struct EpisodeList: View {
    @EnvironmentObject private var model: AppModel
    let endpoint: String
    var pushesTurns = false

    var body: some View {
        List(selection: $model.selectedEpisodeID) {
            ForEach(model.episodes) { episode in
                Button {
                    model.showsSelectedTurn = false
                    Task {
                        await model.selectEpisode(episode)
                        if pushesTurns { model.showsTurns = true }
                    }
                } label: {
                    EpisodeRow(episode: episode)
                }
                .buttonStyle(.plain)
                .tag(episode.episodeID)
            }
        }
        .overlay {
            if model.episodes.isEmpty && !model.isLoading {
                ContentUnavailableView(
                    "No episodes",
                    systemImage: "waveform",
                    description: Text("Connect to a scriptCast Remote server to browse rendered episodes.")
                )
            }
        }
        .navigationTitle("Episodes")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button {
                    Task { await model.connect(endpoint: endpoint) }
                } label: {
                    Label("Refresh episodes", systemImage: "arrow.clockwise")
                }
                .disabled(model.isLoading)
            }
        }
        .task {
            if case .disconnected = model.connectionState {
                await model.connect(endpoint: endpoint)
            }
        }
    }
}

private struct EpisodeRow: View {
    let episode: EpisodeSummary

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            Text(episode.title)
                .font(.scriptCast(.headline, weight: .semibold))
            HStack(spacing: 12) {
                Label("\(episode.turnCount) turns", systemImage: "text.bubble")
                Label(episode.totalMS.durationLabel, systemImage: "clock")
            }
            .font(.scriptCast(.caption))
            .foregroundStyle(.secondary)
            HStack(spacing: 8) {
                CountLabel(count: episode.verification.passed, icon: "checkmark.circle.fill", color: .green, label: "passed")
                CountLabel(count: episode.verification.failed, icon: "xmark.circle.fill", color: .red, label: "failed")
                CountLabel(count: episode.verification.notVerified, icon: "questionmark.circle.fill", color: .secondary, label: "not verified")
                CountLabel(count: episode.verification.missingAudio, icon: "speaker.slash.circle.fill", color: .orange, label: "missing audio")
            }
        }
        .padding(.vertical, 5)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(episode.title), \(episode.turnCount) turns, duration \(episode.totalMS.durationLabel)")
    }
}

private struct CountLabel: View {
    let count: Int
    let icon: String
    let color: Color
    let label: String

    var body: some View {
        Label("\(count)", systemImage: icon)
            .foregroundStyle(color)
            .accessibilityLabel("\(count) \(label)")
    }
}
