import SwiftUI

/// Centre band for Duo laptop / flat-portrait layout: real-waveform scrubber + glass transport.
/// Plain turn list lives below this band (owned by the parent layout).
struct LaptopDeck: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    @State private var scrubTime = 0.0
    @State private var isScrubbing = false
    @State private var peaks: [Float]?

    private var currentIndex: Int? {
        model.turns.firstIndex { $0.id == player.currentTurnID }
    }

    private var displayedProgress: Double {
        isScrubbing && player.duration > 0 ? scrubTime / player.duration : player.progress
    }

    var body: some View {
        VStack(spacing: Design.Spacing.medium) {
            WaveformScrubber(
                peaks: peaks,
                progress: displayedProgress,
                duration: player.duration,
                canSeek: player.canSeek,
                onSeek: { seconds in
                    scrubTime = seconds
                    isScrubbing = true
                    player.seek(to: seconds)
                    isScrubbing = false
                }
            )
            .frame(height: 44)
            .disabled(!player.canSeek)

            glassTransport
        }
        .padding(.horizontal, Design.Spacing.regular)
        .padding(.vertical, Design.Spacing.medium)
        .frame(maxWidth: .infinity)
        .background(Design.surface)
        .task(id: player.currentTurnID) {
            guard let turn = model.turns.first(where: { $0.id == player.currentTurnID }) else {
                peaks = nil
                return
            }
            let url = audioURL(for: turn)
            peaks = TurnWaveform.peaks(turnID: turn.id, url: url)
            await TurnWaveform.load(turnID: turn.id, url: url)
            peaks = TurnWaveform.peaks(turnID: turn.id, url: url)
        }
    }

    @ViewBuilder
    private var glassTransport: some View {
        let buttons = transportButtons
        if #available(iOS 26.0, *) {
            buttons.buttonStyle(.glass)
        } else {
            buttons.buttonStyle(.bordered)
        }
    }

    private var transportButtons: some View {
        HStack(spacing: Design.Spacing.large) {
            Button("Previous turn", systemImage: "backward.end.fill") { player.previous() }
                .disabled(currentIndex == nil || currentIndex == 0)
            Button("Skip back 15 seconds", systemImage: "15.arrow.trianglehead.counterclockwise") {
                player.skip(seconds: -15)
            }
            .disabled(player.currentTurnID == nil)
            Button(player.isPlaying ? "Pause" : "Play", systemImage: player.isPlaying ? "pause.fill" : "play.fill") {
                player.toggle()
            }
            .disabled(player.currentTurnID == nil)
            Button("Skip forward 15 seconds", systemImage: "15.arrow.trianglehead.clockwise") {
                player.skip(seconds: 15)
            }
            .disabled(player.currentTurnID == nil)
            Button("Next turn", systemImage: "forward.end.fill") { player.next() }
                .disabled(currentIndex == nil || currentIndex == model.turns.count - 1)
        }
        .controlSize(.large)
        .labelStyle(.iconOnly)
    }

    private func audioURL(for turn: Turn) -> URL? {
        guard let episodeID = model.selectedEpisodeID ?? model.episode?.episodeID else { return nil }
        return model.client.audioURL(episodeID: episodeID, turnIndex: turn.index)
    }
}
