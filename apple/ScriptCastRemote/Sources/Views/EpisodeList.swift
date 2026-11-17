import SwiftUI

struct EpisodeList: View {
    @Environment(\.usesSystemTabs) private var usesSystemTabs
    @Environment(\.scrollBottomClearance) private var scrollBottomClearance
    @Environment(\.postureContext) private var postureContext
    @EnvironmentObject private var model: AppModel
    let endpoint: String
    var pushesTurns = false
    var showsToolbar = true
    /// Regular iPhone: no RECENT header, canvas fills the whole screen.
    var compactPhone = false
    @State private var searchText = ""

    private var isDuoFolded: Bool {
        DeviceKind.isDuo && postureContext.posture == .folded
    }

    /// Inline Tailscale setup note when disconnected or missing a real endpoint.
    private var showsTailscaleSetupNote: Bool {
        let trimmed = endpoint.trimmingCharacters(in: .whitespacesAndNewlines)
        let hasEndpoint = !trimmed.isEmpty && trimmed != RemoteClient.defaultEndpoint
        if case .connected = model.connectionState, hasEndpoint { return false }
        return true
    }

    private var filteredEpisodes: [EpisodeSummary] {
        if searchText.isEmpty { return model.episodes }
        return model.episodes.filter { $0.title.localizedCaseInsensitiveContains(searchText) }
    }

    var body: some View {
        List(selection: $model.selectedEpisodeID) {
            Section {
                if filteredEpisodes.isEmpty {
                    ContentUnavailableView(
                        searchText.isEmpty ? "No episodes" : "No matching episodes",
                        systemImage: "waveform",
                        description: Text(searchText.isEmpty ? "Connect to your Mac to browse rendered episodes." : "Try another search.")
                    )
                    .listRowBackground(Design.canvas.opacity(0))
                    .listRowSeparator(.hidden)
                }
                ForEach(filteredEpisodes) { episode in
                    EpisodeCard(
                        episode: episode,
                        isSelected: model.selectedEpisodeID == episode.episodeID
                    ) {
                        model.showsSelectedTurn = false
                        Task {
                            await model.selectEpisode(episode)
                            if pushesTurns { model.showsTurns = true }
                        }
                    }
                    .listRowInsets(EdgeInsets(
                        top: 4,
                        leading: isDuoFolded ? Design.Spacing.duoFoldedInset : 16,
                        bottom: 4,
                        trailing: isDuoFolded ? Design.Spacing.duoFoldedTrailingInset : 16
                    ))
                    .listRowBackground(Design.canvas.opacity(0))
                    .listRowSeparator(.hidden)
                    .tag(episode.episodeID)
                }
            } header: {
                if !compactPhone {
                    Text("RECENT")
                }
            }

            if showsTailscaleSetupNote {
                Section {
                    VStack(alignment: .leading, spacing: Design.Spacing.medium) {
                        Text("Set up Tailscale on this device and your Mac to connect")
                            .font(.scriptCast(.callout))
                            .foregroundStyle(Design.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                        Button("Settings") { model.showsSettings = true }
                            .buttonStyle(.borderedProminent)
                    }
                    .padding(Design.Spacing.regular)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(Design.surface, in: RoundedRectangle(cornerRadius: Design.Radius.card))
                    .listRowInsets(EdgeInsets(
                        top: 4,
                        leading: isDuoFolded ? Design.Spacing.duoFoldedInset : 16,
                        bottom: 8,
                        trailing: isDuoFolded ? Design.Spacing.duoFoldedTrailingInset : 16
                    ))
                    .listRowBackground(Design.canvas.opacity(0))
                    .listRowSeparator(.hidden)
                }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background {
            if isDuoFolded || compactPhone {
                Design.canvas.ignoresSafeArea()
            } else {
                Design.canvas.ignoresSafeArea(edges: .bottom)
            }
        }
        .contentMargins(.bottom, scrollBottomClearance, for: .scrollContent)
        .safeAreaInset(edge: .top, spacing: 0) {
            floatingSearch
                .padding(.leading, isDuoFolded ? Design.Spacing.duoFoldedInset : Design.Spacing.regular)
                .padding(.trailing, isDuoFolded ? Design.Spacing.duoFoldedTrailingInset : Design.Spacing.regular)
                .padding(.vertical, Design.Spacing.small)
        }
        .refreshable {
            await model.connect(endpoint: endpoint)
        }
        .navigationTitle("Episodes")
        .toolbar {
            if showsToolbar && usesSystemTabs {
                EpisodeActionsToolbar(
                    includesSettings: DeviceKind.isDuo,
                    includesStatusDot: DeviceKind.isDuo,
                    endpoint: endpoint
                )
                DuoPlaybackToolbar()
            } else if showsToolbar && pushesTurns {
                ToolbarItemGroup(placement: .primaryAction) {
                    if DeviceKind.isDuo {
                        ConnectionStatusDotButton(state: model.connectionState, endpoint: endpoint)
                    }
                    Button {
                        model.showsPairing = true
                    } label: {
                        Label("Pair device", systemImage: "qrcode")
                    }
                    Button {
                        model.showsSettings = true
                    } label: {
                        Label("Settings", systemImage: "gear")
                    }
                }
                DuoPlaybackToolbar()
            }
        }
        .task {
            if case .disconnected = model.connectionState {
                await model.connect(endpoint: endpoint)
            }
        }
    }

    @ViewBuilder
    private var floatingSearch: some View {
        if #available(iOS 26.0, *) {
            GlassEffectContainer(spacing: Design.Spacing.medium) {
                searchField.glassEffect(.regular, in: RoundedRectangle(cornerRadius: Design.Radius.card))
            }
        } else {
            searchField.background(Design.glass, in: RoundedRectangle(cornerRadius: Design.Radius.card))
        }
    }

    private var searchField: some View {
        HStack(spacing: Design.Spacing.small) {
            Image(systemName: "magnifyingglass")
                .foregroundStyle(Design.secondary)
            TextField("Find an episode", text: $searchText)
                .font(.scriptCast(.callout))
                .accessibilityLabel("Find an episode")
            if !searchText.isEmpty {
                Button("Clear episode search", systemImage: "xmark.circle.fill") { searchText = "" }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.plain)
            }
        }
        .padding(Design.Spacing.medium)
        .frame(maxWidth: .infinity)
    }
}

private struct EpisodeCard: View {
    let episode: EpisodeSummary
    let isSelected: Bool
    let action: () -> Void

    private var editedLabel: String? {
        let parser = ISO8601DateFormatter()
        parser.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let fractionalDate = parser.date(from: episode.renderedAt)
        parser.formatOptions = [.withInternetDateTime]
        guard let date = fractionalDate ?? parser.date(from: episode.renderedAt) else { return nil }
        let now = Date()
        if abs(date.timeIntervalSince(now)) < 7 * 24 * 60 * 60 {
            let formatter = RelativeDateTimeFormatter()
            formatter.dateTimeStyle = .named
            formatter.unitsStyle = .short
            return formatter.localizedString(for: date, relativeTo: now)
        }
        let formatter = DateFormatter()
        formatter.dateFormat = "d MMM"
        return formatter.string(from: date)
    }

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 8) {
                Text(episode.title)
                    .font(.scriptCast(.headline, weight: .semibold))
                    .foregroundStyle(Design.ink)

                HStack(spacing: 6) {
                    Text("\(episode.turnCount) turns")
                    Text("·")
                    Text(episode.totalMS.durationLabel)
                }
                .font(.scriptCast(.caption))
                .foregroundStyle(Design.secondary)
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)

                if let editedLabel {
                    Text("Edited \(editedLabel)")
                    .font(.scriptCast(.caption2))
                    .foregroundStyle(Design.secondary)
                    .lineLimit(1)
                }

                if episode.audioStaleTurns > 0 {
                    Text("\(episode.audioStaleTurns) turns out of date")
                        .font(.scriptCast(.caption2, weight: .semibold))
                        .foregroundStyle(Design.accent)
                        .lineLimit(1)
                }
            }
            .padding(Design.Spacing.regular)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: Design.Radius.card)
                    .fill(isSelected ? Design.tint : Design.surface)
            )
            .overlay(
                RoundedRectangle(cornerRadius: Design.Radius.card)
                    .stroke(isSelected ? Design.accent : Design.line, lineWidth: isSelected ? 1.5 : 0.5)
            )
        }
        .buttonStyle(.plain)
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
            .font(.scriptCast(.caption2))
            .foregroundStyle(color)
            .accessibilityLabel("\(count) \(label)")
    }
}
