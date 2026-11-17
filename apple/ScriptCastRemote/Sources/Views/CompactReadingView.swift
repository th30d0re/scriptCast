import SwiftUI

struct CompactReadingView: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    var isViewer = false
    @State private var tentPeaks: [Float]?
    @State private var markerY: CGFloat?

    /// Always the player's current turn — never a stale list selection.
    private var currentTurn: Turn? {
        guard let id = player.currentTurnID else { return nil }
        return model.turns.first { $0.id == id }
    }

    var body: some View {
        GeometryReader { geometry in
            if isViewer {
                tentViewer(width: geometry.size.width)
            } else {
                plainReader(width: geometry.size.width)
            }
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

    /// Tent cover: Duplex-style blurred FFT + glass transcript panel.
    @ViewBuilder
    private func tentViewer(width: CGFloat) -> some View {
        ZStack {
            if let turn = currentTurn {
                TentSpeechGlow(
                    turnID: turn.id,
                    playbackTime: player.currentTime,
                    duration: player.duration,
                    isPlaying: player.isPlaying,
                    audioURL: audioURL(for: turn)
                )
            } else {
                TentSpeechGlow(turnID: "", playbackTime: 0, duration: 0, isPlaying: false, audioURL: nil)
            }

            ScrollView {
                VStack(alignment: .leading, spacing: Design.Spacing.large) {
                    if let turn = currentTurn {
                        tentGlassPanel(turn: turn, width: width)
                    } else {
                        ContentUnavailableView(
                            "Choose a turn",
                            systemImage: "text.bubble",
                            description: Text("Choose an episode and turn to start reading.")
                        )
                        .foregroundStyle(Design.ink)
                    }
                }
                .padding(Design.Spacing.extraLarge)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .followsPlayhead(markerY: $markerY, isActive: player.isPlaying)
        }
        // The tent viewer is always dark (navy glow), so its text and glass use the
        // dark palette even when the app is in light mode. Scoped, not window-wide.
        .environment(\.colorScheme, .dark)
    }

    private func tentGlassPanel(turn: Turn, width: CGFloat) -> some View {
        VStack(alignment: .leading, spacing: Design.Spacing.large) {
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
                    fixedSize: readingPointSize(width: width)
                ),
                lineSpacing: DeviceKind.isDuo ? 6 : Design.Spacing.small,
                audioStale: model.isAudioStale(for: turn),
                dimPastWords: true
            )
            .playheadMarker(progress: player.progress, markerY: $markerY)
            // Real waveform scrubber in place of the progress bar. Play/pause lives in
            // the system bar, so there is no Play button here.
            WaveformScrubber(
                peaks: tentPeaks,
                progress: player.progress,
                duration: player.duration,
                canSeek: player.canSeek,
                onSeek: { player.seek(to: $0) }
            )
            .frame(height: 40)
            .frame(maxWidth: .infinity)
        }
        // No panel background: the text sits directly on the speech glow.
        .frame(maxWidth: .infinity, alignment: .leading)
        .task(id: turn.id) {
            tentPeaks = TurnWaveform.peaks(turnID: turn.id, url: audioURL(for: turn))
            await TurnWaveform.load(turnID: turn.id, url: audioURL(for: turn))
            tentPeaks = TurnWaveform.peaks(turnID: turn.id, url: audioURL(for: turn))
        }
    }

    private func plainReader(width: CGFloat) -> some View {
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
                            fixedSize: readingPointSize(width: width)
                        ),
                        lineSpacing: DeviceKind.isDuo ? 6 : Design.Spacing.small,
                        audioStale: model.isAudioStale(for: turn)
                    )
                    .playheadMarker(progress: player.progress, markerY: $markerY)
                } else {
                    ContentUnavailableView(
                        "Choose a turn",
                        systemImage: "text.bubble",
                        description: Text("Choose an episode and turn to start reading.")
                    )
                }
            }
            .padding(Design.Spacing.extraLarge)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .followsPlayhead(markerY: $markerY, isActive: player.isPlaying)
        .background(Design.canvas)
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

    private func audioURL(for turn: Turn) -> URL? {
        guard let episodeID = model.selectedEpisodeID ?? model.episode?.episodeID else { return nil }
        return model.client.audioURL(episodeID: episodeID, turnIndex: turn.index)
    }
}
