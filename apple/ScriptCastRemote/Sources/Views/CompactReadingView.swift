import SwiftUI

struct CompactReadingView: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    var isViewer = false

    /// Always the player's current turn — never a stale list selection.
    private var currentTurn: Turn? {
        guard let id = player.currentTurnID else { return nil }
        return model.turns.first { $0.id == id }
    }

    var body: some View {
        GeometryReader { geometry in
            ScrollView {
                VStack(alignment: .leading, spacing: Design.Spacing.large) {
                    if let turn = currentTurn {
                        HStack(spacing: Design.Spacing.small) {
                            SpeakerChip(speaker: turn.speaker)
                            Text("Turn \(String(format: "%03d", turn.index)) of \(model.turns.count)")
                                .font(.scriptCast(.caption))
                                .foregroundStyle(Design.secondary)
                        }
                        if model.isAudioStale(for: turn) {
                            AudioStaleWarning {
                                Task { await model.planStaleTurnRerender(turn) }
                            }
                        }
                        let next = nextTurn(after: turn)
                        ReadingView(
                            text: readingPlaceholder(for: turn),
                            progress: player.progress,
                            nextSpeaker: next?.speaker,
                            nextText: next.map { model.displayText(for: $0) } ?? "",
                            readingFont: .custom(
                                "OpenDyslexicThree-Regular",
                                fixedSize: readingPointSize(width: geometry.size.width)
                            ),
                            lineSpacing: DeviceKind.isDuo ? 6 : Design.Spacing.small,
                            audioStale: model.isAudioStale(for: turn)
                        )
                        if isViewer {
                            ProgressView(value: player.progress)
                                .accessibilityLabel("Turn playback progress")
                            Button(player.isPlaying ? "Pause" : "Play", systemImage: player.isPlaying ? "pause.fill" : "play.fill") { player.toggle() }
                                .buttonStyle(.bordered)
                        }
                    } else {
                        ContentUnavailableView("Choose a turn", systemImage: "text.bubble",
                                               description: Text("Choose an episode and turn to start reading."))
                    }
                }
                .padding(Design.Spacing.extraLarge)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .background(Design.canvas)
        }
        .id(player.currentTurnID)
        .task(id: player.currentTurnID) {
            guard let turn = currentTurn else { return }
            await model.loadTurnTextIfNeeded(for: turn)
            if !Task.isCancelled, let next = nextTurn(after: turn) {
                await model.loadTurnTextIfNeeded(for: next)
            }
        }
    }

    /// Duo detail-pane sizes: 22 pt below 500 pt width, otherwise 26.
    private func readingPointSize(width: CGFloat) -> CGFloat {
        if isViewer || DeviceKind.isDuo {
            return width < 500 ? 22 : 26
        }
        return 34
    }

    private func nextTurn(after turn: Turn) -> Turn? {
        guard let index = model.turns.firstIndex(where: { $0.id == turn.id }),
              index + 1 < model.turns.count else { return nil }
        return model.turns[index + 1]
    }

    private func readingPlaceholder(for turn: Turn) -> String {
        let text = model.displayText(for: turn)
        if !text.isEmpty { return text }
        if model.isTurnTextBusy(turn.index) {
            return "Mac is rendering. Text will load when it's done."
        }
        return "Loading turn text…"
    }
}
