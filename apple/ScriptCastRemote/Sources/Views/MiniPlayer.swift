import SwiftUI

struct MiniPlayer: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    @State private var showsExpandedPlayer = false
    @Namespace private var playerTransition

    private var onDuo: Bool { DeviceKind.isDuo }

    var body: some View {
        if let turn = model.turns.first(where: { $0.id == player.currentTurnID }) {
            playerSurface(turn: turn)
                .matchedTransitionSource(id: "miniPlayer", in: playerTransition)
                .simultaneousGesture(
                    DragGesture(minimumDistance: 30)
                        .onEnded { value in
                            if value.translation.height < -50,
                               abs(value.translation.height) > abs(value.translation.width) {
                                showsExpandedPlayer = true
                            }
                        }
                )
                .fullScreenCover(isPresented: $showsExpandedPlayer) {
                    PostureLayout { context in
                        if context.hingeFrame != nil {
                            NavigationStack {
                                PostureLayout { local in
                                    PosturePanes(context: local) {
                                        CompactReadingView()
                                    } second: {
                                        LaptopDeck()
                                    }
                                }
                                .toolbar {
                                    ToolbarItem(placement: .cancellationAction) {
                                        Button("Collapse player", systemImage: "chevron.down") { showsExpandedPlayer = false }
                                    }
                                }
                            }
                            .simultaneousGesture(DragGesture(minimumDistance: 40).onEnded { value in
                                if value.translation.height > 100,
                                   abs(value.translation.height) > abs(value.translation.width) {
                                    showsExpandedPlayer = false
                                }
                            })
                            .accessibilityAction(.escape) { showsExpandedPlayer = false }
                        } else {
                            ExpandedPlayer()
                        }
                    }
                        .environmentObject(model)
                        .environmentObject(player)
                        .navigationTransition(.zoom(sourceID: "miniPlayer", in: playerTransition))
                }
                .padding(.horizontal, onDuo ? 0 : Design.Spacing.regular)
                .padding(.bottom, Design.Spacing.small)
                .onKeyPress(.space) { player.toggle(); return .handled }
                .onKeyPress(.upArrow) { player.previous(); return .handled }
                .onKeyPress(.downArrow) { player.next(); return .handled }
        }
    }

    @ViewBuilder
    private func playerSurface(turn: Turn) -> some View {
        if #available(iOS 26.0, *), !reduceTransparency {
            GlassEffectContainer(spacing: Design.Spacing.regular) {
                content(turn: turn)
                    .glassEffect(.regular.tint(Design.glass.opacity(0.35)), in: RoundedRectangle(cornerRadius: Design.Radius.card))
            }
        } else {
            content(turn: turn)
                .background(Design.glass, in: RoundedRectangle(cornerRadius: Design.Radius.card))
        }
    }

    private func content(turn: Turn) -> some View {
        VStack(spacing: 4) {
            Button {
                showsExpandedPlayer = true
            } label: {
                Capsule()
                    .fill(Design.secondary.opacity(0.5))
                    .frame(width: 36, height: 4)
                    .frame(maxWidth: .infinity, minHeight: 8)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Expand player")

            HStack(spacing: Design.Spacing.medium) {
                title(turn: turn)
                // On Duo, play/pause and skip+15 live in the system vertical bar.
                if !onDuo {
                    transport(includesSkipBack: horizontalSizeClass == .regular)
                }
            }

            WaveformBars(
                progress: player.progress,
                playbackTime: player.currentTime,
                isPlaying: player.isPlaying,
                turnID: turn.id,
                audioURL: audioURL(for: turn)
            )
            .frame(height: 18)
        }
        .padding(.horizontal, Design.Spacing.large)
        .padding(.vertical, 6)
        .frame(minHeight: onDuo ? 72 : (horizontalSizeClass == .regular ? 100 : 96))
        .foregroundStyle(Design.ink)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Mini player")
        .accessibilityAction(named: "Expand player") { showsExpandedPlayer = true }
        .accessibilityAction(named: "Skip back 15 seconds") { player.skip(seconds: -15) }
        .accessibilityAction(named: "Skip forward 15 seconds") { player.skip(seconds: 15) }
    }

    private func audioURL(for turn: Turn) -> URL? {
        guard let episodeID = model.selectedEpisodeID ?? model.episode?.episodeID else { return nil }
        return model.client.audioURL(episodeID: episodeID, turnIndex: turn.index)
    }

    private func miniPlayerCaption(for turn: Turn) -> String {
        let text = model.displayText(for: turn)
        if !text.isEmpty { return text }
        if model.isTurnTextBusy(turn.index) {
            return "Mac is rendering. Text will load when it's done."
        }
        return "Turn audio"
    }

    private func title(turn: Turn) -> some View {
        Button {
            showsExpandedPlayer = true
        } label: {
            VStack(alignment: .leading, spacing: Design.Spacing.small) {
                HStack(spacing: 4) {
                    Text(turn.speaker)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Text("· Turn \(String(format: "%03d", turn.index))")
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                        .layoutPriority(1)
                }
                    .font(.scriptCast(.caption, weight: .semibold))
                    .foregroundStyle(Design.accent)
                Text(miniPlayerCaption(for: turn))
                    .font(.scriptCast(.callout))
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Expand player. \(turn.speaker), turn \(turn.index). \(model.displayText(for: turn))")
    }

    @ViewBuilder
    private func transport(includesSkipBack: Bool) -> some View {
        controls(includesSkipBack: includesSkipBack)
    }

    private func controls(includesSkipBack: Bool) -> some View {
        HStack(spacing: Design.Spacing.small) {
            if includesSkipBack {
                Button("Skip back 15 seconds", systemImage: "15.arrow.trianglehead.counterclockwise") {
                    player.skip(seconds: -15)
                }
                .frame(minWidth: 44, minHeight: 44)
                .buttonStyle(.plain)
            }
            Button(player.isPlaying ? "Pause" : "Play", systemImage: player.isPlaying ? "pause.fill" : "play.fill") {
                player.toggle()
            }
            .frame(width: 44, height: 44)
            .foregroundStyle(.white)
            .background(Design.accent, in: Circle())
            .buttonStyle(.plain)
            .keyboardShortcut(.space, modifiers: [])
            Button("Skip forward 15 seconds", systemImage: "15.arrow.trianglehead.clockwise") {
                player.skip(seconds: 15)
            }
            .frame(minWidth: 44, minHeight: 44)
            .buttonStyle(.plain)
        }
        .labelStyle(.iconOnly)
        .tint(Design.accent)
        .fixedSize()
    }
}
