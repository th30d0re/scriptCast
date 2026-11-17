import SwiftUI

struct MiniPlayer: View {
    enum Style {
        /// Phone / non-Duo inset player (may sit in a safeAreaInset).
        case standard
        /// iPad floating Liquid Glass (8 pt edge gap, concentric bottom).
        case iPadFloating
        /// Duo flat landscape / book: floating with 8 pt gap, full concentric corners.
        case duoFloating
        /// Duo folded portrait: flush to bottom edge, full width, top corners ~32.
        case duoFlush
    }

    /// Player body (~100–112) + 8 pt edge gap so the last scroll row clears the glass.
    static let iPadFloatingScrollClearance: CGFloat = 120

    /// Even gap from screen / pane edges for floating players (iPad + Duo landscape/book).
    static let iPadFloatingEdgeInset: CGFloat = 8

    /// Fallback when ConcentricRectangle is unavailable: typical display corner radius.
    static let iPadDisplayCornerRadiusFallback: CGFloat = 55

    /// Duo folded flush: top corner radius.
    static let duoFlushTopCornerRadius: CGFloat = 32

    /// Duo scroll clearance when the bottom player is visible.
    static let duoBottomClearance: CGFloat = iPadFloatingScrollClearance

    /// Folded flush: visible height above the home indicator (grabber + taller waveform + speaker + text).
    static let duoFlushScrollClearance: CGFloat = 100
    /// Folded flush waveform height (grabber sits ~6 pt above it).
    static let duoFlushWaveformHeight: CGFloat = 38

    var style: Style = .standard

    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    @Environment(\.dynamicTypeSize) private var dynamicTypeSize
    @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    @State private var showsExpandedPlayer = false
    @State private var flushPeaks: [Float]?
    @Namespace private var playerTransition

    private var onDuo: Bool { DeviceKind.isDuo }
    private var isFloating: Bool {
        style == .iPadFloating || style == .duoFloating
    }
    private var isDuoFlush: Bool { style == .duoFlush }

    var body: some View {
        // Stable branch: never key layout on showsExpandedPlayer (avoids mid-dismiss pop).
        if let turn = model.turns.first(where: { $0.id == player.currentTurnID }) {
            // Glass chrome is the zoom source — whole shape including bottom safe-area flush.
            playerSurface(turn: turn)
                .padding(
                    .leading,
                    isFloating ? 0 : (isDuoFlush ? Design.Spacing.duoFoldedInset : Design.Spacing.regular)
                )
                .padding(
                    .trailing,
                    isFloating ? 0 : (isDuoFlush ? Design.Spacing.duoFoldedTrailingInset : Design.Spacing.regular)
                )
                .padding(.bottom, isFloating || isDuoFlush ? 0 : Design.Spacing.small)
                // API only accepts RoundedRectangle for matchedTransitionSource clip shapes.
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
                    // Direct ExpandedPlayer (every pose) — no PostureLayout wrapper that
                    // re-renders mid-zoom; system interactive zoom handles swipe-down dismiss.
                    ExpandedPlayer()
                        .environmentObject(model)
                        .environmentObject(player)
                        // Standard slide-up cover. The zoom transition never lined up with
                        // a source in the bottom inset (hard-cut open, off-target close).
                }
                .onKeyPress(.space) { player.toggle(); return .handled }
                .onKeyPress(.upArrow) { player.previous(); return .handled }
                .onKeyPress(.downArrow) { player.next(); return .handled }
        }
    }

    /// Corner radius for the zoom-source clip (RoundedRectangle only — API constraint).
    private var transitionCornerRadius: CGFloat {
        switch style {
        case .duoFlush:
            Self.duoFlushTopCornerRadius
        case .duoFloating:
            max(0, Self.iPadDisplayCornerRadiusFallback - Self.iPadFloatingEdgeInset)
        case .iPadFloating:
            28
        case .standard:
            Design.Radius.card
        }
    }

    @ViewBuilder
    private func playerSurface(turn: Turn) -> some View {
        switch style {
        case .iPadFloating, .duoFloating:
            floatingGlassSurface(turn: turn, duoConcentric: style == .duoFloating)
        case .duoFlush:
            duoFlushSurface(turn: turn)
        case .standard:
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
    }

    /// Floating player: iPad keeps fixed top 28 + concentric bottom; Duo uses full concentric.
    @ViewBuilder
    private func floatingGlassSurface(turn: Turn, duoConcentric: Bool) -> some View {
        if #available(iOS 26.0, *) {
            let shape: ConcentricRectangle = duoConcentric
                ? ConcentricRectangle()
                : ConcentricRectangle(
                    uniformTopCorners: .fixed(28),
                    uniformBottomCorners: .concentric
                )
            if !reduceTransparency {
                content(turn: turn)
                    .glassEffect(.regular, in: shape)
            } else {
                content(turn: turn)
                    .background(.ultraThinMaterial, in: shape)
            }
        } else {
            let radius = max(0, Self.iPadDisplayCornerRadiusFallback - Self.iPadFloatingEdgeInset)
            content(turn: turn)
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: radius, style: .continuous))
        }
    }

    /// Duo folded: grabber → waveform (above home indicator) → speaker/text (may run into safe area).
    /// Glass only (no solid fill behind the glass effect); flush to the bottom edge.
    @ViewBuilder
    private func duoFlushSurface(turn: Turn) -> some View {
        let shape = UnevenRoundedRectangle(
            topLeadingRadius: Self.duoFlushTopCornerRadius,
            bottomLeadingRadius: 0,
            bottomTrailingRadius: 0,
            topTrailingRadius: Self.duoFlushTopCornerRadius,
            style: .continuous
        )
        let pane = duoFlushContent(turn: turn)
            // Layout extends under the home indicator so text can fill it; waveform stays on top.
            .ignoresSafeArea(edges: .bottom)
        if #available(iOS 26.0, *), !reduceTransparency {
            // Glass pane only — no opaque fill underneath (that looked like a second rectangle).
            pane.background {
                // Color.clear, not the bare shape: a bare Shape view is filled with the
                // foreground style (dark ink), which showed as a solid navy box.
                Color.clear
                    .glassEffect(.regular.tint(Design.glass.opacity(0.35)), in: shape)
                    .ignoresSafeArea(edges: .bottom)
            }
        } else {
            pane.background {
                shape
                    .fill(.ultraThinMaterial)
                    .ignoresSafeArea(edges: .bottom)
            }
        }
    }

    /// Folded layout: grabber at top (~6 pt), taller waveform under it, then speaker · turn + text.
    private func duoFlushContent(turn: Turn) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Button {
                showsExpandedPlayer = true
            } label: {
                Capsule()
                    .fill(Design.secondary.opacity(0.5))
                    .frame(width: 36, height: 4)
                    .frame(maxWidth: .infinity)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Expand player")

            WaveformScrubber(
                peaks: flushPeaks,
                progress: player.progress,
                duration: player.duration,
                canSeek: player.canSeek,
                onSeek: { player.seek(to: $0) }
            )
            .frame(height: Self.duoFlushWaveformHeight)
            .frame(maxWidth: .infinity)

            // Non-interactive metadata may run into the bottom safe area.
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
                        .lineLimit(2)
                        .truncationMode(.tail)
                        .foregroundStyle(Design.ink)
                        .multilineTextAlignment(.leading)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Expand player. \(turn.speaker), turn \(turn.index). \(model.displayText(for: turn))")
        }
        .padding(.horizontal, Design.Spacing.large)
        .padding(.top, 6)
        .padding(.bottom, 4)
        .foregroundStyle(Design.ink)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Mini player")
        .accessibilityAction(named: "Expand player") { showsExpandedPlayer = true }
        .task(id: turn.id) {
            let url = audioURL(for: turn)
            flushPeaks = TurnWaveform.peaks(turnID: turn.id, url: url)
            await TurnWaveform.load(turnID: turn.id, url: url)
            flushPeaks = TurnWaveform.peaks(turnID: turn.id, url: url)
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
        .padding(.top, 6)
        .padding(.bottom, 6)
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


/// Zoom source for the mini player. The folded flush player is not clipped, because its
/// glass and text intentionally run past its own frame into the bottom safe area.
private struct MiniPlayerTransitionSource: ViewModifier {
    var namespace: Namespace.ID
    var clips: Bool
    var cornerRadius: CGFloat

    func body(content: Content) -> some View {
        if clips {
            content.matchedTransitionSource(id: "miniPlayer", in: namespace) { source in
                source.clipShape(RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
            }
        } else {
            content.matchedTransitionSource(id: "miniPlayer", in: namespace)
        }
    }
}
