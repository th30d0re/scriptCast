import SwiftUI

/// Regular (non-foldable) iPhone layout.
///
/// Episodes → turn screen in one navigation stack, so a left-to-right edge swipe goes back
/// to Episodes. On the turn screen a right-to-left swipe opens the full turn list (with
/// search and speaker filter). The top bar holds the Mac status pill (Mac name + pairing in
/// its popover), Jobs and Settings; there is no bottom tab bar.
struct CompactPhoneRoot: View {
    @EnvironmentObject private var model: AppModel
    let endpoint: String

    var body: some View {
        NavigationStack {
            EpisodeList(endpoint: endpoint, pushesTurns: true, showsToolbar: false, compactPhone: true)
                .toolbar { CompactPhoneTopBar(endpoint: endpoint) }
                .navigationDestination(isPresented: $model.showsTurns) {
                    CompactTurnScreen(endpoint: endpoint)
                }
        }
        .background(Design.canvas.ignoresSafeArea())
    }
}

/// Status pill, Jobs, Settings, on the trailing side of the navigation bar.
struct CompactPhoneTopBar: ToolbarContent {
    let endpoint: String

    var body: some ToolbarContent {
        ToolbarItemGroup(placement: .topBarTrailing) {
            MacStatusPill(endpoint: endpoint)
            CompactJobsButton()
            CompactSettingsButton()
        }
    }
}

private struct CompactJobsButton: View {
    @EnvironmentObject private var model: AppModel
    var body: some View {
        Button("Jobs", systemImage: "hammer") { model.showsJobs = true }
            .disabled(model.episode == nil)
    }
}

private struct CompactSettingsButton: View {
    @EnvironmentObject private var model: AppModel
    var body: some View {
        Button("Settings", systemImage: "gearshape") { model.showsSettings = true }
    }
}

/// "● Connected" pill. Tapping it shows the Mac's full name (scaled to fit, never cut off)
/// and the device-pairing QR button underneath.
private struct MacStatusPill: View {
    @EnvironmentObject private var model: AppModel
    let endpoint: String
    @State private var showsPopover = false

    var body: some View {
        Button {
            showsPopover = true
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "circle.fill")
                    .foregroundStyle(ConnectionStatusStyle.dotColor(for: model.connectionState))
                    .imageScale(.small)
                Text(ConnectionStatusStyle.shortLabel(for: model.connectionState))
                    .font(.scriptCast(.caption, weight: .medium))
                    .lineLimit(1)
            }
        }
        .accessibilityLabel(ConnectionStatusStyle.shortLabel(for: model.connectionState))
        .accessibilityHint("Shows the Mac name and device pairing")
        .popover(isPresented: $showsPopover) {
            VStack(alignment: .leading, spacing: Design.Spacing.medium) {
                Text(ConnectionStatusStyle.macName(from: endpoint))
                    .font(.scriptCast(.headline, weight: .semibold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.35)
                    .accessibilityLabel("Mac \(ConnectionStatusStyle.macName(from: endpoint))")
                Button {
                    showsPopover = false
                    model.showsPairing = true
                } label: {
                    Label("QR Code", systemImage: "qrcode")
                }
                .buttonStyle(.bordered)
            }
            .padding(Design.Spacing.regular)
            .frame(maxWidth: 320, alignment: .leading)
            .presentationCompactAdaptation(.popover)
        }
    }
}

/// Turn screen: reading text, the right-hand turn rail, and at the bottom a scrubbable
/// waveform above the glass transport.
struct CompactTurnScreen: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    let endpoint: String
    @State private var peaks: [Float]?
    @State private var showsTurnList = false
    @State private var markerY: CGFloat?
    @State private var showsEditor = false

    private static let railWidth: CGFloat = 52

    private var currentTurn: Turn? {
        guard let id = player.currentTurnID else { return nil }
        return model.turns.first { $0.id == id }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .top, spacing: 0) {
                reading
                TurnRail(onSelect: select)
                    .frame(width: Self.railWidth)
            }
            controls
        }
        .background(Design.canvas.ignoresSafeArea())
        .navigationTitle(model.episode?.title ?? "")
        .toolbarTitleDisplayMode(.inline)
        .toolbar {
            // Title is shown in the content; keep the bar for the back button and actions.
            ToolbarItem(placement: .principal) { EmptyView() }
            CompactPhoneTopBar(endpoint: endpoint)
        }
        // Right-to-left swipe: open the full turn list (pushes in from the right).
        .simultaneousGesture(
            DragGesture(minimumDistance: 30).onEnded { value in
                let dx = value.translation.width
                if dx < -80, abs(dx) > abs(value.translation.height) * 1.5 {
                    showsTurnList = true
                }
            }
        )
        .sheet(isPresented: $showsEditor, onDismiss: {
            if model.editingTurn != nil { model.cancelEditing() }
        }) {
            TurnEditorSheet()
        }
        .navigationDestination(isPresented: $showsTurnList) {
            TurnTable(pushesSelection: false)
                .navigationTitle("Turns")
                .navigationBarTitleDisplayMode(.inline)
        }
        .onChange(of: player.currentTurnID) { _, _ in
            // Picking a turn in the list returns to the reading screen.
            if showsTurnList { showsTurnList = false }
        }
        .task {
            if player.currentTurnID == nil, let first = model.turns.first {
                player.select(first, autoplay: false)
            }
        }
        .task(id: player.currentTurnID) {
            guard let turn = currentTurn else { return }
            await model.loadTurnTextIfNeeded(for: turn)
            if let next = nextTurn(after: turn) { await model.loadTurnTextIfNeeded(for: next) }
            let url = audioURL(for: turn)
            peaks = TurnWaveform.peaks(turnID: turn.id, url: url)
            await TurnWaveform.load(turnID: turn.id, url: url)
            peaks = TurnWaveform.peaks(turnID: turn.id, url: url)
        }
    }

    @ViewBuilder
    private var reading: some View {
        ScrollView {
            if let turn = currentTurn {
                VStack(alignment: .leading, spacing: Design.Spacing.medium) {
                    // Episode title here: the top bar is full (status, Jobs, Settings).
                    if let title = model.episode?.title {
                        Text(title)
                            .font(.scriptCast(.title2, weight: .bold))
                            .lineLimit(2)
                            .minimumScaleFactor(0.7)
                    }
                    HStack(spacing: Design.Spacing.small) {
                        SpeakerChip(speaker: turn.speaker)
                        // The rail already shows the turn number; show its length instead.
                        Text(turn.durationMS.durationLabel)
                            .font(.scriptCast(.caption))
                            .foregroundStyle(Design.secondary)
                        Spacer(minLength: 0)
                        Button("Edit") {
                            Task {
                                await model.beginEditing(turn)
                                if model.editingTurn?.index == turn.index { showsEditor = true }
                            }
                        }
                        .font(.scriptCast(.callout, weight: .semibold))
                        .buttonStyle(.bordered)
                        .buttonBorderShape(.capsule)
                        .disabled(model.isTurnEditInFlight)
                    }
                    if model.isAudioStale(for: turn) {
                        AudioStaleWarning {
                            Task { await model.planStaleTurnRerender(turn) }
                        }
                    }
                    let next = nextTurn(after: turn)
                    let text = model.displayText(for: turn)
                    ReadingView(
                        text: text.isEmpty ? "Loading turn text…" : text,
                        progress: player.progress,
                        nextSpeaker: next?.speaker,
                        nextText: next.map { model.displayText(for: $0) } ?? "",
                        readingFont: .custom("OpenDyslexicThree-Regular", fixedSize: 22),
                        lineSpacing: 6,
                        audioStale: model.isAudioStale(for: turn)
                    )
                    .playheadMarker(progress: player.progress, markerY: $markerY)
                }
                .padding(.leading, Design.Spacing.large)
                .padding(.trailing, Design.Spacing.small)
                .padding(.vertical, Design.Spacing.medium)
                .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                ContentUnavailableView("Choose a turn", systemImage: "text.bubble")
                    .padding(.top, 80)
            }
        }
        .scrollIndicators(.hidden)
        .followsPlayhead(markerY: $markerY, isActive: player.isPlaying)
    }

    /// Floating waveform (scrubbable) above the glass transport.
    private var controls: some View {
        VStack(spacing: Design.Spacing.medium) {
            WaveformScrubber(
                peaks: peaks,
                progress: player.progress,
                duration: player.duration,
                canSeek: player.canSeek,
                onSeek: { player.seek(to: $0) }
            )
            .frame(height: 44)
            .padding(.horizontal, Design.Spacing.medium)
            .padding(.vertical, Design.Spacing.small)
            .modifier(GlassCapsule())

            transport
        }
        // Full width, centred on the screen: the rail ends above the controls.
        .padding(.horizontal, Design.Spacing.large)
        .padding(.top, Design.Spacing.small)
        .padding(.bottom, Design.Spacing.small)
    }

    private var transport: some View {
        HStack(spacing: Design.Spacing.small) {
            transportButton("Previous turn", "backward.end.fill", size: 44) { player.previous() }
                .disabled(player.currentTurnID == model.turns.first?.id)
            transportButton("Back 15 seconds", "15.arrow.trianglehead.counterclockwise", size: 44) {
                player.skip(seconds: -15)
            }
            transportButton(
                player.isPlaying ? "Pause" : "Play",
                player.isPlaying ? "pause.fill" : "play.fill",
                size: 60,
                prominent: true
            ) { player.toggle() }
            transportButton("Forward 15 seconds", "15.arrow.trianglehead.clockwise", size: 44) {
                player.skip(seconds: 15)
            }
            transportButton("Next turn", "forward.end.fill", size: 44) { player.next() }
                .disabled(player.currentTurnID == model.turns.last?.id)
        }
        .frame(maxWidth: .infinity)
    }

    @ViewBuilder
    private func transportButton(
        _ title: String,
        _ systemImage: String,
        size: CGFloat,
        prominent: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        let button = Button(action: action) {
            Image(systemName: systemImage)
                .font(.system(size: prominent ? 22 : 17, weight: .semibold))
                .frame(width: size, height: size)
        }
        .accessibilityLabel(title)
        if #available(iOS 26.0, *) {
            if prominent {
                button.buttonStyle(.glassProminent).buttonBorderShape(.circle).tint(Design.accent)
            } else {
                button.buttonStyle(.glass).buttonBorderShape(.circle)
            }
        } else {
            button.buttonStyle(.bordered).buttonBorderShape(.circle)
        }
    }

    private func select(_ turn: Turn) {
        player.select(turn, autoplay: true)
        Task { await model.loadTurnTextIfNeeded(for: turn) }
    }

    private func nextTurn(after turn: Turn) -> Turn? {
        guard let index = model.turns.firstIndex(where: { $0.id == turn.id }),
              model.turns.indices.contains(index + 1) else { return nil }
        return model.turns[index + 1]
    }

    private func audioURL(for turn: Turn) -> URL? {
        guard let episodeID = model.selectedEpisodeID ?? model.episode?.episodeID else { return nil }
        return model.client.audioURL(episodeID: episodeID, turnIndex: turn.index)
    }
}

/// Right-hand turn rail. The rail sits on a darker surface with a divider on its left
/// edge; the current turn is a tab cut out of that divider, in the reading background, so
/// the line curves out around the number and back in.
private struct TurnRail: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var player: TurnPlayer
    var onSelect: (Turn) -> Void

    private static let rowHeight: CGFloat = 36
    @State private var markerY: CGFloat?

    var body: some View {
            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(model.turns) { turn in
                        let isCurrent = turn.id == player.currentTurnID
                        Button {
                            onSelect(turn)
                        } label: {
                            Text(String(format: "%02d", turn.index))
                                .font(.system(size: 15, weight: isCurrent ? .bold : .regular, design: .monospaced))
                                .foregroundStyle(isCurrent ? Design.accent : Design.secondary)
                                .padding(.trailing, 4)
                                .frame(maxWidth: .infinity, minHeight: Self.rowHeight)
                                .background { rowBackground(isCurrent: isCurrent) }
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .zIndex(isCurrent ? 1 : 0)
                        // The rail glides with playback like the reading views.
                        .modifier(RailMarker(active: isCurrent, progress: 0.5, markerY: $markerY))
                        .id(turn.id)
                        .accessibilityLabel("Turn \(turn.index)\(isCurrent ? ", current" : "")")
                    }
                }
                .padding(.vertical, Design.Spacing.medium)
            }
            .scrollIndicators(.hidden)
            // Current turn stays in the middle; the list scrolls under it (playing or paused).
            // After a hand scroll, the rail waits 3 s before returning.
            .followsPlayhead(markerY: $markerY, readingLine: 0.5, isActive: true, resumeDelay: 3)
        .background(Design.surface)
        // Clip to the rail's own area (nothing shows under the top bar), with rounded
        // corners on the left.
        .clipShape(UnevenRoundedRectangle(
            topLeadingRadius: 16,
            bottomLeadingRadius: 16,
            bottomTrailingRadius: 0,
            topTrailingRadius: 0,
            style: .continuous
        ))
    }

    @ViewBuilder
    private func rowBackground(isCurrent: Bool) -> some View {
        if isCurrent {
            let tab = RailTab(fillet: 8, corner: 10)
            // No outline: the canvas-vs-rail contrast marks the tab.
            tab.fill(Design.canvas)
                // The fillets reach past the row so the divider bends into the tab.
                .padding(.vertical, -8)
        } else {
            HStack(spacing: 0) {
                Rectangle().fill(Design.line).frame(width: 1)
                Spacer(minLength: 0)
            }
        }
    }
}

/// Tab for the current rail number: leaves the divider (x = 0) with a concave fillet,
/// runs right around the number with rounded corners, and fillets back into the divider.
/// Open on the left so the stroke reads as one continuous line with the divider.
private struct RailTab: Shape {
    var fillet: CGFloat
    var corner: CGFloat

    func path(in rect: CGRect) -> Path {
        let f = fillet
        let right = rect.maxX - 3
        let top = rect.minY + f
        let bottom = rect.maxY - f
        var path = Path()
        path.move(to: CGPoint(x: rect.minX, y: rect.minY))
        path.addQuadCurve(to: CGPoint(x: rect.minX + f, y: top), control: CGPoint(x: rect.minX, y: top))
        path.addLine(to: CGPoint(x: right - corner, y: top))
        path.addQuadCurve(to: CGPoint(x: right, y: top + corner), control: CGPoint(x: right, y: top))
        path.addLine(to: CGPoint(x: right, y: bottom - corner))
        path.addQuadCurve(to: CGPoint(x: right - corner, y: bottom), control: CGPoint(x: right, y: bottom))
        path.addLine(to: CGPoint(x: rect.minX + f, y: bottom))
        path.addQuadCurve(to: CGPoint(x: rect.minX, y: rect.maxY), control: CGPoint(x: rect.minX, y: bottom))
        return path
    }
}

/// Liquid Glass capsule background (bordered fallback before iOS 26).
private struct GlassCapsule: ViewModifier {
    func body(content: Content) -> some View {
        if #available(iOS 26.0, *) {
            content.glassEffect(.regular, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        } else {
            content.background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        }
    }
}

/// Playhead marker on the current rail row only.
private struct RailMarker: ViewModifier {
    var active: Bool
    var progress: Double
    @Binding var markerY: CGFloat?

    func body(content: Content) -> some View {
        if active {
            content.playheadMarker(progress: progress, markerY: $markerY)
        } else {
            content
        }
    }
}
